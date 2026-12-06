#![cfg(unix)]

use std::fs;
use std::io;
use std::process::Stdio;

mod support;
use support::{archive, assert_success, Fixture};

// This target has one test so no other test in this process can launch a
// child while a pipe reader is open. On macOS the standard library sets
// close-on-exec after opening the pipe, which leaves an inheritance window.
#[test]
fn closed_stdout_reports_only_errors_before_output() {
    scan_accepts_closed_stdout_even_when_assets_are_invalid();
    inspection_commands_accept_an_already_closed_stdout();
    input_errors_still_fail_with_closed_stdout();
    extraction_finishes_before_accepting_closed_stdout();
    extraction_errors_still_fail_with_closed_stdout();
}

fn closed_stdout() -> Stdio {
    // The reader is gone before the child can write its first byte.
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    Stdio::from(writer)
}

fn scan_accepts_closed_stdout_even_when_assets_are_invalid() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("test.mix"), archive(&[b"RIFF"])).unwrap();
    let output = fixture
        .command("scan")
        .stdout(closed_stdout())
        .output()
        .unwrap();
    assert_success(&output);
}

fn inspection_commands_accept_an_already_closed_stdout() {
    let fixture = Fixture::new();
    for verb in ["info", "list", "names", "scan", "vfs", "rules"] {
        let output = fixture
            .command(verb)
            .stdout(closed_stdout())
            .output()
            .unwrap();
        assert_success(&output);
    }
    let output = fixture
        .command("rules")
        .arg("TEST")
        .stdout(closed_stdout())
        .output()
        .unwrap();
    assert_success(&output);
}

fn input_errors_still_fail_with_closed_stdout() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("test.mix"), b"invalid").unwrap();
    let output = fixture
        .command("names")
        .stdout(closed_stdout())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .starts_with("error:"));
}

fn extraction_finishes_before_accepting_closed_stdout() {
    let fixture = Fixture::new();
    let outdir = fixture.0.join("extracted");
    let output = fixture
        .command("extract")
        .arg("1")
        .arg(&outdir)
        .stdout(closed_stdout())
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(fs::read(outdir.join("1")).unwrap(), b"x");
}

fn extraction_errors_still_fail_with_closed_stdout() {
    let fixture = Fixture::new();
    let output = fixture
        .command("extract")
        .arg("1")
        .arg(fixture.0.join("test.mix"))
        .stdout(closed_stdout())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .starts_with("error:"));
}
