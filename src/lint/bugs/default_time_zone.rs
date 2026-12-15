//! B148: `LocalDate.now()` and the other `now()` factories of `java.time` without a zone or clock (Error Prone
//! JavaTimeDefaultTimeZone, Baseline JavaTimeSystemDefaultTimeZone, Picnic TimeZoneUsage, Sonar S8688): they use the
//! system's default time zone, which depends on the machine and is easily overlooked.
//!
//! Safe fix: `now(ZoneId.systemDefault())`, which is what `now()` does (`now(Clock.systemDefaultZone())`), but makes
//! the default zone visible (Error Prone's fix). `ZoneId` is written by its simple name if it is imported (alone, or
//! on demand with `java.time.*` while the file already uses the simple name); otherwise the fix imports it before
//! the first import that sorts after it, unless the simple name is imported from elsewhere, declared in the file or
//! used for something else; failing that (or without any import), it writes `java.time.ZoneId`. Only one fix per
//! round adds the import: it rewrites a neighbouring import, so the fixes of the other calls overlap it and wait for
//! the next round. No fix with comments inside the parentheses.
//!
//! Projects that take the time from one place, such as a static facade or an injected `Clock`, configure the expression
//! that replaces the whole call per class in the option `replacements` (keys are the qualified names below; others are
//! a configuration error), such as `TimeSource.currentDate()` for `java.time.LocalDate`; classes without an entry keep
//! the fix above. The expression should be a primary, such as a method call, since calls may follow it
//! (`.minusMinutes(15)`), and must compile wherever `now()` is called: a field such as an injected `clock` does not in
//! static code. The fix is safe even though the time source may use another zone: it is configured on purpose. The
//! class of the option `import` (one for all entries, as they usually call the same source; expressions such as
//! `clock.today()` need none) is imported like `ZoneId`, also by a file of its package without import. Where that fails
//! (its simple name is imported from elsewhere, declared in the file, used without import, or the file has no imports),
//! there is no fix, as the expression may not compile. No fix with comments inside the call either.
//!
//! Limits: the class must be named by its qualified name or a simple name imported from `java.time` (or
//! `java.time.chrono`) and not declared in the file (nor, if imported on demand, in a file of the same name next to
//! it); statically imported `now()` is not reported. `Instant.now()` and `Clock` are fine (no zone).

use crate::lint::design::package_name;
use crate::lint::logging::shared::{declares_type, import_edit, imports, names_type, type_import};
use crate::lint::tree::{Context, for_each_descendant};
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{K, Tree};
use std::ops::Range;

/// The classes whose `now()` uses the default time zone.
pub(in crate::lint) const CLASSES: &[&str] = &[
    "java.time.LocalDate",
    "java.time.LocalDateTime",
    "java.time.LocalTime",
    "java.time.MonthDay",
    "java.time.OffsetDateTime",
    "java.time.OffsetTime",
    "java.time.Year",
    "java.time.YearMonth",
    "java.time.ZonedDateTime",
    "java.time.chrono.HijrahDate",
    "java.time.chrono.JapaneseDate",
    "java.time.chrono.MinguoDate",
    "java.time.chrono.ThaiBuddhistDate",
];

const ZONE_ID: &str = "java.time.ZoneId";

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::MethodInvocation { select, type_args, args } = &tree.kind else { return };
    let K::MemberSelect { expr: class, name } = &select.kind else { return };
    let Some(unit) = context.ancestors.first() else { return };
    let declared = matches!(&class.kind, K::Ident(simple) if declares_type(unit, simple));
    if name != "now" || !args.is_empty() || !type_args.is_empty() || declared {
        return;
    }
    let Some(class_name) = CLASSES.iter().find(|c| names_type(class, c, unit)) else { return };
    if matches!(&class.kind, K::Ident(simple) if may_be_in_package(simple, unit, context)) {
        return;
    }
    let simple = class_name.rsplit('.').next().unwrap_or(class_name);
    let diagnostic =
        Diagnostic::new(Rule::DefaultTimeZone, tree.start, format!("{simple}.now() uses the default time zone"));
    let options = &context.options.default_time_zone;
    let replacement = options.replacements.get(*class_name);
    // The configured replacement replaces the whole call, the default fix only the parentheses.
    let replaced = if replacement.is_some() { tree.start..tree.end } else { select.end..tree.end };
    if context.tokens().has_comment(replaced.clone()) {
        diagnostics.push(diagnostic);
        return;
    }
    let edits = match replacement {
        Some(replacement) => replacement_edits(replaced, replacement, options.import.as_deref(), unit, context),
        None => Some(zone_id_edits(replaced, unit, context)),
    };
    diagnostics.push(match edits {
        Some(edits) => diagnostic.with_fix(edits),
        None => diagnostic,
    });
}

/// The edits that replace the call with the configured expression and import the class `import` if needed; `None`
/// if it cannot be imported.
fn replacement_edits(
    call: Range<usize>,
    replacement: &str,
    import: Option<&str>,
    unit: &Tree,
    context: &Context,
) -> Option<Vec<Edit>> {
    let mut edits = Vec::new();
    let import_reference = import.map(|import| reference(unit, import, context));
    match import_reference {
        None | Some(Reference::Simple) => {}
        Some(Reference::Import(edit)) => edits.push(edit),
        Some(Reference::Qualified) => return None,
    }
    edits.push(Edit::new(call, replacement.to_string()));
    Some(edits)
}

/// The edits that pass `ZoneId.systemDefault()` in the parentheses `arguments`.
fn zone_id_edits(arguments: Range<usize>, unit: &Tree, context: &Context) -> Vec<Edit> {
    let mut edits = Vec::new();
    let zone_id = match reference(unit, ZONE_ID, context) {
        Reference::Simple => "ZoneId",
        Reference::Import(edit) => {
            edits.push(edit);
            "ZoneId"
        }
        Reference::Qualified => ZONE_ID,
    };
    edits.push(Edit::new(arguments, format!("({zone_id}.systemDefault())")));
    edits
}

/// Whether the simple name, imported only on demand, may name a class of the file's own package, which takes
/// precedence: a file of that name is next to the checked one.
fn may_be_in_package(simple: &str, unit: &Tree, context: &Context) -> bool {
    let single = imports(unit)
        .iter()
        .filter_map(type_import)
        .any(|(name, on_demand)| !on_demand && name.rsplit('.').next() == Some(simple));
    let sibling = context.path.and_then(|p| p.parent()).map(|dir| dir.join(format!("{simple}.java")));
    !single && sibling.is_some_and(|file| file.exists())
}

/// How the fix refers to a class: `java.time.ZoneId`, or the class of the option `import`.
pub(in crate::lint) enum Reference {
    /// By the simple name, which already refers to it.
    Simple,
    /// By the simple name, with this edit that imports it.
    Import(Edit),
    /// By the qualified name, as the simple name may refer to another type or the class cannot be imported.
    Qualified,
}

/// How the fix refers to the class `qualified`.
pub(in crate::lint) fn reference(unit: &Tree, qualified: &str, context: &Context) -> Reference {
    let (package, simple) = qualified.rsplit_once('.').unwrap_or(("", qualified));
    let type_imports: Vec<(String, bool)> = imports(unit).iter().filter_map(type_import).collect();
    let single = type_imports.iter().find(|(name, on_demand)| !on_demand && name.rsplit('.').next() == Some(simple));
    let declared = declares_type(unit, simple);
    match single {
        Some((name, _)) if name == qualified && !declared => return Reference::Simple,
        Some(_) => return Reference::Qualified,
        None if declared => return Reference::Qualified,
        None if package_name(unit) == package => return Reference::Simple,
        None => {}
    }
    // Without a single-type import, a simple name already used in the file may refer to a type of the same package
    // or an inherited member type.
    let used = uses_simple_name(unit, simple);
    let on_demand = type_imports.iter().any(|(name, on_demand)| *on_demand && name == package);
    match import_edit(unit, qualified, context) {
        _ if used && on_demand => Reference::Simple,
        Some(edit) if !used => Reference::Import(edit),
        _ => Reference::Qualified,
    }
}

/// Whether the simple name `simple` appears outside the imports.
fn uses_simple_name(unit: &Tree, simple: &str) -> bool {
    let mut used = false;
    for_each_descendant(unit, &mut |tree, _| {
        used |= matches!(&tree.kind, K::Ident(name) if name == simple);
        !used && !matches!(tree.kind, K::Import { .. })
    });
    used
}
