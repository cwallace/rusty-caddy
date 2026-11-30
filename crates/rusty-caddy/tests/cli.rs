use std::process::Command;

#[test]
fn validates_example_without_listening() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/hello.json");
    let output = Command::new(env!("CARGO_BIN_EXE_rusty-caddy"))
        .args(["validate", "--config", example])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("configuration valid"));
}

#[test]
fn missing_configuration_exits_unsuccessfully() {
    let output = Command::new(env!("CARGO_BIN_EXE_rusty-caddy"))
        .args(["validate", "--config", "does-not-exist.json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("error:"));
}
