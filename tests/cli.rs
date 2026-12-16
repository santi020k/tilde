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
