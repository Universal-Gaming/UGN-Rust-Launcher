//! Missing UGN application configuration must refuse real sign-in before any HTTP request.
use std::io::ErrorKind;
use std::net::TcpListener;
use std::process::Command;

#[test]
fn missing_application_refuses_cli_sign_in_before_http_or_account_writes() {
    let root = tempfile::tempdir().unwrap();
    let trap = TcpListener::bind("127.0.0.1:0").unwrap();
    trap.set_nonblocking(true).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_horizon-launcher"))
        .args(["account", "sign-in"])
        .current_dir(root.path())
        .env("HOME", root.path())
        .env("HORIZON_HOME", root.path().join("game"))
        .env("HORIZON_LAUNCHER_HOME", root.path().join("launcher"))
        .env("XDG_DATA_HOME", root.path().join("data"))
        .env("XDG_CONFIG_HOME", root.path().join("config"))
        .env("XDG_CACHE_HOME", root.path().join("cache"))
        .env("HORIZON_LAUNCHER_TRASH", root.path().join("trash"))
        .env("HORIZON_LAUNCHER_CLIPBOARD", root.path().join("clipboard"))
        .env("HORIZON_LAUNCHER_DESKTOP", root.path().join("desktop"))
        .env("UGN_ONLINE_SETUP_HOME", root.path().join("online-setup"))
        .env("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1")
        .env("UGN_LAUNCHER_NO_UPDATE_CHECK", "1")
        .env("HORIZON_NO_KEYCHAIN", "1")
        .env("HORIZON_NO_AUDIO", "1")
        .env("HORIZON_TELEMETRY_URL", "off")
        // A blank run-time value also overrides any build-time registration.
        .env("HORIZON_MSA_CLIENT_ID", " ")
        .env(
            "HORIZON_MSA_MICROSOFT_ENDPOINT",
            format!("http://{}", trap.local_addr().unwrap()),
        )
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "error: This UGN preview hasn't enabled Microsoft sign-in for Minecraft yet. Contact UGN Studios. Game ownership verification remains required."
    );
    assert_eq!(trap.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    assert!(!root.path().join("launcher/accounts.json").exists());
    assert!(!root.path().join("game/sessions").exists());
}
