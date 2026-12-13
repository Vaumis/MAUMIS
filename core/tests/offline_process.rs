#[test]
fn offline_process_exchange() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_maumis-offline"))
        .output().expect("launch offline demo");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "offline transport received");
}

fn run_fault(arg: &str, expected_error: &str) {
    let start = std::time::Instant::now();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_maumis-offline"))
        .arg(arg).output().expect("launch fault demonstration");
    assert!(!output.status.success(), "{arg} unexpectedly succeeded");
    assert!(output.stdout.is_empty(), "{arg} published an incomplete result");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(expected_error), "{arg}: {stderr}");
    // Generous CI tolerance, still well below the injected 60-second stall.
    assert!(start.elapsed() < std::time::Duration::from_secs(30), "{arg} did not stop promptly");
}

#[test]
fn deadline_covers_missing_reply() {
    run_fault("--test-stall-before", "offline exchange deadline exceeded");
}

#[test]
fn deadline_covers_reply_without_eof() {
    run_fault("--test-stall-after", "offline exchange deadline exceeded");
}

#[test]
fn extra_frame_is_rejected() {
    run_fault("--test-extra", "unexpected extra frame");
}

#[test]
fn successful_frame_without_successful_exit_is_rejected() {
    run_fault("--test-failed-exit", "worker exited unsuccessfully");
}
