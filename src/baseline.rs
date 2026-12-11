//! Baselines: the violations of a project at one point in time, frozen in a file so that only new ones are reported.
//!
//! A violation is identified by its file, rule code, message and the trimmed text of its line, not by its line
//! number, so that it stays frozen when lines are inserted or removed above it. Changing the line brings it back.
//! Identical violations are counted: if a file has more of them than frozen, all are reported again.
//! Files are stored relative to the directory of the baseline file, with `/` as separator. Writing a baseline replaces
//! the violations of the checked files only, so that it can be updated for some files.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BaselineFile {
    version: u32,
    violations: Vec<Entry>,
}

/// A frozen violation and how often it occurs.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    file: String,
    code: String,
    message: String,
    source: String,
    count: usize,
}

/// What identifies a violation in a baseline.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Violation {
    file: String,
    code: String,
    message: String,
    source: String,
}

/// The directory that the files in a baseline are relative to: the baseline file's.
#[derive(Clone, Debug)]
pub struct BaselineDir(PathBuf);

impl BaselineDir {
    pub fn of(path: &Path) -> Result<BaselineDir, String> {
        let absolute = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let dir = absolute.parent().unwrap_or(Path::new("/"));
        Ok(BaselineDir(dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())))
    }

    /// The violation of a rule in a file, on the line with the given text.
    pub fn violation(&self, file: &str, code: &str, message: &str, line: &str) -> Violation {
        Violation {
            file: self.relative(file),
            code: code.to_string(),
            message: message.to_string(),
            source: line.trim().to_string(),
        }
    }

    /// The file relative to the directory, with `..` for the directories above it, and `/` as separator; absolute if
    /// they have no common root (on different drives).
    pub fn relative(&self, file: &str) -> String {
        let path = Path::new(file);
        let absolute = path.canonicalize().or_else(|_| std::path::absolute(path)).unwrap_or_else(|_| path.into());
        let (mut file_parts, mut dir_parts) = (absolute.components().peekable(), self.0.components().peekable());
        if file_parts.peek() != dir_parts.peek() {
            return absolute.to_string_lossy().replace('\\', "/");
        }
        while file_parts.peek().is_some() && file_parts.peek() == dir_parts.peek() {
            file_parts.next();
            dir_parts.next();
        }
        let up = dir_parts.map(|_| "..".to_string());
        up.chain(file_parts.map(|part| part.as_os_str().to_string_lossy().into_owned())).collect::<Vec<_>>().join("/")
    }
}

/// A loaded baseline: the frozen violations not yet matched by a reported one.
pub struct Baseline {
    pub dir: BaselineDir,
    remaining: HashMap<Violation, usize>,
}

impl Baseline {
    /// Reads a baseline file; errors start with its path.
    pub fn load(path: &Path) -> Result<Baseline, String> {
        let error = |message: String| format!("{}: {message}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| error(e.to_string()))?;
        let file: BaselineFile = serde_json::from_str(&text).map_err(|e| error(e.to_string()))?;
        if file.version != VERSION {
            return Err(error(format!("unsupported baseline version {} (expected {VERSION})", file.version)));
        }
        let mut remaining = HashMap::new();
        for Entry { file, code, message, source, count } in file.violations {
            *remaining.entry(Violation { file, code, message, source }).or_default() += count;
        }
        Ok(Baseline { dir: BaselineDir::of(path)?, remaining })
    }

    /// Reads a baseline file, or returns an empty baseline if there is none yet.
    pub fn load_or_empty(path: &Path) -> Result<Baseline, String> {
        if path.exists() {
            Baseline::load(path)
        } else {
            Ok(Baseline { dir: BaselineDir::of(path)?, remaining: HashMap::new() })
        }
    }

    /// Whether the violation is frozen; each frozen violation matches one violation found.
    pub fn take(&mut self, violation: &Violation) -> bool {
        match self.remaining.get_mut(violation) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        }
    }

    /// The number of frozen violations in the given files (relative, as in the baseline) that were not found.
    pub fn fixed(&self, files: &HashSet<String>) -> usize {
        self.remaining.iter().filter(|(v, _)| files.contains(&v.file)).map(|(_, count)| count).sum()
    }

    /// Writes the baseline with the violations found in the checked files (relative, as in the baseline) in place
    /// of those frozen in them, keeping the other files' violations; ordered by file, code, message and line text.
    pub fn write(self, path: &Path, checked: &HashSet<String>, found: Vec<Violation>) -> Result<(), String> {
        let mut counts: BTreeMap<Violation, usize> =
            self.remaining.into_iter().filter(|(v, count)| *count > 0 && !checked.contains(&v.file)).collect();
        for violation in found {
            *counts.entry(violation).or_default() += 1;
        }
        let violations = counts
            .into_iter()
            .map(|(Violation { file, code, message, source }, count)| Entry { file, code, message, source, count })
            .collect();
        let file = BaselineFile { version: VERSION, violations };
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())? + "\n";
        std::fs::write(path, text).map_err(|e| format!("{}: could not write file: {e}", path.display()))
    }
}
