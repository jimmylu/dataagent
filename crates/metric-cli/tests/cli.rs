use std::process::Command;

#[test]
fn version_is_available_without_a_server() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_metric"))
        .arg("--version")
        .output()?;
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)?.starts_with("metric 0.1.0"));
    Ok(())
}

#[test]
fn invalid_bind_address_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_metric"))
        .args(["serve", "--bind", "invalid"])
        .output()?;
    assert_eq!(output.status.code(), Some(2));
    Ok(())
}
