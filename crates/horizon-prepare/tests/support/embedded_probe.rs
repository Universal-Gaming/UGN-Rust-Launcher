// Live original subprocesses handshake before blocking/flooding. OS process
// handles/waitpid verify that timeout, output refusal and Rust unwind reap them.
use std::io::BufRead;

const PROBE_TEST_ROOT: &str = "HORIZON_EMBEDDED_PROBE_TEST_ROOT";
const PROBE_TEST: &str = "java::tests::embedded_probe_limits_and_unwind_reap_owned_children";

#[cfg(windows)]
struct ProbeChildMonitor(*mut std::ffi::c_void);

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "OpenProcess"]
    fn probe_open_process(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    #[link_name = "WaitForSingleObject"]
    fn probe_wait_object(handle: *mut std::ffi::c_void, millis: u32) -> u32;
    #[link_name = "CloseHandle"]
    fn probe_close_handle(handle: *mut std::ffi::c_void) -> i32;
    #[link_name = "TerminateProcess"]
    fn probe_terminate_process(handle: *mut std::ffi::c_void, code: u32) -> i32;
}

#[cfg(windows)]
impl ProbeChildMonitor {
    fn new(pid: u32) -> Self {
        // SAFETY: opens only the just-handshaken fixture PID. Termination is
        // reserved for cleanup after an assertion catches a guard regression.
        let handle = unsafe { probe_open_process(0x0010_0001, 0, pid) };
        assert!(!handle.is_null(), "Cannot open own subprocess wait handle");
        Self(handle)
    }
    fn assert_reaped(&self) {
        // SAFETY: this monitor owns a valid SYNCHRONIZE handle.
        assert_eq!(
            unsafe { probe_wait_object(self.0, 0) },
            0,
            "Owned subprocess is still running"
        );
    }
}

#[cfg(windows)]
impl Drop for ProbeChildMonitor {
    fn drop(&mut self) {
        // SAFETY: this handle identifies only the owned fixture. Assertions run
        // first; their failure must not leave a blocked test process behind.
        unsafe {
            if probe_wait_object(self.0, 0) == 258 {
                probe_terminate_process(self.0, 1);
                probe_wait_object(self.0, 5000);
            }
        }
        // SAFETY: closes only this monitor's owned handle, exactly once.
        unsafe {
            probe_close_handle(self.0);
        }
    }
}

#[cfg(unix)]
struct ProbeChildMonitor(libc::pid_t);

#[cfg(unix)]
impl ProbeChildMonitor {
    fn new(pid: u32) -> Self {
        Self(pid.try_into().unwrap())
    }
    fn assert_reaped(&self) {
        let mut status = 0;
        // SAFETY: status is initialized/writable and this is the fixture's PID.
        let result = unsafe { libc::waitpid(self.0, &mut status, libc::WNOHANG) };
        assert_eq!(
            result, -1,
            "Owned subprocess was running or had not been reaped"
        );
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }
}

#[cfg(unix)]
impl Drop for ProbeChildMonitor {
    fn drop(&mut self) {
        let mut status = 0;
        // SAFETY: waitpid confirms this PID remains our live child before any
        // cleanup signal. ECHILD (including a reused unrelated PID) is ignored.
        unsafe {
            if libc::waitpid(self.0, &mut status, libc::WNOHANG) == 0 {
                libc::kill(self.0, libc::SIGKILL);
                libc::waitpid(self.0, &mut status, 0);
            }
        }
    }
}

fn wait_probe_marker(root: &Path) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match fs::read_to_string(root.join("probe-child-started.txt")) {
            Ok(text) => {
                if let Ok(pid) = text.parse() {
                    return pid;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("Cannot read own subprocess handshake: {error}"),
        }
        assert!(Instant::now() < deadline, "Own subprocess never handshook");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn bounded_probe_case(root: &Path, mode: &str, expected: &str) {
    let home = root.join(mode);
    fs::create_dir(&home).unwrap();
    fs::write(home.join("probe-fixture-mode.txt"), mode).unwrap();
    let mut jdk = fixture_jdk(root);
    jdk.embedded.as_mut().unwrap().home = home.clone();
    std::thread::scope(|scope| {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        let probe = scope.spawn(move || {
            let result = jdk.embedded_major(ProbeLimits {
                timeout: Duration::from_secs(2),
                max_output: 4096,
            });
            let _ = send.send(result);
        });
        let monitor = ProbeChildMonitor::new(wait_probe_marker(&home));
        if mode == "flood" {
            fs::write(home.join("probe-fixture-release"), b"release own fixture").unwrap();
        }
        let result = receive
            .recv_timeout(Duration::from_secs(5))
            .expect("Embedded probe exceeded its outer test deadline");
        probe.join().unwrap();
        let error = result.unwrap_err();
        assert!(error.contains(expected), "{error}");
        monitor.assert_reaped();
    });
}

#[test]
fn embedded_probe_limits_and_unwind_reap_owned_children() {
    if let Some(root) = std::env::var_os(PROBE_TEST_ROOT) {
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
        bounded_probe_case(&root, "block", "timed out");
        bounded_probe_case(&root, "flood", "output exceeded");

        let home = root.join("unwind");
        fs::create_dir(&home).unwrap();
        let jdk = fixture_jdk(&root);
        let mut command = jdk.command();
        command
            .arg("--owned-child-block")
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = OwnedChild(command.spawn().unwrap());
        let stdout = child.0.stdout.take().unwrap();
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut ready = String::new();
            let result = std::io::BufReader::new(stdout)
                .take(128)
                .read_line(&mut ready)
                .map(|_| ready);
            let _ = send.send(result);
        });
        let ready = receive
            .recv_timeout(Duration::from_secs(5))
            .expect("Owned unwind fixture did not handshake before its deadline")
            .expect("Owned unwind fixture handshake failed");
        assert_eq!(ready.trim(), "original-probe-fixture-ready");
        let monitor = ProbeChildMonitor::new(child.0.id());
        let lease = crate::execution::Policy::Embedded.lease(None).unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _lease = lease;
            let _child = child;
            panic!("original private unwind fixture");
        }));
        assert!(result.is_err());
        monitor.assert_reaped();
        assert!(
            crate::execution::Policy::Embedded.lease(None).is_err(),
            "Poisoned lease must refuse another process"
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
        .args(["--exact", PROBE_TEST, "--nocapture"])
        .current_dir(root)
        .env(PROBE_TEST_ROOT, root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Probe cleanup test failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
