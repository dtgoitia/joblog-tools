//! End-to-end tests for `joblog-tools tidy-up`.
//!
//! Most cases live in `tests/fixtures/tidy_up/<case>/`; see the README there
//! for the layout and placeholders.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use assert_fs::TempDir;
use assert_fs::prelude::*;
use chrono::Local;

const LOG_NAME: &str = "log.md";

fn cmd() -> Command {
    Command::cargo_bin("joblog-tools").unwrap()
}

fn today() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

fn fixture_dir(case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tidy_up")
        .join(case)
}

/// Reads a fixture file, if it exists, filling in the placeholders.
fn read_fixture(case: &str, file: &str, log_path: &Path) -> Option<String> {
    let content = fs::read_to_string(fixture_dir(case).join(file)).ok()?;
    Some(
        content
            .replace("{{today}}", &today())
            .replace("{{path}}", &log_path.display().to_string()),
    )
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    let prefix = format!("{LOG_NAME}-bak-");
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&prefix)
        })
        .collect()
}

/// Runs `tidy-up` on a copy of `<case>/before.md` and checks the outcome
/// against `<case>/expected.md` or `<case>/expected_stderr.txt`.
fn run_case(case: &str) {
    let dir = TempDir::new().unwrap();
    let log = dir.child(LOG_NAME);
    let log_path = log.path().to_path_buf();

    let before = read_fixture(case, "before.md", &log_path)
        .unwrap_or_else(|| panic!("fixture {case}/before.md is missing"));
    log.write_str(&before).unwrap();

    let expected = read_fixture(case, "expected.md", &log_path);
    let expected_stderr = read_fixture(case, "expected_stderr.txt", &log_path);
    assert!(
        expected.is_none() || expected_stderr.is_none(),
        "fixture {case} has both expected.md and expected_stderr.txt"
    );

    let output = cmd().arg("tidy-up").arg(&log_path).output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let after = fs::read_to_string(&log_path).unwrap();
    let backups = backups(dir.path());

    match expected_stderr {
        Some(expected_stderr) => {
            assert!(!output.status.success(), "expected failure; log:\n{after}");
            assert_eq!(stderr, expected_stderr);
        }
        None => assert!(output.status.success(), "unexpected failure: {stderr}"),
    }

    match expected {
        Some(expected) => {
            assert_eq!(after, expected, "log after tidy-up");
            assert_eq!(backups.len(), 1, "expected exactly one backup: {backups:?}");
            assert_eq!(
                fs::read_to_string(&backups[0]).unwrap(),
                before,
                "backup content"
            );
        }
        None => {
            assert_eq!(after, before, "log should be untouched");
            assert!(backups.is_empty(), "expected no backup: {backups:?}");
        }
    }
}

#[test]
fn help_shows_path_argument() {
    let output = cmd().args(["tidy-up", "-h"]).assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("<PATH>"), "{stdout}");
    assert!(
        stdout.contains("path to the log file to tidy up"),
        "{stdout}"
    );
}

#[test]
fn fails_when_log_does_not_exist() {
    let dir = TempDir::new().unwrap();
    let missing = dir.child("missing.md");
    let output = cmd().arg("tidy-up").arg(missing.path()).assert().failure();
    let stderr = String::from_utf8(output.get_output().stderr.clone()).unwrap();
    assert_eq!(
        stderr,
        format!(
            "error: provided job log does not exist: {}\n",
            missing.path().display()
        )
    );
    assert!(!missing.path().exists());
}

// The Python test's `before`/`expected` data, end to end.

#[test]
fn moves_pending_work_to_today() {
    run_case("moves_pending_work_to_today");
}

// Behaviour shared with the Python script.

#[test]
fn leaves_up_to_date_log_untouched() {
    run_case("leaves_up_to_date_log_untouched");
}

#[test]
fn leaves_log_dated_in_the_future_untouched() {
    run_case("leaves_log_dated_in_the_future_untouched");
}

#[test]
fn tidies_up_edge_cases() {
    run_case("tidies_up_edge_cases");
}

#[test]
fn fails_on_empty_file() {
    run_case("fails_on_empty_file");
}

#[test]
fn fails_on_one_space_indentation() {
    run_case("fails_on_one_space_indentation");
}

// Deviation 1: lines starting with `2` are entries (Python also rejects `{` and `}`).

#[test]
fn entries_starting_with_2() {
    run_case("entries_starting_with_2");
}

// Deviation 2: indentation errors report the correct line.

#[test]
fn fails_on_bad_indentation_in_entry_followed_by_another() {
    run_case("fails_on_bad_indentation_in_entry_followed_by_another");
}

#[test]
fn fails_on_bad_indentation_in_last_entry_of_file() {
    run_case("fails_on_bad_indentation_in_last_entry_of_file");
}

#[test]
fn fails_on_bad_indentation_in_day_followed_by_another() {
    run_case("fails_on_bad_indentation_in_day_followed_by_another");
}

// Deviation 3: clean errors for text before the first date and invalid dates.

#[test]
fn fails_on_text_before_first_date() {
    run_case("fails_on_text_before_first_date");
}

#[test]
fn fails_on_invalid_date() {
    run_case("fails_on_invalid_date");
}
