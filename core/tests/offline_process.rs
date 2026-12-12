#[test]
fn offline_process_exchange() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_maumis-offline"))
        .output().expect("launch offline demo");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "offline transport received");
}
