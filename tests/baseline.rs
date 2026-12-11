//! Baselines: freezing the violations of a point in time with `--write-baseline`, and reporting only new ones with
//! `--baseline` or the `baseline` of the configuration.

use std::path::PathBuf;

use jtk::cli::run;

/// A temporary directory with the given files, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str, files: &[(&str, &str)]) -> Dir {
        let dir = std::env::temp_dir().join(format!("jtk-baseline-{}-{name}", std::process::id()));
        for (file, content) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        Dir(dir)
    }

    fn path(&self, file: &str) -> String {
        self.0.join(file).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs the tool, returning (exit code, stdout and stderr with the directory's path removed and `/` as separator).
fn jtk(dir: &Dir, args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut "".as_bytes(), &mut out, &mut err);
    let prefix = format!("{}{}", dir.0.display(), std::path::MAIN_SEPARATOR);
    let clean = |bytes: Vec<u8>| {
        let text = String::from_utf8(bytes).unwrap().replace(&prefix, "");
        if cfg!(windows) { text.replace('\\', "/") } else { text }
    };
    (code, clean(out), clean(err))
}

const OLD: &str = "class A {\n    void f(String s) {\n        if (s == \"a\") return;\n    }\n}\n";

/// OLD with a line inserted above the frozen violations and a new violation.
const NEW: &str = "class A {\n    // a comment\n    void f(String s) {\n        if (s == \"a\") return;\n        if (s == \"b\") return;\n    }\n}\n";

#[test]
fn reports_only_violations_that_are_not_frozen() {
    let d = Dir::new("filter", &[("src/A.java", OLD)]);
    let baseline = d.path("jtk-baseline.json");
    let (code, out, err) = jtk(&d, &["lint", "--baseline", &baseline, "--write-baseline", &d.path("src")]);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", "jtk-baseline.json: froze 2 violations\n"));
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&baseline).unwrap()).unwrap();
    let source = "if (s == \"a\") return;";
    let expected = serde_json::json!({
        "version": 1,
        "violations": [
            {"file": "src/A.java", "code": "B007", "count": 1, "source": source,
             "message": "String literal compared with == or != instead of equals()"},
            {"file": "src/A.java", "code": "S001", "count": 1, "source": source, "message": "'if' body without braces"},
        ],
    });
    assert_eq!(written, expected);

    assert_eq!(jtk(&d, &["lint", "--baseline", &baseline, &d.path("src")]), (0, String::new(), String::new()));
    std::fs::write(d.path("src/A.java"), NEW).unwrap();
    let new_violations = "src/A.java:5:9: S001 'if' body without braces\n\
                          src/A.java:5:15: B007 String literal compared with == or != instead of equals()\n";
    let (code, out, _) = jtk(&d, &["lint", "--baseline", &baseline, &d.path("src")]);
    assert_eq!((code, out.as_str()), (1, new_violations));
    let (code, out, _) = jtk(&d, &["check", "--baseline", &baseline, &d.path("src")]);
    assert_eq!((code, out.as_str()), (1, new_violations));
}

#[test]
fn identical_violations_are_counted() {
    let twice = "class A {\n    void f(String s) {\n        if (s == \"a\") return;\n        if (s == \"a\") return;\n    }\n}\n";
    let d = Dir::new("count", &[("A.java", twice)]);
    let baseline = d.path("jtk-baseline.json");
    jtk(&d, &["lint", "--select", "S001", "--baseline", &baseline, "--write-baseline", &d.path("A.java")]);
    assert!(std::fs::read_to_string(&baseline).unwrap().contains("\"count\": 2"));
    let thrice = twice.replace("    }\n}", "        if (s == \"a\") return;\n    }\n}");
    std::fs::write(d.path("A.java"), thrice).unwrap();
    let (code, out, _) = jtk(&d, &["lint", "--select", "S001", "--baseline", &baseline, &d.path("A.java")]);
    assert_eq!((code, out.as_str()), (1, "A.java:5:9: S001 'if' body without braces\n"));
}

#[test]
fn files_are_relative_to_the_baseline() {
    let d = Dir::new("relative", &[("src/A.java", OLD)]);
    let baseline = d.path("jtk-baseline.json");
    jtk(&d, &["lint", "--baseline", &baseline, "--write-baseline", &d.path("src/A.java")]);
    // The same file, given by another path.
    let other_path = d.path("src/../src/A.java");
    assert_eq!(jtk(&d, &["lint", "--baseline", &baseline, &other_path]).0, 0);
}

#[test]
fn reports_fixed_violations_of_the_checked_files() {
    let d = Dir::new("fixed", &[("src/A.java", OLD), ("src/B.java", &OLD.replace("class A", "class B"))]);
    let baseline = d.path("jtk-baseline.json");
    jtk(&d, &["lint", "--baseline", &baseline, "--write-baseline", &d.path("src")]);
    std::fs::write(d.path("src/A.java"), "class A {}\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", "--baseline", &baseline, &d.path("src/A.java")]);
    let message = "jtk-baseline.json: 2 frozen violations are gone; --write-baseline removes them\n";
    assert_eq!((code, err.as_str()), (0, message));
}

#[test]
fn writing_replaces_only_the_checked_files() {
    let d = Dir::new("partial", &[("src/A.java", OLD), ("src/B.java", &OLD.replace("class A", "class B"))]);
    let baseline = d.path("jtk-baseline.json");
    jtk(&d, &["lint", "--baseline", &baseline, "--write-baseline", &d.path("src")]);
    std::fs::write(d.path("src/A.java"), "class A {}\n").unwrap();
    let (code, _, err) = jtk(&d, &["lint", "--baseline", &baseline, "--write-baseline", &d.path("src/A.java")]);
    assert_eq!((code, err.as_str()), (0, "jtk-baseline.json: froze 0 violations\n"));
    let written = std::fs::read_to_string(&baseline).unwrap();
    assert!(!written.contains("src/A.java") && written.contains("src/B.java"));
}

#[test]
fn configured_baseline_applies() {
    let config = "[lint]\nbaseline = \"config/frozen.json\"\n";
    let d = Dir::new("config", &[("jtk.toml", config), ("src/A.java", OLD)]);
    let (code, _, err) = jtk(&d, &["lint", &d.path("src")]);
    assert_eq!(code, 2);
    assert!(err.starts_with("config/frozen.json: "), "{err}");

    std::fs::create_dir_all(d.path("config")).unwrap();
    let (code, out, err) = jtk(&d, &["lint", "--write-baseline", &d.path("src")]);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", "config/frozen.json: froze 2 violations\n"));
    // Files in the baseline are relative to the baseline file.
    assert!(std::fs::read_to_string(d.path("config/frozen.json")).unwrap().contains("\"../src/A.java\""));
    assert_eq!(jtk(&d, &["lint", &d.path("src")]), (0, String::new(), String::new()));
    assert_eq!(jtk(&d, &["check", &d.path("src")]).0, 0);
    let (code, out, _) = jtk(&d, &["lint", "--no-baseline", &d.path("src")]);
    assert_eq!((code, out.lines().count()), (1, 2));
}

#[test]
fn baseline_errors() {
    let d = Dir::new("errors", &[("A.java", OLD), ("bad.json", "{\"version\": 2, \"violations\": []}")]);
    let (code, _, err) = jtk(&d, &["lint", "--baseline", &d.path("bad.json"), &d.path("A.java")]);
    assert_eq!((code, err.as_str()), (2, "bad.json: unsupported baseline version 2 (expected 1)\n"));
    let (code, _, err) = jtk(&d, &["lint", "--no-baseline", "--write-baseline", &d.path("A.java")]);
    assert_eq!(code, 2);
    assert!(err.starts_with("--no-baseline cannot be used with --baseline or --write-baseline\n"));
    let (code, _, err) = jtk(&d, &["lint", "--write-baseline", &d.path("A.java")]);
    let message = "A.java: no baseline to write: give --baseline FILE or set baseline in jtk.toml\n";
    assert_eq!((code, err.as_str()), (2, message));
}
