//! Helpers shared by the linter tests.

#![allow(dead_code)]

use std::path::Path;

use jtk::lint::{Diagnostic, RuleOptions, Selection, Settings, fix, fix_with, lint, lint_file};
use jtk::newlines::line_column;

/// The rules whose code starts with one of the comma-separated prefixes.
fn selection(code: &str) -> Selection {
    Selection::new(code.split(',').map(str::to_string).collect(), vec![]).unwrap()
}

/// The violations of the rules whose code starts with `code`, as `line:column CODE`.
pub fn violations(code: &str, source: &str) -> Vec<String> {
    lint(source, &selection(code)).unwrap().iter().map(|d| located(source, d)).collect()
}

/// The violations of the rules whose code starts with `code` in code of the Java version, as `line:column CODE`.
pub fn violations_in_java(code: &str, java_version: u32, source: &str) -> Vec<String> {
    let selection = selection(code).with_java_version(java_version);
    lint(source, &selection).unwrap().iter().map(|d| located(source, d)).collect()
}

/// A diagnostic as `line:column CODE`.
fn located(source: &str, diagnostic: &Diagnostic) -> String {
    let (line, column) = line_column(source, diagnostic.offset);
    format!("{line}:{column} {}", diagnostic.rule.code())
}

/// The violations of the rules whose code starts with `code` in a file at `path`, as `line:column CODE`.
pub fn file_violations(code: &str, path: &str, source: &str) -> Vec<String> {
    let diagnostics = lint_file(source, Some(Path::new(path)), &selection(code).into()).unwrap();
    diagnostics.iter().map(|d| located(source, d)).collect()
}

/// The lines with violations of the rules whose code starts with `code`.
pub fn lines_of(code: &str, source: &str) -> Vec<usize> {
    lint(source, &selection(code)).unwrap().iter().map(|d| line_column(source, d.offset).0).collect()
}

/// The messages of the violations of the rules whose code starts with `code`.
pub fn messages(code: &str, source: &str) -> Vec<String> {
    lint(source, &selection(code)).unwrap().into_iter().map(|d| d.message).collect()
}

/// The source after applying the fixes of the rules whose code starts with `code`.
pub fn fixed(code: &str, source: &str) -> String {
    fix(source, &selection(code)).unwrap()
}

/// The source after applying the safe and unsafe fixes of the rules whose code starts with `code`.
pub fn unsafe_fixed(code: &str, source: &str) -> String {
    fix_with(source, &selection(code).into(), true).unwrap()
}

/// The source after applying the fixes of the rules whose code starts with `code`, with the rule parameters of
/// `options`, written as in `[lint.options]` of `jtk.toml`.
pub fn fixed_with_options(code: &str, options: &str, source: &str) -> String {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let settings = Settings { options, ..selection(code).into() };
    fix_with(source, &settings, false).unwrap()
}

/// The violations of the rules whose code starts with `code`, as `line:column CODE message`, with the rule
/// parameters of `options`, written as in `[lint.options]` of `jtk.toml`.
pub fn violations_with_options(code: &str, options: &str, source: &str) -> Vec<String> {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let settings = Settings { options, ..selection(code).into() };
    let diagnostics = lint_file(source, None, &settings).unwrap();
    diagnostics.iter().map(|d| format!("{} {}", located(source, d), d.message)).collect()
}

/// Like [`violations_with_options`] in a file at `path`.
pub fn file_violations_with_options(code: &str, options: &str, path: &str, source: &str) -> Vec<String> {
    let options: RuleOptions = toml::from_str(options).unwrap();
    let settings = Settings { options, ..selection(code).into() };
    let diagnostics = lint_file(source, Some(Path::new(path)), &settings).unwrap();
    diagnostics.iter().map(|d| format!("{} {}", located(source, d), d.message)).collect()
}

/// The lines with violations of the rules whose code starts with `code` in code of the Java version.
pub fn lines_of_in_java(code: &str, java_version: u32, source: &str) -> Vec<usize> {
    let selection = selection(code).with_java_version(java_version);
    lint(source, &selection).unwrap().iter().map(|d| line_column(source, d.offset).0).collect()
}

pub fn violations_in_project(code: &str, source: &str, others: &[&str]) -> Vec<String> {
    let indexes = others.iter().chain([&source]).map(|text| jtk::lint::ProjectIndex::of_file(text));
    let project = Some(std::sync::Arc::new(jtk::lint::ProjectIndex::merge(indexes)));
    let settings = Settings { project, ..selection(code).into() };
    lint_file(source, None, &settings).unwrap().iter().map(|d| located(source, d)).collect()
}
