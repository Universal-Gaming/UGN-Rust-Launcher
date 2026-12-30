//! Java discovery and execution for the vanilla exporters. They call Mojang's own code, so they
//! stay Java; everything around them is here.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::cancellation::{self, CancellationToken};

pub struct Jdk {
    pub javac: PathBuf,
    pub java: PathBuf,
    embedded: Option<EmbeddedRuntime>,
    cancellation: Option<CancellationToken>,
}

/// An installed native executable and its separate private runtime-data home.
/// Locations do not grant ownership or authorize downloads. The Android caller
/// must separately verify the APK runtime's complete inventory/build proof.
#[derive(Clone)]
pub struct EmbeddedRuntime {
    executable: PathBuf,
    home: PathBuf,
    native_library_dir: PathBuf,
}

impl EmbeddedRuntime {
    /// Accept only direct, installed code the current process cannot replace.
    /// Writable runtime data may live elsewhere; no executable is copied there.
    pub fn new(
        executable: PathBuf,
        home: PathBuf,
        native_library_dir: PathBuf,
    ) -> Result<Self, String> {
        validate_installed_code(&executable, &native_library_dir)?;
        let home = fs::canonicalize(&home).map_err(|e| format!("{}: {e}", home.display()))?;
        if !home.is_dir() || home == native_library_dir || home.starts_with(&native_library_dir) {
            return Err("Embedded Java needs a separate runtime-data directory".into());
        }
        Ok(Self {
            executable,
            home,
            native_library_dir,
        })
    }

    fn configure(&self, command: &mut Command) {
        command
            .env("JAVA_HOME", &self.home)
            .env("LD_LIBRARY_PATH", &self.native_library_dir)
            .env("HOME", &self.home)
            .env("TMPDIR", &self.home)
            .env_remove("LD_AUDIT");
        // Unix OpenJDK obtains these defaults from passwd/P_tmpdir, so merely
        // setting HOME/TMPDIR does not isolate Java's own file locations.
        for property in ["-Duser.home=", "-Djava.io.tmpdir="] {
            let mut option = OsString::from(property);
            option.push(&self.home);
            command.arg(option);
        }
    }
}

#[cfg(any(target_os = "android", target_os = "linux", target_os = "macos"))]
fn validate_installed_code(executable: &Path, native_library_dir: &Path) -> Result<(), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;

    // Bionic deliberately rejects AT_EACCESS: Android app real/effective IDs
    // are identical. Refuse unusual set-ID callers instead of guessing.
    #[cfg(target_os = "android")]
    // SAFETY: these identity queries have no pointer arguments or side effects.
    if unsafe { libc::getuid() != libc::geteuid() || libc::getgid() != libc::getegid() } {
        return Err("Embedded Java cannot validate a set-ID process".into());
    }
    // SAFETY: geteuid has no pointer arguments or side effects.
    let process_uid = unsafe { libc::geteuid() };
    let accessible = |path: &Path, mode| -> Result<bool, String> {
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
        #[cfg(target_os = "android")]
        let result = {
            // SAFETY: path is a live NUL-terminated string; this performs no write.
            unsafe { libc::access(path.as_ptr(), mode) }
        };
        #[cfg(not(target_os = "android"))]
        let result = {
            // SAFETY: path is a live NUL-terminated string; this performs no write.
            unsafe { libc::faccessat(libc::AT_FDCWD, path.as_ptr(), mode, libc::AT_EACCESS) }
        };
        if result == 0 {
            return Ok(true);
        }
        let error = std::io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::EACCES | libc::EPERM | libc::EROFS) => Ok(false),
            _ => Err(format!("Cannot verify embedded Java permissions: {error}")),
        }
    };
    for path in [executable, native_library_dir] {
        if !path.is_absolute()
            || fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))? != path
        {
            return Err(
                "Embedded Java code paths must be canonical and contain no symlinks".into(),
            );
        }
        // An unwritable file inside a writable ancestor can still be replaced.
        for ancestor in path.ancestors() {
            let metadata = fs::symlink_metadata(ancestor).map_err(|e| e.to_string())?;
            if metadata.file_type().is_symlink()
                || metadata.uid() == process_uid
                || accessible(ancestor, libc::W_OK)?
            {
                return Err(
                    "Embedded Java code and its ancestors must be installed read-only".into(),
                );
            }
        }
    }
    if !executable.is_file()
        || !native_library_dir.is_dir()
        || executable.parent() != Some(native_library_dir)
    {
        return Err(
            "Embedded Java must execute a direct file in its native library directory".into(),
        );
    }
    if !accessible(executable, libc::X_OK)? {
        return Err("The installed embedded Java file is not executable".into());
    }
    for entry in fs::read_dir(native_library_dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension() == Some(OsStr::new("so")) {
            let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || metadata.uid() == process_uid
                || accessible(&path, libc::W_OK)?
            {
                return Err(
                    "Embedded Java native libraries must be regular installed read-only files"
                        .into(),
                );
            }
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "linux", target_os = "macos")))]
fn validate_installed_code(_: &Path, _: &Path) -> Result<(), String> {
    Err("Installed embedded Java validation is unavailable on this platform".into())
}

const TIMEOUT: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy)]
struct ProbeLimits {
    timeout: Duration,
    max_output: usize,
}

const EMBEDDED_PROBE: ProbeLimits = ProbeLimits {
    timeout: Duration::from_secs(30),
    max_output: 64 * 1024,
};

/// Scoped ownership also covers Rust unwinding. Already-reaped success never
/// signals a PID that the operating system may since have assigned elsewhere.
struct OwnedChild(Child);

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

type ProbePipeResult = (usize, Result<Vec<u8>, String>);

fn read_probe_pipe(
    pipe: impl Read + Send + 'static,
    index: usize,
    limit: usize,
    send: std::sync::mpsc::SyncSender<ProbePipeResult>,
) {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Cannot read embedded Java probe: {e}"))
            .and_then(|_| {
                if bytes.len() <= limit {
                    Ok(bytes)
                } else {
                    Err("Embedded Java probe output exceeded its limit".into())
                }
            });
        let _ = send.send((index, result));
    });
}

fn embedded_probe_output(
    mut command: Command,
    limits: ProbeLimits,
    token: Option<&CancellationToken>,
) -> Result<Output, String> {
    cancellation::check(token)?;
    let mut child = OwnedChild(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start embedded Java probe: {e}"))?,
    );
    let stdout = child
        .0
        .stdout
        .take()
        .ok_or("Embedded Java probe stdout is unavailable")?;
    let stderr = child
        .0
        .stderr
        .take()
        .ok_or("Embedded Java probe stderr is unavailable")?;
    let (send, receive) = std::sync::mpsc::sync_channel(2);
    read_probe_pipe(stdout, 0, limits.max_output, send.clone());
    read_probe_pipe(stderr, 1, limits.max_output, send);
    let start = Instant::now();
    let mut status = None;
    let mut output = [None, None];
    loop {
        cancellation::check(token)?;
        loop {
            match receive.try_recv() {
                Ok((index, bytes)) => output[index] = Some(bytes?),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected)
                    if output.iter().all(Option::is_some) =>
                {
                    break
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    return Err("Embedded Java probe output stopped unexpectedly".into())
                }
            }
        }
        if status.is_none() {
            status = child.0.try_wait().map_err(|e| e.to_string())?;
        }
        if let Some(status) = status
            .as_ref()
            .filter(|_| output.iter().all(Option::is_some))
        {
            return Ok(Output {
                status: *status,
                stdout: output[0].take().unwrap(),
                stderr: output[1].take().unwrap(),
            });
        }
        if start.elapsed() >= limits.timeout {
            return Err("Embedded Java probe timed out".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Options for every JVM preparing starts (the exporters, the data generator, javac with `-J`).
/// They are short batch jobs that run side by side: the C2 compiler's background work costs
/// more CPU than it wins back, and the serial collector keeps their heaps small. Measured on the
/// pinned jars, a fresh preparation took 105 s with the defaults and 63-66 s with these, same
/// output; the serial collector was as fast as the parallel one and its JVMs together took
/// 1.25 GB instead of 2 GB.
pub(crate) const BATCH_OPTIONS: [&str; 2] = ["-XX:TieredStopAtLevel=1", "-XX:+UseSerialGC"];

/// The variables a JVM reads extra options from. A collector chosen there, such as a player's
/// global `-XX:+UseZGC`, stops a JVM started with [`BATCH_OPTIONS`]: "Multiple garbage collectors
/// selected" (#10067).
const JVM_OPTION_VARS: [&str; 3] = ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS"];

/// Exporters and JDK probes write to pipes or log files: on Windows they open no terminal. They
/// run with [`BATCH_OPTIONS`] alone, whatever options the player's environment sets for Java.
pub(crate) fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    for var in JVM_OPTION_VARS {
        command.env_remove(var);
    }
    // Keep host native preloads out of every Java child, without changing the
    // parent process's environment.
    command.env_remove("LD_PRELOAD");
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = command;
        command.creation_flags(CREATE_NO_WINDOW);
        command
    };
    command
}

fn executable(dir: &Path, name: &str) -> PathBuf {
    dir.join(if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    })
}

/// `fs::canonicalize`, without the `\\?\` prefix it gives a Windows drive path: the
/// home goes into `JAVA_HOME` and the PATH of preparers, whose lookups don't take it.
fn real_path(path: PathBuf) -> PathBuf {
    let real = fs::canonicalize(&path).unwrap_or(path);
    if cfg!(windows) {
        without_verbatim(real)
    } else {
        real
    }
}

fn without_verbatim(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// Resolve compiler symlinks before picking its sibling runtime. The first `java` on the
/// PATH may be an older, runtime-only install; it must not be paired with a newer `javac`.
fn path_homes(path: &OsStr, tool: &str) -> Vec<PathBuf> {
    std::env::split_paths(path)
        .map(|dir| executable(&dir, tool))
        .filter(|javac| javac.is_file())
        .map(real_path)
        .filter_map(|javac| {
            let bin = javac.parent()?;
            // macOS's system tools are dispatchers, not a JDK home: JAVA_HOME=/usr
            // makes them call themselves. /usr/libexec/java_home finds the actual JDK.
            if bin.file_name()? != "bin"
                || (cfg!(target_os = "macos") && bin == Path::new("/usr/bin"))
            {
                return None;
            }
            Some(bin.parent()?.to_path_buf())
        })
        .collect()
}

/// The major version `javac -version` or `java -version` reports, including Java 8's `1.8`.
fn tool_major(program: &Path, name: &str) -> Result<u32, String> {
    tool_major_command(command(program), program, name)
}

fn tool_major_command(mut command: Command, program: &Path, name: &str) -> Result<u32, String> {
    let output = command
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    tool_major_output(output, program, name)
}

fn tool_major_output(output: Output, program: &Path, name: &str) -> Result<u32, String> {
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    // macOS ships /usr/bin/java and /usr/bin/javac as placeholders.
    if text.contains("Unable to locate a Java Runtime") {
        return Err(format!(
            "{} is macOS's placeholder (no Java installed)",
            program.display()
        ));
    }
    if !output.status.success() {
        return Err(format!(
            "{} -version failed ({}): {}",
            program.display(),
            output.status,
            text.trim()
        ));
    }
    let marker = if name == "javac" { "javac" } else { "version" };
    let version = text
        .split_whitespace()
        .skip_while(|w| *w != marker)
        .nth(1)
        .ok_or_else(|| {
            format!(
                "{} -version printed no version: {}",
                program.display(),
                text.trim()
            )
        })?;
    let mut parts = version.trim_matches('"').split(['.', '-', '+', '_']);
    let first: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Ok(if first == 1 {
        parts.next().and_then(|p| p.parse().ok()).unwrap_or(0)
    } else {
        first
    })
}

/// The folders JDK installers and tools put JDKs in, each JDK one folder below (#666: a
/// player installed Java 25 but JAVA_HOME and the PATH still named an older one).
fn jdk_parents() -> Vec<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let mut parents = Vec::new();
    if cfg!(windows) {
        let vendors = [
            "Eclipse Adoptium",
            "Java",
            "Microsoft",
            "Zulu",
            "BellSoft",
            "Amazon Corretto",
            "Semeru",
            "OpenJDK",
        ];
        for base in ["ProgramFiles", "ProgramW6432"].into_iter().filter_map(var) {
            parents.extend(vendors.iter().map(|v| base.join(v)));
        }
    } else if cfg!(target_os = "macos") {
        parents.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
        parents.extend(
            home.iter()
                .map(|h| h.join("Library/Java/JavaVirtualMachines")),
        );
    } else {
        parents.extend(["/usr/lib/jvm", "/usr/java", "/usr/local/lib/jvm"].map(PathBuf::from));
    }
    parents.extend(
        home.iter()
            .flat_map(|h| [h.join(".jdks"), h.join(".sdkman/candidates/java")]),
    );
    parents
}

/// The JDKs (folders with `bin/javac`) one level below `parents`; a macOS bundle's home is
/// its `Contents/Home`. Those named for `major` come first, then the others newest name first.
fn installed_jdks(parents: &[PathBuf], major: i64, tool: &str) -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = parents
        .iter()
        .filter_map(|parent| fs::read_dir(parent).ok())
        .flatten()
        .flatten()
        .map(|entry| {
            let bundle = entry.path().join("Contents/Home");
            if bundle.is_dir() {
                bundle
            } else {
                entry.path()
            }
        })
        .filter(|home| executable(&home.join("bin"), tool).is_file())
        .collect();
    let named = |home: &Path| {
        home.iter().any(|part| {
            part.to_string_lossy()
                .split(|c: char| !c.is_ascii_digit())
                .any(|n| n == major.to_string())
        })
    };
    homes.sort_by(|a, b| named(b).cmp(&named(a)).then_with(|| b.cmp(a)));
    homes.dedup();
    homes
}

/// The Java runtimes the official launcher downloaded into `runtime` (a game directory's
/// `runtime` folder: `<component>/<platform>/<component>/`, a macOS one in `jre.bundle`).
pub fn minecraft_runtimes(runtime: &Path) -> Vec<PathBuf> {
    let children = |dir: &Path| -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        paths.sort();
        paths
    };
    let mut homes = Vec::new();
    for component in children(runtime) {
        for platform in children(&component) {
            homes.extend(runtime_home(
                &platform.join(component.file_name().unwrap_or_default()),
            ));
        }
    }
    homes
}

/// The Java home of one runtime the official launcher laid out at `dir`
/// (`<component>/<platform>/<component>/`): a macOS one keeps it in `jre.bundle/Contents/Home`.
/// None when neither has `bin/java`.
pub fn runtime_home(dir: &Path) -> Option<PathBuf> {
    [dir.join("jre.bundle/Contents/Home"), dir.to_path_buf()]
        .into_iter()
        .find(|home| executable(&home.join("bin"), "java").is_file())
}

/// Finds a JDK whose compiler and runtime are both at least `major`, the version
/// research-lock.json pins: `JAVA_HOME`, else JDKs on the PATH, else, on macOS, the JDK
/// `/usr/libexec/java_home -v <major>` reports, else the homes in `more` (the launcher's pick,
/// Minecraft's own runtimes), else the folders installers use (`jdk_parents`).
pub fn find(major: i64, more: &[PathBuf]) -> Result<Jdk, String> {
    find_tools(major, more, true, None)
}

/// Finds a compatible runtime; precompiled exporters do not need javac.
pub fn find_runtime(major: i64, more: &[PathBuf]) -> Result<Jdk, String> {
    find_tools(major, more, false, None)
}

pub(crate) fn find_tools(
    major: i64,
    more: &[PathBuf],
    compiler: bool,
    token: Option<&CancellationToken>,
) -> Result<Jdk, String> {
    cancellation::check(token)?;
    let tool = if compiler { "javac" } else { "java" };
    let need = format!(
        "Java {major} is needed ({tool}, e.g. Eclipse Temurin {major}). \
         Install it, or set JAVA_HOME to it, and try again."
    );
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("JAVA_HOME").filter(|h| !h.is_empty()) {
        let bin = Path::new(&home).join("bin");
        candidates.push((
            executable(&bin, "javac"),
            executable(&bin, "java"),
            "JAVA_HOME",
        ));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for home in path_homes(&path, tool) {
            let bin = home.join("bin");
            candidates.push((executable(&bin, "javac"), executable(&bin, "java"), "PATH"));
        }
    }
    if cfg!(target_os = "macos") {
        let mut command = command("/usr/libexec/java_home");
        command.args(["-v", &major.to_string()]);
        let output = if token.is_some() {
            embedded_probe_output(command, EMBEDDED_PROBE, token)
        } else {
            command
                .stderr(Stdio::null())
                .output()
                .map_err(|e| e.to_string())
        };
        cancellation::check(token)?;
        if let Ok(out) = output {
            let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if out.status.success() && !home.is_empty() {
                let bin = Path::new(&home).join("bin");
                candidates.push((
                    executable(&bin, "javac"),
                    executable(&bin, "java"),
                    "/usr/libexec/java_home",
                ));
            }
        }
    }
    for home in more {
        let bin = home.join("bin");
        candidates.push((
            executable(&bin, "javac"),
            executable(&bin, "java"),
            "Minecraft's Java",
        ));
    }
    for home in installed_jdks(&jdk_parents(), major, tool) {
        let bin = home.join("bin");
        candidates.push((
            executable(&bin, "javac"),
            executable(&bin, "java"),
            "an installed JDK",
        ));
    }
    let mut problems = Vec::new();
    for (javac, java, from) in candidates {
        cancellation::check(token)?;
        if (compiler && !javac.is_file()) || !java.is_file() {
            problems.push(format!(
                "{from} ({}) has no compatible Java tools",
                javac.parent().unwrap().display()
            ));
            continue;
        }
        let checked = [(&javac, "javac"), (&java, "java")]
            .into_iter()
            .filter(|(_, name)| compiler || *name == "java")
            .try_for_each(|(program, name)| {
                let found = if token.is_some() {
                    let mut command = command(program);
                    command.arg("-version");
                    tool_major_output(
                        embedded_probe_output(command, EMBEDDED_PROBE, token)?,
                        program,
                        name,
                    )?
                } else {
                    tool_major(program, name)?
                };
                if i64::from(found) >= major {
                    Ok(())
                } else {
                    Err(format!("{name} {found} ({})", program.display()))
                }
            });
        cancellation::check(token)?;
        match checked {
            // Absolute: the exporters run in another working directory, where a relative
            // `JAVA_HOME`, `--java-home` or `PATH` entry would name nothing.
            Ok(()) => {
                let mut jdk = Jdk::from_tools(
                    std::path::absolute(&javac).unwrap_or(javac),
                    std::path::absolute(&java).unwrap_or(java),
                );
                jdk.cancellation = token.cloned();
                return Ok(jdk);
            }
            Err(e) => problems.push(format!("{from}: {e}")),
        }
    }
    if problems.is_empty() {
        Err(format!("{need} No {tool} was found."))
    } else {
        Err(format!("{need} Found: {}.", problems.join("; ")))
    }
}

/// Add a repair hint only for a failure the exporter actually reported.
pub(crate) fn export_failure(error: String, java: &Path, log: &Path) -> String {
    // An incomplete JDK can still pass `java -version`. Diagnose its actual failure,
    // rather than requiring one vendor's runtime layout from every Java installation.
    let mut bytes = Vec::new();
    let read = fs::File::open(log).and_then(|file| file.take(64 * 1024).read_to_end(&mut bytes));
    if read.is_ok()
        && String::from_utf8_lossy(&bytes).lines().any(|line| {
            let missing = [
                "java.io.FileNotFoundException: ",
                "java.nio.file.NoSuchFileException: ",
            ]
            .into_iter()
            .find_map(|exception| line.split_once(exception).map(|(_, path)| path));
            missing.is_some_and(|path| {
                ["/lib/tzdb.dat", r"\lib\tzdb.dat"]
                    .into_iter()
                    .filter_map(|name| path.split_once(name).map(|(_, rest)| rest))
                    .any(|rest| rest.is_empty() || rest.starts_with(" ("))
            })
        })
    {
        return format!(
            "{error}\nJava at {} cannot load its timezone data (lib/tzdb.dat). \
             Repair that Java installation or select another compatible Java runtime.",
            java.display()
        );
    }
    error
}

/// A classpath with the platform's separator.
pub fn classpath<'a>(paths: impl IntoIterator<Item = &'a Path>) -> String {
    let separator = if cfg!(windows) { ";" } else { ":" };
    paths
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(separator)
}

impl Jdk {
    /// The same ordinary tools selected by desktop discovery, without an
    /// embedded-runtime override or changes to the parent environment.
    pub fn from_tools(javac: impl Into<PathBuf>, java: impl Into<PathBuf>) -> Self {
        Self {
            javac: javac.into(),
            java: java.into(),
            embedded: None,
            cancellation: None,
        }
    }

    /// Probe the explicitly installed runtime with its own child-only context;
    /// never search JAVA_HOME/PATH or fall back to a compiler on this route.
    pub fn from_embedded(runtime: &EmbeddedRuntime, major: i64) -> Result<Self, String> {
        Self::embedded(runtime, major, None)
    }

    /// The same explicit runtime with one preparation's cancellation request,
    /// including its readiness probe and process-wide JVM lease wait.
    pub fn from_embedded_with_cancellation(
        runtime: &EmbeddedRuntime,
        major: i64,
        token: CancellationToken,
    ) -> Result<Self, String> {
        Self::embedded(runtime, major, Some(token))
    }

    fn embedded(
        runtime: &EmbeddedRuntime,
        major: i64,
        token: Option<CancellationToken>,
    ) -> Result<Self, String> {
        cancellation::check(token.as_ref())?;
        validate_installed_code(&runtime.executable, &runtime.native_library_dir)?;
        let jdk = Self {
            javac: runtime.home.join("bin/javac"),
            java: runtime.executable.clone(),
            embedded: Some(runtime.clone()),
            cancellation: token,
        };
        let found = jdk.major()?;
        if i64::from(found) < major {
            return Err(format!(
                "Embedded Java {found} is older than required Java {major}"
            ));
        }
        Ok(jdk)
    }

    /// Bind subsequent child execution to this operation without changing the
    /// environment or cancellation state of any other JDK/preparation.
    pub fn with_cancellation(mut self, token: CancellationToken) -> Self {
        self.cancellation = Some(token);
        self
    }

    pub(crate) fn check_cancelled(&self) -> Result<(), String> {
        cancellation::check(self.cancellation.as_ref())
    }

    pub(crate) fn cancellation(&self) -> Option<&CancellationToken> {
        self.cancellation.as_ref()
    }

    pub(crate) fn retain_workers(&self) -> bool {
        self.execution().retain_workers() && self.cancellation.is_none()
    }

    pub(crate) fn requires_precompiled(&self) -> bool {
        self.embedded.is_some()
    }

    pub(crate) fn execution(&self) -> crate::execution::Policy {
        if self.embedded.is_some() {
            crate::execution::Policy::Embedded
        } else {
            crate::execution::Policy::Desktop
        }
    }

    fn major(&self) -> Result<u32, String> {
        self.check_cancelled()?;
        if self.requires_precompiled() {
            return self.embedded_major(EMBEDDED_PROBE);
        }
        if self.cancellation.is_some() {
            let mut command = self.command();
            command.arg("-version");
            return tool_major_output(
                embedded_probe_output(command, EMBEDDED_PROBE, self.cancellation.as_ref())?,
                &self.java,
                "java",
            );
        }
        tool_major_command(self.command(), &self.java, "java")
    }

    fn embedded_major(&self, limits: ProbeLimits) -> Result<u32, String> {
        let runtime = self
            .embedded
            .as_ref()
            .ok_or("No embedded Java runtime was selected")?;
        let policy = self.execution();
        let _lease = policy.lease(self.cancellation.as_ref())?;
        let mut command = self.command();
        command
            .args(BATCH_OPTIONS)
            .arg(policy.heap(crate::execution::Heap::Gib1).argument())
            .arg("-version")
            .current_dir(&runtime.home);
        tool_major_output(
            embedded_probe_output(command, limits, self.cancellation.as_ref())?,
            &runtime.executable,
            "java",
        )
    }

    pub(crate) fn command(&self) -> Command {
        if let Some(runtime) = &self.embedded {
            // Use the private immutable descriptor, even if a caller changes a
            // legacy public tool-path field after construction.
            let mut command = command(&runtime.executable);
            runtime.configure(&mut command);
            command
        } else {
            command(&self.java)
        }
    }

    /// The JDK's home, the folder above `bin` (what `JAVA_HOME` names).
    pub fn home(&self) -> PathBuf {
        if let Some(runtime) = &self.embedded {
            return runtime.home.clone();
        }
        self.java
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// `javac --release <major> -proc:none` with Python's `subprocess.run(..., check=True,
    /// stdout=log, stderr=STDOUT, timeout=3600)`.
    pub fn javac(&self, major: i64, args: &[String], log: &fs::File) -> Result<(), String> {
        self.check_cancelled()?;
        if self.requires_precompiled() {
            return Err("Embedded Java requires a verified precompiled exporter bundle".into());
        }
        let mut command = command(&self.javac);
        command
            .args(BATCH_OPTIONS.map(|option| format!("-J{option}")))
            .args(["--release", &major.to_string(), "-proc:none"])
            .args(args);
        run_cancellable(command, log, self.cancellation.as_ref())
    }

    pub fn java(&self, args: &[String], cwd: Option<&Path>, log: &fs::File) -> Result<(), String> {
        self.check_cancelled()?;
        if self.requires_precompiled() {
            return Err("Embedded Java requires a structured exporter invocation".into());
        }
        let mut command = self.command();
        command.args(BATCH_OPTIONS).args(args);
        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        run_cancellable(command, log, self.cancellation.as_ref())
    }

    pub(crate) fn invoke(
        &self,
        invocation: crate::execution::Invocation<'_>,
        cwd: &Path,
        log: &fs::File,
    ) -> Result<(), String> {
        let policy = self.execution();
        let _lease = policy.lease(self.cancellation.as_ref())?;
        let mut command = self.command();
        command.args(BATCH_OPTIONS);
        let heap = match policy {
            crate::execution::Policy::Desktop => invocation.heap,
            crate::execution::Policy::Embedded => {
                Some(invocation.heap.unwrap_or(crate::execution::Heap::Gib1))
            }
        };
        if let Some(heap) = heap {
            command.arg(policy.heap(heap).argument());
        }
        invocation.target.append(&mut command)?;
        // Class/JAR arguments are appended after the entry point unchanged.
        command.args(invocation.arguments).current_dir(cwd);
        run_cancellable(command, log, self.cancellation.as_ref())
    }
}

fn run_cancellable(
    mut command: Command,
    log: &fs::File,
    token: Option<&CancellationToken>,
) -> Result<(), String> {
    cancellation::check(token)?;
    let out = log.try_clone().map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let program = Path::new(command.get_program())
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut child = OwnedChild(
        command
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(|e| format!("Cannot start {program}: {e}"))?,
    );
    let start = Instant::now();
    loop {
        cancellation::check(token)?;
        match child.0.try_wait() {
            Ok(Some(status)) => {
                break if status.success() {
                    Ok(())
                } else {
                    Err(format!("{program} failed ({status})"))
                }
            }
            Ok(None) => {}
            Err(error) => break Err(error.to_string()),
        }
        if start.elapsed() > TIMEOUT {
            break Err(format!("{program} took over an hour and was stopped"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("../tests/support/embedded_context.rs");
    include!("../tests/support/embedded_execution.rs");
    #[cfg(any(
        windows,
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))]
    include!("../tests/support/embedded_probe.rs");
    #[cfg(any(
        windows,
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))]
    include!("../tests/support/embedded_cancellation.rs");

    #[test]
    fn missing_timezone_data_explains_which_java_to_repair() {
        let dir = std::env::temp_dir().join(format!("horizon-java-tzdb-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("export.log");
        let java = Path::new("selected-runtime/bin/java");
        for failure in [
            r"Caused by: java.io.FileNotFoundException: C:\Java\jdk-25\lib\tzdb.dat (missing)",
            "Caused by: java.nio.file.NoSuchFileException: /opt/java/lib/tzdb.dat",
            "Caused by: java.nio.file.NoSuchFileException: /opt/java (25)/lib/tzdb.dat",
        ] {
            fs::write(&log, failure).unwrap();
            let error = export_failure("java failed (-1)".into(), java, &log);
            assert!(error.contains("java failed (-1)"), "{error}");
            assert!(error.contains("selected-runtime"), "{error}");
            assert!(error.contains("timezone data"), "{error}");
            assert!(error.contains("Repair"), "{error}");
        }
        fs::remove_file(log).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn unrelated_export_failures_keep_their_original_diagnostic() {
        let dir = std::env::temp_dir().join(format!("horizon-java-other-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("export.log");
        for text in [
            "Using tzdb.dat\njava.io.FileNotFoundException: missing-pack.json",
            "java.lang.IllegalStateException: tzdb.dat was mentioned",
            "java.io.FileNotFoundException: /opt/java/lib/not-tzdb.dat.backup",
            "java.io.FileNotFoundException: /pack/tzdb.dat (missing)",
        ] {
            fs::write(&log, text).unwrap();
            assert_eq!(
                export_failure("java failed (-1)".into(), Path::new("java"), &log),
                "java failed (-1)"
            );
        }
        fs::remove_file(&log).unwrap();
        assert_eq!(
            export_failure("java failed (-1)".into(), Path::new("java"), &log),
            "java failed (-1)"
        );
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn jvms_ignore_the_players_global_options() {
        let command = command("java");
        for var in JVM_OPTION_VARS {
            assert!(
                command
                    .get_envs()
                    .any(|(name, value)| name == var && value.is_none()),
                "{var} reaches the JVM"
            );
        }
    }

    #[test]
    fn verbatim_drive_paths_lose_their_prefix() {
        let jdk = r"C:\Program Files\Eclipse Adoptium\jdk-25\bin\javac.exe";
        assert_eq!(
            without_verbatim(PathBuf::from(format!(r"\\?\{jdk}"))),
            PathBuf::from(jdk)
        );
        // A UNC share keeps its verbatim form: stripping it would leave no valid path.
        let unc = r"\\?\UNC\server\jdk\bin\javac.exe";
        assert_eq!(without_verbatim(PathBuf::from(unc)), PathBuf::from(unc));
        assert_eq!(
            without_verbatim(PathBuf::from("/usr/lib/jvm/bin/javac")),
            PathBuf::from("/usr/lib/jvm/bin/javac")
        );
    }

    #[test]
    fn installed_jdks_prefer_the_pinned_major() {
        let dir = std::env::temp_dir().join(format!("horizon-prepare-jdks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let parent = dir.join("Eclipse Adoptium");
        for jdk in [
            "jdk-21.0.5.11-hotspot",
            "jdk-25.0.1.8-hotspot",
            "jdk-26.0.0-hotspot",
            "jre-25.0.1",
        ] {
            let bin = parent.join(jdk).join("bin");
            fs::create_dir_all(&bin).unwrap();
            if jdk.starts_with("jdk") {
                fs::write(executable(&bin, "javac"), b"").unwrap();
            }
        }
        // A macOS bundle keeps its home in Contents/Home.
        let bundle = dir.join("JavaVirtualMachines/temurin-25.jdk/Contents/Home");
        fs::create_dir_all(bundle.join("bin")).unwrap();
        fs::write(executable(&bundle.join("bin"), "javac"), b"").unwrap();
        let found = installed_jdks(
            &[
                parent.clone(),
                dir.join("JavaVirtualMachines"),
                dir.join("missing"),
            ],
            25,
            "javac",
        );
        assert_eq!(
            found,
            [
                bundle,
                parent.join("jdk-25.0.1.8-hotspot"),
                parent.join("jdk-26.0.0-hotspot"),
                parent.join("jdk-21.0.5.11-hotspot"),
            ]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn minecraft_runtimes_are_found_in_the_launchers_layout() {
        let dir =
            std::env::temp_dir().join(format!("horizon-prepare-runtimes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let make = |home: PathBuf, javac: bool| {
            fs::create_dir_all(home.join("bin")).unwrap();
            if javac {
                fs::write(executable(&home.join("bin"), "java"), b"").unwrap();
            }
            home
        };
        let gamma = make(
            dir.join("java-runtime-gamma/linux/java-runtime-gamma"),
            true,
        );
        let epsilon = make(
            dir.join(
                "java-runtime-epsilon/mac-os-arm64/java-runtime-epsilon/jre.bundle/Contents/Home",
            ),
            true,
        );
        make(dir.join("jre-legacy/linux/jre-legacy"), false);
        assert_eq!(minecraft_runtimes(&dir), [epsilon, gamma]);
        assert!(minecraft_runtimes(&dir.join("missing")).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_downloaded_runtime_names_its_java_home() {
        let dir = std::env::temp_dir().join(format!(
            "horizon-prepare-runtime-home-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let put_java = |home: &Path| {
            fs::create_dir_all(home.join("bin")).unwrap();
            fs::write(executable(&home.join("bin"), "java"), b"").unwrap();
        };
        // The folder Mojang's download is put in, as the launcher gets it back (#17894).
        let mac = dir.join("java-runtime-epsilon/mac-os-arm64/java-runtime-epsilon");
        put_java(&mac.join("jre.bundle/Contents/Home"));
        assert_eq!(
            runtime_home(&mac),
            Some(mac.join("jre.bundle/Contents/Home"))
        );
        let linux = dir.join("java-runtime-epsilon/linux/java-runtime-epsilon");
        put_java(&linux);
        assert_eq!(runtime_home(&linux), Some(linux.clone()));
        assert_eq!(runtime_home(&dir.join("missing")), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
