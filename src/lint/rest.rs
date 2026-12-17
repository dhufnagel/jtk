//! Rules of group R: REST resources and clients (Jakarta REST, Quarkus REST).

mod implicitly_nullable;
mod jax_rs_param_annotation;
mod path_segment_name;
mod query_param_name;
mod redundant_path_param_constraint;
mod shared;

use super::Rule;

use jtk_parser::ast::Tag;

/// MicroProfile's annotation of REST client interfaces, whose names and constraints the called API dictates.
pub(super) const REGISTER_REST_CLIENT: &str = "org.eclipse.microprofile.rest.client.inject.RegisterRestClient";

/// The checks on the AST, with the kinds of trees each checks.
pub(super) const TREE_CHECKS: &[(Rule, &[Tag], super::tree::TreeCheck)] = &[
    (Rule::RedundantPathParamConstraint, &[Tag::Method], redundant_path_param_constraint::check),
    (Rule::PathSegmentName, &[Tag::Class, Tag::Method], path_segment_name::check),
    (Rule::QueryParamName, &[Tag::Class], query_param_name::check),
    (Rule::JaxRsParamAnnotation, &[Tag::Class], jax_rs_param_annotation::check),
    (Rule::ImplicitlyNullable, &[Tag::Class], implicitly_nullable::check),
];
