mod support;

#[test]
fn version_is_available_without_a_server() -> Result<(), Box<dyn std::error::Error>> {
    let output = support::metric().arg("--version").output()?;
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)?.starts_with("metric 0.2.0"));
    Ok(())
}

#[test]
fn invalid_bind_address_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let output = support::server_command()
        .args(["--bind", "invalid"])
        .output()?;
    assert_eq!(output.status.code(), Some(2));
    let server = support::Server::start(&mut support::server_command())?;
    let output = support::metric()
        .env("METRIC_CATALOG_ADDR", server.1.as_str())
        .args(["serve", "--help"])
        .output()?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    Ok(())
}
