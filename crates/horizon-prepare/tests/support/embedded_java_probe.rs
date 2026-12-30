//! Original subprocess fixture, not a JVM or game. Compiled only by unit tests.
use std::io::{self, BufRead, Write};
use std::{env, fs, path::Path};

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
    for (key, prefix) in [
        ("user_home_argument", "-Duser.home="),
        ("temp_argument", "-Djava.io.tmpdir="),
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
    if args.iter().any(|arg| arg == "-version") {
        context(Path::new("probe-context.txt"));
        eprintln!("openjdk version \"25.0.5.1\"");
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
