//! Rules of group M: code that newer Java versions can express better.

mod diamond_operator;
mod enhanced_for;
mod enhanced_switch;
mod final_field;
mod final_local_variable;
mod final_parameters;
mod identical_catch;
mod instanceof_pattern;
mod missing_deprecated;
mod no_final_field;
mod no_final_local_variable;
mod no_final_parameters;
mod record_pattern_type_arguments;
mod sealed_permits;
mod shared_a;
mod shared_b;
mod text_block;
mod unnamed_variable;
mod use_var;
mod when_guard;

mod jdk_helper_table;
mod jdk_helpers;
mod path_of;
mod string_formatted;
mod written_types;

mod legacy_date_time;

pub(super) use shared_b::for_each_variable_name;
mod file_api;
mod read_write_string;

mod collection_factory;

mod anonymous_class_to_lambda;

mod if_chain_to_switch;
mod try_with_resources;

mod class_can_be_record;

use super::Rule;
use jtk_parser::ast::Tag;

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::InstanceofPattern, &[Tag::If], instanceof_pattern::check),
    (Rule::DiamondOperator, &[Tag::Vars, Tag::Assign, Tag::Return], diamond_operator::check),
    (Rule::EnhancedSwitch, &[Tag::Switch, Tag::SwitchExpr], enhanced_switch::check),
    (Rule::WhenGuard, &[Tag::Switch, Tag::SwitchExpr], when_guard::check),
    (Rule::RecordPatternTypeArguments, &[Tag::RecordPattern], record_pattern_type_arguments::check),
    (Rule::UnnamedVariable, &[Tag::Try], unnamed_variable::check_try),
    (Rule::UnnamedVariable, &[Tag::Lambda], unnamed_variable::check_lambda),
    (Rule::MissingDeprecated, &[Tag::CompilationUnit, Tag::Class, Tag::NewClass], missing_deprecated::check),
    (Rule::SealedPermits, &[Tag::Class], sealed_permits::missing_permits),
    (Rule::UnnecessaryPermits, &[Tag::CompilationUnit], sealed_permits::unnecessary_permits),
    (Rule::TextBlock, &[Tag::Binary], text_block::check),
    (Rule::IdenticalCatch, &[Tag::Try], identical_catch::check),
    (Rule::FinalParameters, &[Tag::Method], final_parameters::check),
    (Rule::FinalLocalVariable, &[Tag::CompilationUnit], final_local_variable::check),
    (Rule::UseVar, &[Tag::Vars], use_var::check),
    (Rule::EnhancedFor, &[Tag::For], enhanced_for::check),
    (Rule::FinalField, &[Tag::CompilationUnit], final_field::check),
    (Rule::PathOf, &[Tag::MethodInvocation], path_of::check),
    (Rule::StringFormatted, &[Tag::MethodInvocation], string_formatted::check),
    (Rule::NoFinalParameters, &[Tag::Method, Tag::Lambda, Tag::Try], no_final_parameters::check),
    (
        Rule::NoFinalLocalVariable,
        &[Tag::Vars, Tag::Var, Tag::ForEach, Tag::BindingPattern],
        no_final_local_variable::check,
    ),
    (Rule::NoFinalField, &[Tag::Vars], no_final_field::check),
    (
        Rule::LegacyDateTime,
        &[
            Tag::Vars,
            Tag::Var,
            Tag::Method,
            Tag::ForEach,
            Tag::Lambda,
            Tag::Class,
            Tag::NewClass,
            Tag::MethodInvocation,
        ],
        legacy_date_time::check,
    ),
    (Rule::FileApi, &[Tag::NewClass, Tag::MethodInvocation], file_api::check),
    (Rule::ReadWriteString, &[Tag::NewClass, Tag::MethodInvocation], read_write_string::check),
    (Rule::IoLibraryHelper, &[Tag::MethodInvocation, Tag::MemberSelect], jdk_helpers::check_io),
    (Rule::CommonsHelper, &[Tag::MethodInvocation, Tag::MemberSelect], jdk_helpers::check_commons),
    (Rule::JoinRepeatHelper, &[Tag::MethodInvocation], jdk_helpers::check_join_repeat),
    (Rule::CollectionFactory, &[Tag::MethodInvocation], collection_factory::check),
    (Rule::AnonymousClassToLambda, &[Tag::NewClass], anonymous_class_to_lambda::check),
    (Rule::IfChainToSwitch, &[Tag::If], if_chain_to_switch::check),
    (Rule::TryWithResources, &[Tag::Try], try_with_resources::check),
    (Rule::ClassCanBeRecord, &[Tag::Class], class_can_be_record::check),
];
