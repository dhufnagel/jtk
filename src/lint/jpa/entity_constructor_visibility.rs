//! J002: an entity constructor that application code can call although it should not (GitHub issue #29). Entities
//! should be created through factory methods or constructors that take all required values; the no-arg constructor
//! exists only for the JPA provider:
//!
//! ```java
//! @Entity
//! public class Invoice {
//!     public Invoice() {}                 // reported: no-arg constructor for the provider only
//!     public Invoice(Customer customer)   // reported with forbid-public = true
//! }
//! ```
//!
//! Checked are the constructors of classes annotated with `@Entity`, `@Embeddable` or `@MappedSuperclass` (Jakarta
//! Persistence or `javax.persistence`): the JPA specification asks the same no-arg constructor of all three. Reported
//! is an explicit no-arg constructor that is more visible than the option `no-arg-visibility` allows (default
//! `protected`, the most the JPA specification requires; `private` works with Hibernate), except in abstract classes,
//! which the provider never instantiates. With the option `forbid-public` (default false), every other public
//! constructor is reported too, also in abstract classes.
//!
//! Not reported: the default constructor of a class without constructors (there is no constructor to change, and
//! adding one is a matter of style), and the constructors Lombok generates. A package-private no-arg constructor is
//! less visible than `protected` and so not reported by default, although the JPA specification asks for `public` or
//! `protected`; Hibernate accepts it. The same goes for a `private` one: this rule is about code calling the
//! constructor, not about what the provider supports.
//!
//! Unsafe fix of the no-arg constructor, as code elsewhere may call it: give it the access of `no-arg-visibility`.
//! Other public constructors have no fix, as only the author knows how entities should be created instead.

use super::shared::persistent_type;
use crate::lint::options::AccessModifier;
use crate::lint::tree::Context;
use crate::lint::{Diagnostic, Edit, Rule};
use jtk_parser::ast::{ClassKind, K, MethodDecl, Modifier, Tree};

pub fn check(tree: &Tree, context: &Context, diagnostics: &mut Vec<Diagnostic>) {
    let K::Class(class) = &tree.kind else { return };
    let unit = context.ancestors[0];
    let Some(persistent) = persistent_type(&class.mods.annotations, unit) else { return };
    if class.kind != ClassKind::Class {
        return;
    }
    let kind = match persistent {
        "Embeddable" => "embeddable",
        "MappedSuperclass" => "mapped superclass",
        _ => "entity",
    };
    let options = &context.options.entity_constructor_visibility;
    let is_abstract = class.mods.has(Modifier::Abstract);
    for member in &class.members {
        let K::Method(constructor) = &member.kind else { continue };
        if constructor.ret.is_some() {
            continue;
        }
        let access = access(constructor);
        if constructor.params.is_empty() && !is_abstract && rank(access) > rank(options.no_arg_visibility) {
            let target = options.no_arg_visibility;
            let message = format!(
                "No-arg constructor of {kind} '{}' is {}: only the JPA provider needs it, make it {}",
                class.name,
                name(access),
                name(target)
            );
            let diagnostic = Diagnostic::new(Rule::EntityConstructorVisibility, constructor.name_pos, message);
            diagnostics.push(match access_fix(constructor, target, context.text) {
                Some(fix) => diagnostic.with_unsafe_fix(fix),
                None => diagnostic,
            });
        } else if options.forbid_public && access == AccessModifier::Public {
            let message = format!(
                "Public constructor of {kind} '{}': create entities through factory methods or non-public \
                 constructors (forbid-public)",
                class.name
            );
            diagnostics.push(Diagnostic::new(Rule::EntityConstructorVisibility, constructor.name_pos, message));
        }
    }
}

/// The access of a constructor of a class.
fn access(constructor: &MethodDecl) -> AccessModifier {
    match keyword(constructor) {
        Some((Modifier::Public, _)) => AccessModifier::Public,
        Some((Modifier::Protected, _)) => AccessModifier::Protected,
        Some(_) => AccessModifier::Private,
        None => AccessModifier::PackagePrivate,
    }
}

/// The access modifier keyword of the constructor with its range, if any.
fn keyword(constructor: &MethodDecl) -> Option<&(Modifier, std::ops::Range<usize>)> {
    let access = [Modifier::Public, Modifier::Protected, Modifier::Private];
    constructor.mods.keywords.iter().find(|(modifier, _)| access.contains(modifier))
}

/// How visible the access is: public is the most visible.
fn rank(access: AccessModifier) -> u8 {
    match access {
        AccessModifier::Private => 0,
        AccessModifier::PackagePrivate => 1,
        AccessModifier::Protected => 2,
        AccessModifier::Public => 3,
    }
}

fn name(access: AccessModifier) -> &'static str {
    match access {
        AccessModifier::Public => "public",
        AccessModifier::Protected => "protected",
        AccessModifier::PackagePrivate => "package-private",
        AccessModifier::Private => "private",
    }
}

/// The edits that give the constructor the access `target`: replace its access keyword, remove it with the spaces
/// after it for package-private, or write the keyword before the name. `None` for a constructor without access
/// keyword but with type parameters, rare enough not to find where the keyword goes.
fn access_fix(constructor: &MethodDecl, target: AccessModifier, text: &str) -> Option<Vec<Edit>> {
    let edit = match (keyword(constructor), target) {
        (Some((_, range)), AccessModifier::PackagePrivate) => {
            let spaces = text[range.end..].len() - text[range.end..].trim_start().len();
            Edit::new(range.start..range.end + spaces, "")
        }
        (Some((_, range)), _) => Edit::new(range.clone(), name(target)),
        (None, _) if constructor.type_params.is_empty() => {
            Edit::new(constructor.name_pos..constructor.name_pos, format!("{} ", name(target)))
        }
        (None, _) => return None,
    };
    Some(vec![edit])
}
