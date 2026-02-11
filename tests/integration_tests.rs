use std::collections::HashSet;
use std::process::Command;

#[test]
fn test_cli_basic_transactions() {
    let input_path = "tests/fixtures/basic.csv";
    let expected = include_str!("fixtures/basic_expected.csv");
    run_cli_test(input_path, expected, &[]);
}

#[test]
fn test_cli_disputes_and_chargebacks() {
    let input_path = "tests/fixtures/disputes.csv";
    let expected = include_str!("fixtures/disputes_expected.csv");
    run_cli_test(input_path, expected, &[]);
}

#[test]
fn test_cli_failures_traced() {
    let input_path = "tests/fixtures/failures.csv";
    let expected = include_str!("fixtures/failures_expected.csv");
    run_cli_test(
        input_path,
        expected,
        &["Insufficient funds", "Failed to parse CSV record"],
    );
}

fn run_cli_test(input_path: &str, expected_csv: &str, expected_stderr_contains: &[&str]) {
    let bin_path = env!("CARGO_BIN_EXE_toy-payments-engine");

    let output = Command::new(bin_path)
        .arg(input_path)
        .output()
        .expect("Failed to execute binary");

    if !output.status.success() {
        panic!(
            "Binary failed with status {}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // Parse stdout and stderr as UTF-8 strings
    let actual_output = String::from_utf8(output.stdout).expect("Invalid UTF-8 output");
    let actual_stderr = String::from_utf8_lossy(&output.stderr);

    // Check stderr for expected patterns
    for pattern in expected_stderr_contains {
        assert!(
            actual_stderr.contains(pattern),
            "stderr did not contain expected pattern: '{}'\nActual stderr:\n{}",
            pattern,
            actual_stderr
        );
    }

    // Compare sets of lines to ignore row ordering and normalize whitespace
    let actual_lines: HashSet<_> = actual_output.trim().lines().map(|l| l.trim()).collect();
    let expected_lines: HashSet<_> = expected_csv.trim().lines().map(|l| l.trim()).collect();

    assert_eq!(
        actual_lines, expected_lines,
        "Output mismatch for input file: {}\nActual:\n{}\nExpected:\n{}",
        input_path, actual_output, expected_csv
    );
}
