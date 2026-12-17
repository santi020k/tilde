use std::path::Path;
use std::process::{Command, Output};

fn tilde(directory: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tilde"))
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap()
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn json_ends_with_a_summary_that_counts_the_findings() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "a.md", "We recieve it.\n");
    write(temp.path(), "b.md", "All good.\n");
    let output = tilde(temp.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let lines: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["path"], "a.md");
    assert_eq!(lines[0]["column"], 4);
    assert_eq!(
        lines[1],
        serde_json::json!({"type": "summary", "version": 1, "files": 2, "findings": 1})
    );
}

#[test]
fn overlapping_paths_check_a_file_once() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "docs/a.md", "We recieve it.\n");
    let output = tilde(
        temp.path(),
        &[
            "check",
            "--format",
            "json",
            ".",
            "docs",
            "./docs/a.md",
            "docs/a.md",
        ],
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    let summary: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(summary["files"], 1);
    assert_eq!(summary["findings"], 1);
}

#[test]
fn exclusions_apply_to_walked_and_named_files() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "tilde.toml", "[files]\nexclude = [\"gen/\"]\n");
    write(temp.path(), ".gitignore", "ignored.md\n");
    for path in ["gen/a.md", "ignored.md", ".github/a.md"] {
        write(temp.path(), path, "recieve\n");
    }
    assert_eq!(tilde(temp.path(), &["check"]).status.code(), Some(0));
    let named = tilde(temp.path(), &["check", "gen/a.md", ".github/a.md"]);
    assert_eq!(named.status.code(), Some(0));
}

#[test]
fn inclusions_apply_to_walked_and_named_files() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "[files]\ninclude = [\"*.md\", \"/src/\"]\nexclude = [\"gen/\"]\n",
    );
    for path in [
        "docs/a.md",
        "src/deep/b.rs",
        "c.rs",
        "gen/d.md",
        "lib/src/e.rs",
    ] {
        write(temp.path(), path, "recieve\n");
    }
    let output = tilde(temp.path(), &["check"]);
    let text = String::from_utf8(output.stdout).unwrap().replace('\\', "/");
    let paths: Vec<_> = text
        .lines()
        .filter_map(|line| line.split(':').next())
        .collect();
    assert_eq!(paths, ["docs/a.md", "src/deep/b.rs"]);
    let named = tilde(temp.path(), &["check", "c.rs", "gen/d.md", "lib"]);
    assert_eq!(named.status.code(), Some(0));
}

#[test]
fn an_override_ignores_patterns_only_in_its_files() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "[[overrides]]\nfiles = [\"a.json\"]\nignore-patterns = ['\"slug\": \"[a-z-]+\"']\n",
    );
    for path in ["a.json", "b.json"] {
        write(temp.path(), path, "{\"slug\": \"recieve-it\"}\n");
    }
    assert_eq!(
        tilde(temp.path(), &["check", "a.json"]).status.code(),
        Some(0)
    );
    assert_eq!(
        tilde(temp.path(), &["check", "b.json"]).status.code(),
        Some(1)
    );
}

#[test]
fn finds_the_configuration_from_a_subdirectory_and_reads_files_outside_it() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(temp.path(), "tilde.toml", "words = [\"qwxzy\"]\n");
    write(temp.path(), "docs/a.md", "qwxzy\n");
    write(outside.path(), "b.md", "recieve\n");
    assert_eq!(
        tilde(&temp.path().join("docs"), &["check"]).status.code(),
        Some(0)
    );
    let path = outside.path().join("b.md");
    let output = tilde(temp.path(), &["check", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn problems_that_prevent_a_check_exit_with_two() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(
        tilde(temp.path(), &["check", "missing.md"]).status.code(),
        Some(2)
    );
    write(temp.path(), "tilde.toml", "wrods = []\n");
    let output = tilde(temp.path(), &["check"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("wrods"));
}
