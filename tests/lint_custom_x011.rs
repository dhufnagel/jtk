//! X011: import control, package dependency rules (GitHub issue #30).

mod common;
use common::violations_with_options;

const ISSUE_OPTIONS: &str = r#"X011 = { rules = [
  { from = "com.example.publicapi..", forbid = ["com.example..api.."], except = ["com.example.core.api.."] },
  { from = "com.example.core..", allow-only = ["com.example.core..", "com.example.tenant.."], within = "com.example.." },
] }"#;

/// The `forbid` entry of the example of GitHub issue #30.
#[test]
fn import_control_forbid() {
    let source = "package com.example.publicapi.orders;

import com.example.internal.api.OrderStore;
import com.example.core.api.Money;
import com.example.publicapi.Shared;
import java.util.List;

class A {}
";

    let violations = violations_with_options("X011", ISSUE_OPTIONS, source);

    assert_eq!(
        violations,
        [
            "3:8 X011 Forbidden dependency 'com.example.publicapi..' -> 'com.example.internal.api' (matches 'com.example..api..')"
        ]
    );
}

/// The `allow-only` entry of the example of GitHub issue #30: packages outside `within` stay allowed.
#[test]
fn import_control_allow_only_within() {
    let source = "package com.example.core.orders;

import com.example.core.money.Money;
import com.example.tenant.Tenant;
import com.example.web.OrderResource;
import java.util.List;
import jakarta.inject.Inject;

class A {}
";

    let violations = violations_with_options("X011", ISSUE_OPTIONS, source);

    assert_eq!(
        violations,
        ["5:8 X011 Forbidden dependency 'com.example.core..' -> 'com.example.web' (not in 'com.example.core..', \
             'com.example.tenant..')"]
    );
}

#[test]
fn import_control_finds_on_demand_static_and_qualified_references() {
    let options =
        r#"X011 = { rules = [{ from = "app..", forbid = ["..internal.."], because = "internals are private" }] }"#;
    let source = "package app.web;

import lib.internal.*;
import static lib.internal.Util.max;
import static lib.internal.sub.Util.*;
import lib.internal.Outer.Inner;
import lib.open.Thing;

class A extends lib.internal.Base {
    java.util.List<lib.internal.Item> items = new java.util.ArrayList<>();
    Object o = lib.internal.Util.class;
}
";

    let violations = violations_with_options("X011", options, source);

    assert_eq!(
        violations,
        [
            "3:8 X011 Forbidden dependency 'app..' -> 'lib.internal' (matches '..internal..'): internals are private",
            "4:15 X011 Forbidden dependency 'app..' -> 'lib.internal' (matches '..internal..'): internals are private",
            "5:15 X011 Forbidden dependency 'app..' -> 'lib.internal.sub' (matches '..internal..'): internals are \
             private",
            "6:8 X011 Forbidden dependency 'app..' -> 'lib.internal' (matches '..internal..'): internals are private",
            "9:17 X011 Forbidden dependency 'app..' -> 'lib.internal' (matches '..internal..'): internals are private",
            "10:20 X011 Forbidden dependency 'app..' -> 'lib.internal' (matches '..internal..'): internals are private",
            "11:16 X011 Forbidden dependency 'app..' -> 'lib.internal' (matches '..internal..'): internals are private",
        ]
    );
}

#[test]
fn import_control_allows_same_package_and_skips_other_packages() {
    let options = r#"X011 = { rules = [{ from = "app.*.api", forbid = ["app.."] }] }"#;
    let same = "package app.orders.api;\n\nimport app.orders.api.Dto;\n\nclass A { app.orders.api.Other o; }\n";
    let sub = "package app.orders.api.dto;\n\nimport app.orders.Order;\n\nclass A {}\n";
    let other = "package app.orders.api;\n\nimport app.orders.Order;\n\nclass A {}\n";

    assert_eq!(violations_with_options("X011", options, same), Vec::<String>::new());
    assert_eq!(violations_with_options("X011", options, sub), Vec::<String>::new());
    assert_eq!(
        violations_with_options("X011", options, other),
        ["3:8 X011 Forbidden dependency 'app.*.api' -> 'app.orders' (matches 'app..')"]
    );
}

#[test]
fn import_control_reports_first_violated_rule_once() {
    let options = r#"X011 = { rules = [
  { from = "app..", forbid = ["lib.a"], within = ["lib.b"] },
  { from = "app..", allow-only = ["lib.b"], within = ["lib.."], because = "second" },
  { from = "app..", forbid = ["lib.."], because = "third" },
] }"#;
    let source = "package app;\n\nimport lib.a.X;\nimport lib.b.Y;\n\nclass A {}\n";

    let violations = violations_with_options("X011", options, source);

    assert_eq!(
        violations,
        [
            "3:8 X011 Forbidden dependency 'app..' -> 'lib.a' (not in 'lib.b'): second",
            "4:8 X011 Forbidden dependency 'app..' -> 'lib.b' (matches 'lib..'): third",
        ]
    );
}

#[test]
fn import_control_without_rules_reports_nothing() {
    let source = "package app;\n\nimport lib.internal.X;\n\nclass A {}\n";

    assert_eq!(violations_with_options("X011", "", source), Vec::<String>::new());
}

/// ArchUnit's syntax: `..` matches any number of segments, none included, `*` one or more characters within a segment,
/// and a pattern without wildcards exactly one package.
#[test]
fn import_control_package_patterns() {
    let options = r#"X011 = { rules = [{ from = "app", forbid = ["com.example..api..", "org.*lib", "net.exact"] }] }"#;
    let source = "package app;

import com.example.api.A;
import com.example.orders.api.dto.B;
import com.example.publicapi.C;
import com.examples.api.D;
import org.lib.E;
import org.mylib.F;
import org.mylib.sub.G;
import net.exact.H;
import net.exact.sub.I;

class A {}
";

    let violations: Vec<String> = violations_with_options("X011", options, source)
        .iter()
        .map(|v| v.split_once(" X011").unwrap().0.to_string())
        .collect();

    assert_eq!(violations, ["3:8", "4:8", "8:8", "10:8"]);
}

#[test]
fn import_control_takes_one_pattern_or_a_list() {
    let options = r#"X011 = { rules = [{ from = "app", forbid = "lib..", except = "lib.ok", within = ["lib.."] }] }"#;
    let source = "package app;\n\nimport lib.ok.A;\nimport lib.bad.B;\n\nclass A {}\n";

    let violations = violations_with_options("X011", options, source);

    assert_eq!(violations, ["4:8 X011 Forbidden dependency 'app' -> 'lib.bad' (matches 'lib..')"]);
}
