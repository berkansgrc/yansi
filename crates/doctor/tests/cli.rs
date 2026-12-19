use std::process::Command;

fn doctor() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pardus-cast-doctor"))
}

#[test]
fn cli_help_and_invalid_arguments_have_stable_exit_codes() {
    let help = doctor().arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--json"));
    let invalid = doctor().args(["--timeout-ms", "-1"]).output().unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}

#[test]
fn json_export_matches_stdout_and_existing_report_is_preserved() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pardus-cast-cli-{}-{unique}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let report_path = dir.join("report.json");
    let result = doctor()
        .args(["--json", "--timeout-ms", "100"])
        .arg("--output")
        .arg(&report_path)
        .output()
        .unwrap();
    assert!(matches!(result.status.code(), Some(0 | 1 | 3)));
    let document: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(document["schema_version"], 1);
    assert_eq!(document["platform"], std::env::consts::OS);
    assert_eq!(std::fs::read(&report_path).unwrap(), result.stdout);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&report_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    let original = std::fs::read(&report_path).unwrap();
    let again = doctor()
        .args(["--json", "--timeout-ms", "100"])
        .arg("--output")
        .arg(&report_path)
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(2));
    assert_eq!(std::fs::read(&report_path).unwrap(), original);
    std::fs::remove_dir_all(dir).unwrap();
}
