// Included in java::tests so private context plumbing can be exercised on Windows
// without pretending a writable scratch fixture is an installed Android runtime.
const EMBEDDED_TEST_ROOT: &str = "HORIZON_EMBEDDED_CONTEXT_TEST_ROOT";
const EMBEDDED_CONTEXT_TEST: &str = "java::tests::embedded_commands_keep_context_in_the_child";

struct EmbeddedFixtureDir(PathBuf);

impl EmbeddedFixtureDir {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "horizon-embedded-runtime-fixture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(real_path(root))
    }
}

impl Drop for EmbeddedFixtureDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture_jdk(root: &Path) -> Jdk {
    let native = root.join("installed-fixture");
    let java = executable(&native, "probe");
    // This private fixture tests the command/environment transport only. The
    // production constructor's filesystem refusal is tested independently below.
    Jdk {
        javac: root.join("must-not-run-javac"),
        java: java.clone(),
        embedded: Some(EmbeddedRuntime {
            executable: java,
            home: root.join("runtime-data"),
            native_library_dir: native,
        }),
        cancellation: None,
    }
}

fn context_file(path: &Path) -> std::collections::HashMap<String, String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| {
            let (key, value) = line.split_once('=').unwrap();
            (key.into(), value.into())
        })
        .collect()
}

fn assert_embedded_context(path: &Path, root: &Path) {
    let result = context_file(path);
    assert_eq!(
        result["JAVA_HOME"],
        root.join("runtime-data").display().to_string()
    );
    assert_eq!(
        result["LD_LIBRARY_PATH"],
        root.join("installed-fixture").display().to_string()
    );
    for name in ["HOME", "TMPDIR"] {
        assert_eq!(result[name], result["JAVA_HOME"]);
    }
    for name in ["user_home_argument", "temp_argument"] {
        assert_eq!(result[name], result["JAVA_HOME"]);
    }
    for name in [
        "JAVA_TOOL_OPTIONS",
        "_JAVA_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "LD_PRELOAD",
    ] {
        assert_eq!(result[name], "<unset>");
    }
}

#[test]
fn embedded_commands_keep_context_in_the_child() {
    if let Some(root) = std::env::var_os(EMBEDDED_TEST_ROOT) {
        let root = PathBuf::from(root);
        assert!(root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("horizon-embedded-runtime-fixture-"));
        assert_eq!(
            fs::read(root.join("owned-fixture-marker")).unwrap(),
            b"original private subprocess fixture"
        );
        let names = [
            "JAVA_HOME",
            "LD_LIBRARY_PATH",
            "LD_PRELOAD",
            "JAVA_TOOL_OPTIONS",
            "_JAVA_OPTIONS",
            "JDK_JAVA_OPTIONS",
            "HOME",
            "TMPDIR",
        ];
        let before: Vec<_> = names.iter().map(|name| std::env::var_os(name)).collect();
        let mut jdk = fixture_jdk(&root);
        assert_eq!(jdk.home(), root.join("runtime-data"));
        assert_eq!(jdk.major().unwrap(), 25);
        assert_embedded_context(&root.join("runtime-data/probe-context.txt"), &root);
        assert_eq!(
            context_file(&root.join("runtime-data/probe-context.txt"))["heap_argument"],
            "-Xmx1G"
        );

        // A public legacy field cannot redirect an embedded command away from
        // the immutable descriptor validated by the production constructor.
        jdk.java = root.join("must-not-execute");
        let report = root.join("direct-context.txt");
        let log = fs::File::create(root.join("direct.log")).unwrap();
        jdk.invoke(
            crate::execution::Invocation {
                heap: Some(crate::execution::Heap::Gib2),
                target: crate::execution::Target::Class {
                    classpath: "unused",
                    main: "OriginalRecordFixture",
                },
                arguments: &["record".into(), report.display().to_string()],
            },
            &root,
            &log,
        )
        .unwrap();
        assert_embedded_context(&report, &root);
        assert_eq!(context_file(&report)["heap_argument"], "-Xmx1G");
        assert!(jdk
            .java(&[], Some(&root), &log)
            .unwrap_err()
            .contains("structured"));
        assert!(jdk
            .javac(25, &[], &log)
            .unwrap_err()
            .contains("precompiled"));

        let say = |_: &str| {};
        let stage = || {};
        let run = crate::Run {
            root: root.clone(),
            local: root.clone(),
            resources: root.join("resources"),
            jdk: fixture_jdk(&root),
            java_major: 25,
            server: root.join("unused-server"),
            client: root.join("unused-client"),
            server_classpath: String::new(),
            client_classpath: String::new(),
            server_from_client: false,
            bundles: std::sync::Mutex::new(None),
            workers: [
                std::sync::Mutex::new(None),
                std::sync::Mutex::new(None),
                std::sync::Mutex::new(None),
            ],
            previous: crate::Value::Object(vec![]),
            origin: crate::Value::Object(vec![]),
            log: &say,
            stage: &stage,
            inputs: Default::default(),
        };
        {
            let error =
                crate::worker::Worker::new(&run, "fixture", &root.join("classes"), "unused")
                    .err()
                    .expect("embedded preparation must not retain a worker JVM");
            assert!(error.contains("does not retain"), "{error}");
            assert!(!root.join("worker-context.txt").exists());
        }

        let probe = executable(&root.join("installed-fixture"), "probe");
        let desktop = Jdk::from_tools(&probe, &probe);
        assert_eq!(desktop.home(), root);
        let report = root.join("desktop-context.txt");
        desktop
            .java(
                &["record".into(), report.display().to_string()],
                Some(&root),
                &log,
            )
            .unwrap();
        let result = context_file(&report);
        assert_eq!(result["JAVA_HOME"], "ambient-java-home");
        assert_eq!(result["LD_LIBRARY_PATH"], "ambient-library-path");
        assert_eq!(result["LD_PRELOAD"], "<unset>");
        assert_eq!(result["user_home_argument"], "<unset>");
        assert_eq!(result["temp_argument"], "<unset>");
        let desktop_run = crate::Run {
            jdk: Jdk::from_tools(&probe, &probe),
            ..run
        };
        {
            let mut worker = crate::worker::Worker::new(
                &desktop_run,
                "desktop-fixture",
                &root.join("classes"),
                "unused",
            )
            .unwrap();
            worker
                .run("OriginalFixture", &[], &root.join("request.log"))
                .unwrap();
            let first = context_file(&root.join("worker-context.txt"));
            assert_eq!(first["JAVA_HOME"], "ambient-java-home");
            assert_eq!(first["heap_argument"], "-Xmx2G");
            worker
                .run("OriginalFixture", &[], &root.join("request.log"))
                .unwrap();
            assert_eq!(
                context_file(&root.join("worker-context.txt"))["pid"],
                first["pid"]
            );
        }
        let after: Vec<_> = names.iter().map(|name| std::env::var_os(name)).collect();
        assert!(
            before == after,
            "A child Java command changed the parent environment"
        );
        return;
    }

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
    let output = command(std::env::current_exe().unwrap())
        .args(["--exact", EMBEDDED_CONTEXT_TEST, "--nocapture"])
        .current_dir(root)
        .env(EMBEDDED_TEST_ROOT, root)
        .env("JAVA_HOME", "ambient-java-home")
        .env("LD_LIBRARY_PATH", "ambient-library-path")
        .env("LD_PRELOAD", "ugn-nonexistent-subprocess-fixture.so")
        .env("JAVA_TOOL_OPTIONS", "-Dugn.original.fixture=ambient")
        .env("_JAVA_OPTIONS", "-Dugn.original.fixture=ambient")
        .env("JDK_JAVA_OPTIONS", "-Dugn.original.fixture=ambient")
        .env("HOME", root.join("ambient-home"))
        .env("TMPDIR", root.join("ambient-tmp"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Isolated child failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn compile_embedded_probe(root: &Path) {
    let probe = executable(&root.join("installed-fixture"), "probe");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = command(rustc)
        .arg("--edition=2021")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/embedded_java_probe.rs"))
        .arg("-o")
        .arg(&probe)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Fixture compilation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn embedded_runtime_refuses_writable_installations_and_code_symlinks() {
    let directory = EmbeddedFixtureDir::new();
    let native = directory.0.join("native");
    let home = directory.0.join("data");
    fs::create_dir(&native).unwrap();
    fs::create_dir(&home).unwrap();
    let java = native.join("libjava-launcher.so");
    fs::copy(std::env::current_exe().unwrap(), &java).unwrap();
    assert!(EmbeddedRuntime::new(java.clone(), home.clone(), native.clone()).is_err());
    #[cfg(any(target_os = "android", target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::{symlink, PermissionsExt};
        fs::set_permissions(&java, fs::Permissions::from_mode(0o555)).unwrap();
        // Read-only file bits do not stop replacement through a writable parent.
        assert!(EmbeddedRuntime::new(java.clone(), home.clone(), native.clone()).is_err());
        let link = native.join("libjava-link.so");
        symlink(&java, &link).unwrap();
        let error = EmbeddedRuntime::new(link, home, native).err().unwrap();
        assert!(error.contains("canonical"), "{error}");
    }
}

#[test]
fn embedded_preparation_requires_the_verified_bundle_before_java_or_import() {
    let directory = EmbeddedFixtureDir::new();
    let root = &directory.0;
    fs::write(
        root.join("research-lock.json"),
        br#"{"minecraft":{"version":"fixture","java_major":25}}"#,
    )
    .unwrap();
    let options = crate::Options {
        root: root.clone(),
        import: true,
        minecraft_dir: None,
        server_jar: None,
        java_home: Some(root.join("must-not-discover")),
        embedded_runtime: fixture_jdk(root).embedded,
        cancellation: None,
        inputs: Default::default(),
        output: None,
    };
    let error = crate::prepare(&options, &|_| {}).unwrap_err();
    assert!(
        error.contains("verified shipped exporter bundle"),
        "{error}"
    );
    assert!(!root.join(".local").exists());
    assert!(!root.join("probe-context.txt").exists());
    assert!(!root.join("runtime-data/probe-context.txt").exists());
}
