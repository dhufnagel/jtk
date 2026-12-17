//! X011: references to packages that a package dependency rule forbids, such as "the public API must not use the
//! internal API" or "core depends on nothing else" (GitHub issue #30), as ArchUnit's package rules and Checkstyle's
//! ImportControl check them.
//!
//! The option `rules` lists entries `{ from, forbid, allow-only, except, within, because }`, whose packages are
//! patterns in ArchUnit's syntax: segments separated by `.`, where `*` matches any characters within one segment
//! (`api*` matches `api` and `apiv2`) and `..` any number of whole segments, none included, so `com.example..api..`
//! matches `com.example.api`, `com.example.orders.api` and `com.example.api.dto`, and `..internal..` every package
//! with a segment `internal`. A pattern without `..` matches exactly that package, not its subpackages. ArchUnit's
//! alternatives `[a|b]` and capture groups `(*)` are not supported; a pattern with them, or with an empty segment, is
//! an error of the configuration.
//! - `from`: the files the rule checks, by the package they declare (files without package declaration have the
//!   package `""`, which only `..` matches).
//! - `forbid`: the referenced packages that are forbidden.
//! - `allow-only`: the only referenced packages that are allowed.
//! - `except`: referenced packages that are allowed even so, for both `forbid` and `allow-only`.
//! - `within`: one pattern or a list; the rule checks only referenced packages that match one, so with
//!   `within = "com.example.."`, `allow-only` leaves `java.*`, `jakarta.*` and other libraries allowed. All if missing.
//! - `because`: why the rule exists, appended to the message.
//!
//! A rule needs `forbid` or `allow-only` (or both: a package is then reported if either forbids it). References to
//! the file's own package are always allowed. Each reference is reported once, at its name, for the first rule that
//! forbids it, as in `Forbidden dependency 'com.example.core..' -> 'com.example.web' (not in 'com.example.core..',
//! 'com.example.tenant..'): core depends on nothing else` or, for `forbid`, `… (matches 'com.example..api..')`.
//!
//! References are found without a classpath:
//! - single-type imports (`import com.x.Foo;`, package `com.x`), imports on demand (`import com.x.*;`, package
//!   `com.x`), static imports (`import static com.x.Util.max;` and `import static com.x.Util.*;`, the package of the
//!   type, `com.x`);
//! - fully qualified type names in code, in the places I005 checks them (declarations, casts, `instanceof`, `new`,
//!   `extends`, `implements`, `throws`, type arguments, class literals). Not found: qualified names in expressions
//!   (`com.x.Util.max(a, b)`), annotation names, bounds of type parameters, method references and `permits`.
//!
//! As in I005, the package of a name is its segments before the first one that starts with an uppercase letter, so
//! `com.x.Outer.Inner` is in `com.x`. Without classpath, references through the simple names of types of the same
//! package or of `java.lang` are not checked: they need no import. Without `rules` entries, the rule reports nothing;
//! it is not in the default set. No fix.

use crate::lint::imports::package_qualified_types;
use crate::lint::names::{package_name, qualified_name};
use crate::lint::options::{DependencyRule, PackagePattern};
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Rule};
use jtk_parser::ast::{K, Tree};

pub fn check(unit: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::CompilationUnit { imports, .. } = &unit.kind else { return };
    let package = package_name(unit);
    let rules: Vec<&DependencyRule> =
        context.options.import_control.rules.iter().filter(|rule| rule.from.matches(&package)).collect();
    if rules.is_empty() {
        return;
    }
    let imported = imports.iter().filter_map(imported_package);
    let qualified =
        package_qualified_types(unit, context.text).into_iter().map(|(tree, package)| (tree.start, package));
    for (offset, referenced) in imported.chain(qualified) {
        if referenced == package {
            continue;
        }
        if let Some(message) = rules.iter().find_map(|rule| violation(rule, &referenced)) {
            diagnostics.push(Diagnostic::new(Rule::ImportControl, offset, message));
        }
    }
}

/// The offset of an import's name and the package it references.
fn imported_package(import: &Tree) -> Option<(usize, String)> {
    let K::Import { is_static, name } = &import.kind else { return None };
    let imported = qualified_name(name)?;
    let (imported, on_demand) = match imported.strip_suffix(".*") {
        Some(prefix) => (prefix.to_string(), true),
        None => (imported, false),
    };
    // `import com.x.*;` imports the types of the package `com.x`; the other imports name a type or a member.
    Some((name.start, package_of(&imported, on_demand && !is_static)))
}

/// The package of a qualified name, by convention its segments before the first that starts with an uppercase
/// letter; if there is none, the whole name if it `is_package`, otherwise the name without its last segment.
fn package_of(name: &str, is_package: bool) -> String {
    let segments: Vec<&str> = name.split('.').collect();
    let end = match segments.iter().position(|s| s.starts_with(|c: char| c.is_uppercase())) {
        Some(first_type) => first_type,
        None if is_package => segments.len(),
        None => segments.len() - 1,
    };
    segments[..end].join(".")
}

/// The message if the rule forbids referencing the package.
fn violation(rule: &DependencyRule, referenced: &str) -> Option<String> {
    let checked = rule.within.is_empty() || first_match(&rule.within, referenced).is_some();
    if !checked || first_match(&rule.except, referenced).is_some() {
        return None;
    }
    let reason = match first_match(&rule.forbid, referenced) {
        Some(forbidden) => format!("matches '{}'", forbidden.as_configured()),
        None if !rule.allow_only.is_empty() && first_match(&rule.allow_only, referenced).is_none() => {
            let allowed: Vec<String> = rule.allow_only.iter().map(|p| format!("'{}'", p.as_configured())).collect();
            format!("not in {}", allowed.join(", "))
        }
        None => return None,
    };
    let from = rule.from.as_configured();
    let because = rule.because.as_ref().map(|because| format!(": {because}")).unwrap_or_default();
    Some(format!("Forbidden dependency '{from}' -> '{referenced}' ({reason}){because}"))
}

fn first_match<'p>(patterns: &'p [PackagePattern], package: &str) -> Option<&'p PackagePattern> {
    patterns.iter().find(|pattern| pattern.matches(package))
}
