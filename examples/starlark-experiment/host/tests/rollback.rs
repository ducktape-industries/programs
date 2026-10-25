#[test]
fn early_failures_do_not_prove_rollback() {
    let guest = std::env::var("SCRIPT_WASM").expect("SCRIPT_WASM");
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../cases");
    for (name, source) in [
        ("files-fail.star", "fail(\"before any child write\")"),
        ("files-fuel-fail.star", "fail(\"not fuel exhaustion\")"),
        (
            "access-deny-fail.star",
            "write(\"/shared/a\", \"attacker\")",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, source).unwrap();
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_starlark-host-probe"));
        command.arg(&guest);
        if name == "access-deny-fail.star" {
            for setup in [
                "files-success.star",
                "access-guard.star",
                "access-delegate.star",
            ] {
                command.arg(cases.join(setup));
            }
        }
        let output = command.arg(path).output().unwrap();
        assert!(!output.status.success(), "surviving mutation: {name}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("rollback prerequisite:"),
            "{name}: {stderr}"
        );
    }
}
