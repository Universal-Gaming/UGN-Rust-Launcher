//! Original subprocess fixture, not a JVM or game. Compiled only by unit tests.
use std::io::{self, BufRead, Write};
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

fn counter(root: &Path, change: i32) -> [u32; 3] {
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("subprocess-counter.lock"))
        .unwrap();
    lock.lock().unwrap();
    let path = root.join("subprocess-counter.txt");
    let mut state = match fs::read_to_string(&path) {
        Ok(text) => {
            let values: Vec<u32> = text
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            assert_eq!(values.len(), 3);
            [values[0], values[1], values[2]]
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => [0, 0, 0],
        Err(error) => panic!("Counter read failed: {error}"),
    };
    if change > 0 {
        state[0] += 1;
        state[1] = state[1].max(state[0]);
        state[2] += 1;
    } else if change < 0 {
        state[0] = state[0].checked_sub(1).unwrap();
    }
    fs::write(path, format!("{} {} {}\n", state[0], state[1], state[2])).unwrap();
    state
}

struct ActiveSubprocess(PathBuf);
impl Drop for ActiveSubprocess {
    fn drop(&mut self) {
        counter(&self.0, -1);
    }
}

fn execution_fixture(args: &[String], position: usize) {
    let root = PathBuf::from(&args[position + 1]);
    assert_eq!(
        fs::read(root.join("owned-execution-marker")).unwrap(),
        b"original exporter concurrency fixture"
    );
    let id = &args[position + 2];
    assert!(id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    let overlap: u32 = args[position + 3].parse().unwrap();
    counter(&root, 1);
    let _active = ActiveSubprocess(root.clone());
    let deadline = Instant::now() + Duration::from_secs(5);
    while counter(&root, 0)[1] < overlap {
        assert!(
            Instant::now() < deadline,
            "Expected subprocess overlap was not reached"
        );
        thread::sleep(Duration::from_millis(10));
    }
    thread::sleep(Duration::from_millis(200));
    let report = root.join(format!("{id}.txt"));
    context(&report);
    let mut text = fs::read_to_string(&report).unwrap();
    let class_option = args[position + 4..]
        .iter()
        .find(|arg| arg.starts_with("-Xmx"))
        .unwrap();
    text.push_str(&format!("post_main_heap_argument={class_option}\n"));
    let reports = args[position + 4..]
        .windows(3)
        .any(|parts| parts == ["--reports", "--output", "out"]);
    text.push_str(&format!("report_arguments_preserved={reports}\n"));
    fs::write(report, text).unwrap();
}

fn heap_argument() -> String {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut i = 0;
    let mut heap = "<unset>".to_string();
    while i < args.len() {
        match args[i].as_str() {
            "-cp" => {
                i += 2;
                continue;
            }
            "-jar" => break,
            value if !value.starts_with('-') => break,
            value if value.starts_with("-Xmx") => heap = value.into(),
            _ => {}
        }
        i += 1;
    }
    heap
}

fn context(path: &Path) {
    let mut text = String::new();
    for name in [
        "JAVA_HOME",
        "LD_LIBRARY_PATH",
        "LD_PRELOAD",
        "JAVA_TOOL_OPTIONS",
        "_JAVA_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "HOME",
        "TMPDIR",
    ] {
        text.push_str(&format!(
            "{name}={}\n",
            env::var(name).unwrap_or_else(|_| "<unset>".into())
        ));
    }
    text.push_str(&format!("cwd={}\n", env::current_dir().unwrap().display()));
    text.push_str(&format!(
        "pid={}\nheap_argument={}\n",
        std::process::id(),
        heap_argument()
    ));
    for (key, prefix) in [
        ("user_home_argument", "-Duser.home="),
        ("temp_argument", "-Djava.io.tmpdir="),
        ("bundler_main_argument", "-DbundlerMainClass="),
    ] {
        let value = env::args().find_map(|arg| arg.strip_prefix(prefix).map(str::to_owned));
        text.push_str(&format!(
            "{key}={}\n",
            value.unwrap_or_else(|| "<unset>".into())
        ));
    }
    fs::write(path, text).unwrap();
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--owned-child-block") {
        blocked_probe("block");
    }
    if args.iter().any(|arg| arg == "-version") {
        let mode = match fs::read_to_string("probe-fixture-mode.txt") {
            Ok(mode) => mode,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => panic!("Cannot read own probe fixture mode: {error}"),
        };
        if !mode.is_empty() {
            blocked_probe(mode.trim());
        }
        context(Path::new("probe-context.txt"));
        eprintln!("openjdk version \"25.0.5.1\"");
    } else if let Some(position) = args.iter().position(|arg| arg == "execution-fixture") {
        execution_fixture(&args, position);
    } else if args
        .iter()
        .any(|arg| arg == "dev.horizonlab.parity.PrepareWorker")
    {
        for line in io::stdin().lock().lines() {
            if line.is_err() {
                break;
            }
            context(Path::new("worker-context.txt"));
            println!("\"\"");
            io::stdout().flush().unwrap();
        }
    } else {
        let position = args.iter().position(|arg| arg == "record").unwrap();
        context(Path::new(&args[position + 1]));
        println!("subprocess-fixture-completed");
    }
}

fn blocked_probe(mode: &str) -> ! {
    assert!(mode == "block" || mode == "flood");
    fs::write("probe-child-started.txt", std::process::id().to_string()).unwrap();
    println!("original-probe-fixture-ready");
    io::stdout().flush().unwrap();
    if mode == "flood" {
        while !Path::new("probe-fixture-release").is_file() {
            thread::park_timeout(Duration::from_millis(5));
        }
        let _ = io::stdout().write_all(&vec![b'x'; 128 * 1024]);
    }
    loop {
        thread::park();
    }
}
