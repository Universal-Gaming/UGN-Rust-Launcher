// Actual original child processes record their live overlap and received JVM
// options. This does not execute Java, a game, accounts or protected resources.
use crate::execution::{Heap, Invocation, Policy, Target};

const EXECUTION_ROOT: &str = "HORIZON_EMBEDDED_EXECUTION_TEST_ROOT";
const EXECUTION_TEST: &str =
    "java::tests::embedded_execution_is_serial_capped_and_preserves_desktop";

fn execution_case(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir(&path).unwrap();
    fs::write(
        path.join("owned-execution-marker"),
        b"original exporter concurrency fixture",
    )
    .unwrap();
    path
}

fn observed_counter(root: &Path) -> Vec<u32> {
    fs::read_to_string(root.join("subprocess-counter.txt"))
        .unwrap()
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect()
}

fn invoke_fixture(
    jdk: &Jdk,
    root: &Path,
    id: usize,
    overlap: usize,
    heap: Option<Heap>,
    jar: bool,
) -> Result<(), String> {
    let jar_path = root.join("original-fixture.jar");
    let target = if jar {
        Target::Jar {
            path: &jar_path,
            bundler_main: Some("net.minecraft.data.Main"),
        }
    } else {
        Target::Class {
            classpath: "unused-original-fixture",
            main: "dev.ugnstudios.OriginalExecutionFixture",
        }
    };
    let args = [
        "execution-fixture".into(),
        root.display().to_string(),
        format!("request-{id}"),
        overlap.to_string(),
        "--reports".into(),
        "--output".into(),
        "out".into(),
        "-Xmx8G".into(),
    ];
    let log = fs::File::create(root.join(format!("request-{id}.log"))).unwrap();
    jdk.invoke(
        Invocation {
            heap,
            target,
            arguments: &args,
        },
        root,
        &log,
    )
}

fn run_policy_lanes(jdk: &Jdk, root: &Path, expected_overlap: usize) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let mut lanes: Vec<crate::pool::Lane<'_, ()>> = Vec::new();
    for id in 0..2 {
        let active = &active;
        let peak = &peak;
        lanes.push(Box::new(move || {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            let result = invoke_fixture(
                jdk,
                root,
                id,
                expected_overlap,
                (id == 0).then_some(Heap::Gib2),
                id == 1,
            );
            active.fetch_sub(1, Ordering::SeqCst);
            result
        }));
    }
    crate::pool::lanes(lanes, jdk.execution()).unwrap();
    assert_eq!(active.load(Ordering::SeqCst), 0);
    peak.load(Ordering::SeqCst)
}

fn assert_invocation_arguments(root: &Path, id: usize, expected_heap: &str, jar: bool) {
    let result = context_file(&root.join(format!("request-{id}.txt")));
    assert_eq!(result["heap_argument"], expected_heap);
    assert_eq!(result["post_main_heap_argument"], "-Xmx8G");
    assert_eq!(
        fs::canonicalize(&result["cwd"]).unwrap(),
        fs::canonicalize(root).unwrap()
    );
    assert_eq!(result["report_arguments_preserved"], "true");
    assert_eq!(
        result["bundler_main_argument"],
        if jar {
            "net.minecraft.data.Main"
        } else {
            "<unset>"
        }
    );
}

#[test]
fn embedded_execution_is_serial_capped_and_preserves_desktop() {
    if let Some(root) = std::env::var_os(EXECUTION_ROOT) {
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
        let original_jobs = std::env::var_os("HORIZON_PREPARE_JOBS");
        let embedded = fixture_jdk(&root);
        let serial = execution_case(&root, "embedded-lanes");
        assert_eq!(run_policy_lanes(&embedded, &serial, 1), 1);
        assert_eq!(observed_counter(&serial), [0, 1, 2]);
        assert_invocation_arguments(&serial, 0, "-Xmx1G", false);
        assert_invocation_arguments(&serial, 1, "-Xmx1G", true);
        let invalid_log = fs::File::create(serial.join("invalid-main.log")).unwrap();
        let error = embedded
            .invoke(
                Invocation {
                    heap: Some(Heap::Gib2),
                    target: Target::Class {
                        classpath: "unused",
                        main: "-Xmx8G",
                    },
                    arguments: &[],
                },
                &serial,
                &invalid_log,
            )
            .unwrap_err();
        assert!(error.contains("Invalid exporter main class"), "{error}");
        assert_eq!(observed_counter(&serial), [0, 1, 2]);

        // Two separately constructed descriptors still share the process permit.
        let shared = execution_case(&root, "separate-descriptors");
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let mut threads = vec![];
            for id in 0..2 {
                let jdk = fixture_jdk(&root);
                let barrier = &barrier;
                let shared = &shared;
                threads.push(scope.spawn(move || {
                    barrier.wait();
                    invoke_fixture(
                        &jdk,
                        shared,
                        id,
                        1,
                        Some(if id == 0 { Heap::Mib512 } else { Heap::Mib768 }),
                        false,
                    )
                }));
            }
            for thread in threads {
                thread.join().unwrap().unwrap();
            }
        });
        assert_eq!(observed_counter(&shared), [0, 1, 2]);
        assert_invocation_arguments(&shared, 0, "-Xmx512M", false);
        assert_invocation_arguments(&shared, 1, "-Xmx768M", false);

        let probe = executable(&root.join("installed-fixture"), "probe");
        let desktop = Jdk::from_tools(&probe, &probe);
        let parallel = execution_case(&root, "desktop-lanes");
        assert_eq!(run_policy_lanes(&desktop, &parallel, 2), 2);
        assert_eq!(observed_counter(&parallel), [0, 2, 2]);
        assert_invocation_arguments(&parallel, 0, "-Xmx2G", false);
        assert_invocation_arguments(&parallel, 1, "<unset>", true);
        assert!(matches!(desktop.execution(), Policy::Desktop));
        assert!(
            original_jobs == std::env::var_os("HORIZON_PREPARE_JOBS"),
            "policy changed the parent environment"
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
        .args(["--exact", EXECUTION_TEST, "--nocapture"])
        .current_dir(root)
        .env(EXECUTION_ROOT, root)
        .env("HORIZON_PREPARE_JOBS", "4")
        .env("HOME", root.join("ambient-home"))
        .env("TMPDIR", root.join("ambient-tmp"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Execution subprocess test failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
