// Original live child fixtures. No accounts, network or licensed game files.
const ACTIVE_CANCEL_TEST: &str =
    "java::tests::cancellation_reaps_active_probe_and_exporter_before_reuse";
const WAITER_CANCEL_TEST: &str = "java::tests::canceled_jvm_waiter_leaves_the_active_peer_running";

#[cfg(windows)]
impl ProbeChildMonitor {
    fn assert_running(&self) {
        // SAFETY: the monitor owns only its handshaken child's wait handle.
        assert_eq!(unsafe { probe_wait_object(self.0, 0) }, 258);
    }
}

#[cfg(unix)]
impl ProbeChildMonitor {
    fn assert_running(&self) {
        let mut status = 0;
        // SAFETY: this is the just-handshaken fixture's PID and writable status.
        assert_eq!(
            unsafe { libc::waitpid(self.0, &mut status, libc::WNOHANG) },
            0
        );
    }
}

fn cancellation_subprocess(test: &str, variable: &str) {
    let directory = EmbeddedFixtureDir::new();
    let root = &directory.0;
    fs::create_dir(root.join("installed-fixture")).unwrap();
    fs::create_dir(root.join("runtime-data")).unwrap();
    fs::write(
        root.join("owned-fixture-marker"),
        b"original private subprocess fixture",
    )
    .unwrap();
    compile_embedded_probe(root);
    let mut child = command(std::env::current_exe().unwrap());
    child
        .args(["--exact", test, "--nocapture"])
        .current_dir(root)
        .env(variable, root);
    let output = embedded_probe_output(
        child,
        ProbeLimits {
            timeout: Duration::from_secs(60),
            max_output: 64 * 1024,
        },
        None,
    )
    .unwrap();
    assert!(
        output.status.success(),
        "Cancellation fixture failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn cancellation_root(variable: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(variable)?);
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("horizon-embedded-runtime-fixture-"));
    assert_eq!(
        fs::read(root.join("owned-fixture-marker")).unwrap(),
        b"original private subprocess fixture"
    );
    Some(root)
}

fn cancellation_jdk(root: &Path, home: &Path, token: CancellationToken) -> Jdk {
    let mut jdk = fixture_jdk(root).with_cancellation(token);
    jdk.embedded.as_mut().unwrap().home = home.to_path_buf();
    jdk
}

fn blocked_exporter(jdk: &Jdk, home: &Path) -> Result<(), String> {
    let log = fs::File::create(home.join("original-export.log")).unwrap();
    jdk.invoke(
        crate::execution::Invocation {
            heap: Some(crate::execution::Heap::Gib1),
            target: crate::execution::Target::Class {
                classpath: "original-fixture-only",
                main: "OriginalCancellationFixture",
            },
            arguments: &["--owned-child-block".into()],
        },
        home,
        &log,
    )
}

fn next_original_exporter(root: &Path, home: &Path) {
    let mut jdk = fixture_jdk(root);
    jdk.embedded.as_mut().unwrap().home = home.to_path_buf();
    let log = fs::File::create(home.join("next-export.log")).unwrap();
    let report = home.join("completed-next-job.txt");
    jdk.invoke(
        crate::execution::Invocation {
            heap: Some(crate::execution::Heap::Mib512),
            target: crate::execution::Target::Class {
                classpath: "original-fixture-only",
                main: "OriginalNextFixture",
            },
            arguments: &["record".into(), report.display().to_string()],
        },
        home,
        &log,
    )
    .unwrap();
    assert!(
        report.is_file(),
        "A canceled predecessor kept the JVM lease"
    );
}

#[test]
fn pre_canceled_preparation_refuses_before_any_input_or_java_access() {
    let directory = EmbeddedFixtureDir::new();
    let root = &directory.0;
    let token = CancellationToken::new();
    token.cancel();
    let runtime = fixture_jdk(root).embedded.unwrap();
    let options = crate::Options {
        root: root.join("unread-and-uncreated-input"),
        import: true,
        minecraft_dir: Some(root.join("must-not-import")),
        server_jar: None,
        java_home: None,
        embedded_runtime: Some(runtime.clone()),
        cancellation: Some(token.clone()),
        inputs: Default::default(),
        output: Some(root.join("must-not-create-output")),
    };
    let say = |_: &str| panic!("A pre-canceled preparation emitted work progress");
    for result in [
        crate::prepare(&options, &say),
        crate::compile_exporters(&options, &say),
    ] {
        assert!(result.unwrap_err().contains("canceled"));
    }
    assert!(
        Jdk::from_embedded_with_cancellation(&runtime, 25, token.clone())
            .err()
            .unwrap()
            .contains("canceled")
    );
    assert!(fixture_jdk(root)
        .with_cancellation(token)
        .major()
        .unwrap_err()
        .contains("canceled"));
    assert_eq!(
        fs::read_dir(root).unwrap().count(),
        0,
        "A canceled job touched its inputs or outputs"
    );
}

#[test]
fn cancellation_reaps_active_probe_and_exporter_before_reuse() {
    const VARIABLE: &str = "HORIZON_ACTIVE_CANCELLATION_FIXTURE";
    let Some(root) = cancellation_root(VARIABLE) else {
        return cancellation_subprocess(ACTIVE_CANCEL_TEST, VARIABLE);
    };
    for probe in [true, false] {
        let home = root.join(if probe {
            "probe-cancel"
        } else {
            "export-cancel"
        });
        fs::create_dir(&home).unwrap();
        if probe {
            fs::write(home.join("probe-fixture-mode.txt"), "block").unwrap();
        }
        let token = CancellationToken::new();
        let jdk = cancellation_jdk(&root, &home, token.clone());
        std::thread::scope(|scope| {
            let (send, receive) = std::sync::mpsc::sync_channel(1);
            let child_jdk = &jdk;
            let child_home = &home;
            let worker = scope.spawn(move || {
                let result = if probe {
                    child_jdk.major().map(|_| ())
                } else {
                    blocked_exporter(child_jdk, child_home)
                };
                let _ = send.send(result);
            });
            let monitor = ProbeChildMonitor::new(wait_probe_marker(&home));
            monitor.assert_running();
            token.cancel();
            let result = receive
                .recv_timeout(Duration::from_secs(5))
                .expect("Cancellation did not end its owned child");
            worker.join().unwrap();
            assert!(result.unwrap_err().contains("canceled"));
            monitor.assert_reaped();
        });
        next_original_exporter(&root, &home);
    }
}

#[test]
fn canceled_jvm_waiter_leaves_the_active_peer_running() {
    const VARIABLE: &str = "HORIZON_WAITER_CANCELLATION_FIXTURE";
    let Some(root) = cancellation_root(VARIABLE) else {
        return cancellation_subprocess(WAITER_CANCEL_TEST, VARIABLE);
    };
    let active_home = root.join("active-owner");
    let waiter_home = root.join("canceled-waiter");
    for home in [&active_home, &waiter_home] {
        fs::create_dir(home).unwrap();
        fs::write(home.join("probe-fixture-mode.txt"), "block").unwrap();
    }
    let active_token = CancellationToken::new();
    let waiter_token = CancellationToken::new();
    let active_jdk = cancellation_jdk(&root, &active_home, active_token.clone());
    let waiter_jdk = cancellation_jdk(&root, &waiter_home, waiter_token.clone());
    std::thread::scope(|scope| {
        let (active_send, active_receive) = std::sync::mpsc::sync_channel(1);
        let active = scope.spawn(move || {
            let _ = active_send.send(active_jdk.major());
        });
        let monitor = ProbeChildMonitor::new(wait_probe_marker(&active_home));
        let (entered_send, entered_receive) = std::sync::mpsc::sync_channel(1);
        waiter_token.observe_lease_wait(entered_send);
        let (waiter_send, waiter_receive) = std::sync::mpsc::sync_channel(1);
        let waiter = scope.spawn(move || {
            let _ = waiter_send.send(waiter_jdk.major());
        });
        entered_receive
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        waiter_token.cancel();
        let refused = waiter_receive
            .recv_timeout(Duration::from_secs(5))
            .expect("Canceled lease waiter stayed blocked");
        waiter.join().unwrap();
        assert!(refused.unwrap_err().contains("canceled"));
        assert!(
            !waiter_home.join("probe-child-started.txt").exists(),
            "Canceled waiter spawned a JVM"
        );
        monitor.assert_running();
        assert!(
            matches!(
                active_receive.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ),
            "Canceling a waiter stopped its active peer"
        );
        active_token.cancel();
        assert!(active_receive
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap_err()
            .contains("canceled"));
        active.join().unwrap();
        monitor.assert_reaped();
    });
    next_original_exporter(&root, &waiter_home);
}

#[test]
fn canceled_preparation_folder_wait_preserves_its_active_owner() {
    let directory = EmbeddedFixtureDir::new();
    let root = &directory.0;
    let owner = crate::hold_lock(root, &|_| {}).unwrap();
    let token = CancellationToken::new();
    std::thread::scope(|scope| {
        let (waiting_send, waiting_receive) = std::sync::mpsc::sync_channel(1);
        let (result_send, result_receive) = std::sync::mpsc::sync_channel(1);
        let waiter_root = root.clone();
        let waiter_token = token.clone();
        let waiter = scope.spawn(move || {
            // This callback occurs only after the real file lock reports contention.
            let result = crate::hold_lock_cancellable(
                &waiter_root,
                &|_| {
                    waiting_send.send(()).unwrap();
                },
                Some(&waiter_token),
            )
            .map(drop);
            let _ = result_send.send(result);
        });
        waiting_receive
            .recv_timeout(Duration::from_secs(5))
            .expect("Preparation never reached its held folder lock");
        token.cancel();
        assert!(result_receive
            .recv_timeout(Duration::from_secs(5))
            .expect("Canceled folder waiter remained blocked")
            .unwrap_err()
            .contains("canceled"));
        waiter.join().unwrap();
        let contender = fs::OpenOptions::new()
            .write(true)
            .open(root.join(crate::LOCK))
            .unwrap();
        assert!(
            matches!(contender.try_lock(), Err(fs::TryLockError::WouldBlock)),
            "Canceling a waiter released its active peer's folder lock"
        );
    });
    drop(owner);
    let _next_owner = crate::hold_lock(root, &|_| {}).unwrap();
}
