//! Red contract tests for the gitattributes normalization spec
//! (`docs/test-specs/phase-11/gitattributes-normalize.md`).
//!
//! These read the repository tree directly. They fail on the pre-implementation
//! tree and pass once the coder extends `.gitattributes`, writes the operator
//! draft for `.claude/`, and points the deferred entry at the draft.

use std::path::{Path, PathBuf};
use std::process::Command;

const TEXT_EXTENSIONS: [&str; 12] = [
    "ps1", "rs", "md", "java", "cs", "json", "toml", "yml", "proto", "py", "txt", "csv",
];

const BINARY_PATTERNS: [&str; 19] = [
    "fuzz/corpus/protobuf/*",
    "*.png",
    "*.jpg",
    "*.jpeg",
    "*.gif",
    "*.ico",
    "*.bmp",
    "*.webp",
    "*.dll",
    "*.exe",
    "*.pdb",
    "*.zip",
    "*.gz",
    "*.7z",
    "*.pdf",
    "*.woff",
    "*.woff2",
    "*.ttf",
    "*.bin",
];

const DRAFT_PATH: &str = "docs/agent-changes/gitattributes-agent-dir-normalize.md";
const DEFERRED_ID: &str = "DEF-2026-12-18-gitattributes-normalize";

fn repo_root() -> PathBuf {
    match PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent() {
        Some(parent) => parent.to_path_buf(),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")),
    }
}

fn read_normalized(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| format!("read {}: {error}", path.display()))
}

#[derive(Debug)]
struct Rule {
    pattern: String,
    attrs: Vec<String>,
}

fn parse_gitattributes(text: &str) -> Vec<Rule> {
    let mut rules = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let Some(pattern) = tokens.next() else {
            continue;
        };
        rules.push(Rule {
            pattern: pattern.to_string(),
            attrs: tokens.map(str::to_string).collect(),
        });
    }
    rules
}

fn has_rule(rules: &[Rule], pattern: &str, required: &[&str]) -> bool {
    rules.iter().any(|rule| {
        rule.pattern == pattern
            && required
                .iter()
                .all(|attr| rule.attrs.iter().any(|candidate| candidate == attr))
    })
}

fn has_text_rule(rules: &[Rule], pattern: &str) -> bool {
    rules.iter().any(|rule| {
        rule.pattern == pattern
            && rule.attrs.iter().any(|attr| attr == "eol=lf")
            && rule
                .attrs
                .iter()
                .any(|attr| attr == "text" || attr == "text=auto")
    })
}

fn entry_section<'a>(text: &'a str, id: &str) -> Option<&'a str> {
    let marker = format!("### {id}");
    let start = text.find(&marker)?;
    let rest = &text[start..];
    let end = rest[marker.len()..]
        .find("\n### ")
        .map(|offset| marker.len() + offset)
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

#[test]
fn gitattributes_normalizes_text_and_keeps_binaries_untouched() {
    let root = repo_root();
    let path = root.join(".gitattributes");
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let rules = parse_gitattributes(&text);
    let mut failures = Vec::new();

    if !has_rule(&rules, "*", &["text=auto", "eol=lf"]) {
        failures.push("missing `* text=auto eol=lf`".to_string());
    }
    for ext in TEXT_EXTENSIONS {
        let pattern = format!("*.{ext}");
        if !has_text_rule(&rules, &pattern) {
            failures.push(format!(
                "missing explicit LF rule for `{pattern}` (expected `{pattern} text eol=lf`)"
            ));
        }
    }
    for pattern in BINARY_PATTERNS {
        if !has_rule(&rules, pattern, &["binary"]) {
            failures.push(format!(
                "missing binary rule for `{pattern}` (expected `{pattern} binary`)"
            ));
        }
    }
    if rules.iter().any(|rule| {
        rule.pattern == "fuzz/corpus/config/*" && rule.attrs.iter().any(|attr| attr == "binary")
    }) {
        failures.push("fuzz/corpus/config/* is text and must not be marked binary".to_string());
    }

    assert!(
        failures.is_empty(),
        ".gitattributes:\n{}",
        failures.join("\n")
    );
}

#[test]
fn tracked_text_files_outside_agent_dir_are_lf() {
    let root = repo_root();
    let output = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-files", "--eol"])
        .output()
        .expect("run git ls-files --eol");
    assert!(
        output.status.success(),
        "git ls-files --eol failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for line in stdout.lines() {
        let Some((meta, path)) = line.split_once('\t') else {
            continue;
        };
        if path.starts_with(".claude/") {
            continue;
        }
        let mut fields = meta.split_whitespace();
        let index_eol = fields.next().unwrap_or("");
        let worktree_eol = fields.next().unwrap_or("");
        if index_eol == "i/-text" || worktree_eol == "w/-text" {
            continue;
        }
        checked += 1;
        let index_ok = matches!(index_eol, "i/lf" | "i/none");
        let worktree_ok = matches!(worktree_eol, "w/lf" | "w/none");
        if !index_ok || !worktree_ok {
            failures.push(format!("{path}: {index_eol} {worktree_eol}"));
        }
    }
    assert!(
        checked > 0,
        "git ls-files --eol returned no tracked text files"
    );
    assert!(
        failures.is_empty(),
        "tracked text files outside .claude/ are not LF:\n{}",
        failures.join("\n")
    );
}

#[test]
fn operator_draft_covers_agent_directory() {
    let root = repo_root();
    let path = root.join(DRAFT_PATH);
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let mut failures = Vec::new();
    if !text.contains("git add --renormalize .claude") {
        failures.push("missing exact `git add --renormalize .claude` command".to_string());
    }
    if !text.contains("git checkout -- .claude") {
        failures.push("missing `git checkout -- .claude` working-tree rewrite".to_string());
    }
    if !text.contains(".claude/") {
        failures.push("missing `.claude/` path".to_string());
    }
    if !text.contains("18") {
        failures.push("missing the 18-file count".to_string());
    }
    assert!(
        failures.is_empty(),
        "operator draft:\n{}",
        failures.join("\n")
    );
}

#[test]
fn deferred_entry_points_to_operator_draft() {
    let root = repo_root();
    let mut failures = Vec::new();

    let open_path = root.join("docs/deferred/open.md");
    match read_normalized(&open_path) {
        Ok(text) => {
            if entry_section(&text, DEFERRED_ID).is_some() {
                failures.push(format!(
                    "docs/deferred/open.md: `{DEFERRED_ID}` is resolved and must not stay open"
                ));
            }
        }
        Err(error) => failures.push(error),
    }

    let archive_path = root.join("docs/deferred/archive/2026-12.md");
    match read_normalized(&archive_path) {
        Ok(text) => match entry_section(&text, DEFERRED_ID) {
            Some(section) => {
                if !section.lines().next().unwrap_or("").contains("resolved") {
                    failures.push(format!(
                        "docs/deferred/archive/2026-12.md: `{DEFERRED_ID}` must be resolved"
                    ));
                }
                if !section.contains(DRAFT_PATH) {
                    failures.push(format!(
                        "docs/deferred/archive/2026-12.md: `{DEFERRED_ID}` must point to `{DRAFT_PATH}`"
                    ));
                }
            }
            None => failures.push(format!(
                "docs/deferred/archive/2026-12.md: missing `{DEFERRED_ID}` entry"
            )),
        },
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "deferred entry:\n{}",
        failures.join("\n")
    );
}
