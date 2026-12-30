//! Preparation resource limits, separate from account/download authorization.
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use crate::cancellation::{self, CancellationToken};

pub(crate) enum Target<'a> {
    Class {
        classpath: &'a str,
        main: &'a str,
    },
    Jar {
        path: &'a Path,
        bundler_main: Option<&'a str>,
    },
}

pub(crate) struct Invocation<'a> {
    pub heap: Option<Heap>,
    pub target: Target<'a>,
    pub arguments: &'a [String],
}

fn class_name(value: &str) -> bool {
    value.split('.').all(|part| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    })
}

impl Target<'_> {
    pub(crate) fn append(self, command: &mut Command) -> Result<(), String> {
        match self {
            Self::Class { classpath, main } => {
                if !class_name(main) {
                    return Err("Invalid exporter main class".into());
                }
                command.args(["-cp", classpath, main]);
            }
            Self::Jar { path, bundler_main } => {
                if let Some(main) = bundler_main {
                    if !class_name(main) {
                        return Err("Invalid bundled data-generator main class".into());
                    }
                    command.arg(format!("-DbundlerMainClass={main}"));
                }
                command.arg("-jar").arg(path);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Heap {
    Mib512,
    Mib768,
    Gib1,
    Gib2,
}

impl Heap {
    pub(crate) fn argument(self) -> &'static str {
        match self {
            Self::Mib512 => "-Xmx512M",
            Self::Mib768 => "-Xmx768M",
            Self::Gib1 => "-Xmx1G",
            Self::Gib2 => "-Xmx2G",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Policy {
    Desktop,
    /// One child and at most 1 GiB Java heap; native/JIT memory is additional.
    Embedded,
}

// A second embedded descriptor cannot start another JVM while a preparation or
// its readiness probe still owns one. No parent environment setting is needed.
static EMBEDDED_JVM: Mutex<()> = Mutex::new(());

impl Policy {
    pub(crate) fn jobs(self) -> usize {
        match self {
            Self::Desktop => crate::pool::jobs(),
            Self::Embedded => 1,
        }
    }

    pub(crate) fn retain_workers(self) -> bool {
        matches!(self, Self::Desktop)
    }

    pub(crate) fn heap(self, requested: Heap) -> Heap {
        match self {
            Self::Desktop => requested,
            Self::Embedded => match requested {
                Heap::Mib512 => Heap::Mib512,
                Heap::Mib768 => Heap::Mib768,
                Heap::Gib1 | Heap::Gib2 => Heap::Gib1,
            },
        }
    }

    pub(crate) fn lease(
        self,
        token: Option<&CancellationToken>,
    ) -> Result<Option<MutexGuard<'static, ()>>, String> {
        cancellation::check(token)?;
        match self {
            Self::Desktop => Ok(None),
            Self::Embedded => loop {
                cancellation::check(token)?;
                match EMBEDDED_JVM.try_lock() {
                    Ok(lease) => {
                        cancellation::check(token)?;
                        break Ok(Some(lease));
                    }
                    Err(TryLockError::WouldBlock) => {
                        #[cfg(test)]
                        if let Some(token) = token {
                            token.observed_contention();
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(TryLockError::Poisoned(_)) => {
                        break Err("The embedded exporter process lease is unavailable".into());
                    }
                }
            },
        }
    }
}
