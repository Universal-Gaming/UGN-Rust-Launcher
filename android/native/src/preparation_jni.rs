//! Synchronous worker-thread JNI dispatch with an owned cancellation watcher.
use crate::preparation_assets::{self as assets, Assets};
use crate::preparation_jobs::JNI_JOBS;
use crate::preparation_run as run;
use horizon_prepare::CancellationToken;
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use zeroize::Zeroize;

fn current(env: &mut JNIEnv<'_>, value: &JObject<'_>) -> bool {
    let result = env
        .call_method(value, "getAsBoolean", "()Z", &[])
        .and_then(|value| value.z())
        .unwrap_or(false);
    if env.exception_check().unwrap_or(true) {
        let _ = env.exception_clear();
        return false;
    }
    result
}

fn wipe(env: &mut JNIEnv<'_>, payload: &JByteArray<'_>, size: i32) {
    let zeros = [0i8; 1024];
    for start in (0..size).step_by(zeros.len()) {
        let count = ((size - start) as usize).min(zeros.len());
        let _ = env.set_byte_array_region(payload, start, &zeros[..count]);
    }
}

struct StopWatcher(Arc<AtomicBool>);
impl Drop for StopWatcher {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

struct Dispatch<'call, 'local> {
    payload: &'call JByteArray<'local>,
    size: i32,
    context: &'call JObject<'local>,
    stage: &'call JString<'local>,
    active: &'call JObject<'local>,
    progress: &'call JObject<'local>,
}

fn dispatch(env: &mut JNIEnv<'_>, call: Dispatch<'_, '_>, token: &CancellationToken) -> i32 {
    let Dispatch {
        payload,
        size,
        context,
        stage,
        active,
        progress,
    } = call;
    let abi = match std::env::consts::ARCH {
        "aarch64" => "arm64-v8a",
        "x86_64" => "x86_64",
        _ => return run::RUNTIME_UNAVAILABLE,
    };
    let stage = match env
        .get_string(stage)
        .ok()
        .and_then(|value| value.to_str().ok().map(str::to_owned))
    {
        Some(stage) => stage,
        None => return run::FAILED,
    };
    let paths = match assets::context_paths(env, context, &stage) {
        Ok(paths) => paths,
        Err(_) => return run::RUNTIME_UNAVAILABLE,
    };
    let apk = match Assets::new(env, context) {
        Ok(apk) => apk,
        Err(_) => return run::RUNTIME_UNAVAILABLE,
    };
    // Missing/incomplete/mismatched runtime proof fails before even owner HTTP,
    // and before creating a runtime home or requesting version/CDN metadata.
    let (manifest, key) = match assets::runtime_manifest(&apk, abi) {
        Ok(value) => value,
        Err(_) => return run::RUNTIME_UNAVAILABLE,
    };
    if paths.available < 6 * 1024 * 1024 * 1024 {
        return run::NO_SPACE;
    }
    let runtime = match assets::install_runtime(
        &apk,
        &paths.no_backup,
        &paths.native,
        &manifest,
        &key,
        token,
    ) {
        Ok(runtime) => runtime,
        Err(_) => {
            return if token.is_cancelled() {
                run::CANCELED
            } else {
                run::RUNTIME_UNAVAILABLE
            };
        }
    };
    let mut session = match env.convert_byte_array(payload) {
        Ok(bytes) => zeroize::Zeroizing::new(bytes),
        Err(_) => return run::OWNER_REQUIRED,
    };
    wipe(env, payload, size);
    let cell = RefCell::new(env);
    let selected = || {
        let Ok(mut env) = cell.try_borrow_mut() else {
            token.cancel();
            return false;
        };
        let live = current(&mut env, active);
        if !live {
            token.cancel();
        }
        live
    };
    let progress = |phase, done, total| {
        if !selected() {
            return;
        }
        if let Ok(mut env) = cell.try_borrow_mut() {
            let result = env.call_method(
                progress,
                "update",
                "(IJJ)V",
                &[JValue::Int(phase), JValue::Long(done), JValue::Long(total)],
            );
            if result.is_err() || env.exception_check().unwrap_or(true) {
                let _ = env.exception_clear();
                token.cancel();
            }
        } else {
            token.cancel();
        }
    };
    progress(0, 0, 1);
    let authorized = run::authorize(&session, token);
    session.zeroize();
    drop(session);
    if let Err(status) = authorized {
        return status;
    }
    progress(0, 1, 1);
    match run::prepare(&runtime, &paths.stage, token, &selected, &progress) {
        Ok(()) => run::READY,
        Err(_) if token.is_cancelled() => run::CANCELED,
        Err(_) => run::FAILED,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ugnstudios_worlds_NativePreparation_nativePrepare(
    mut env: JNIEnv<'_>,
    _: JClass<'_>,
    handle: jni::sys::jlong,
    payload: JByteArray<'_>,
    context: JObject<'_>,
    stage: JString<'_>,
    active: JObject<'_>,
    progress: JObject<'_>,
) -> jni::sys::jint {
    let size = env.get_array_length(&payload).unwrap_or(0);
    if !(1..=24 * 1024).contains(&size) {
        return run::OWNER_REQUIRED;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle <= 0 || !current(&mut env, &active) {
            return run::CANCELED;
        }
        let job = match JNI_JOBS.get(handle as u64) {
            Ok(job) => job,
            Err(_) => return run::CANCELED,
        };
        let running = match job.begin() {
            Ok(running) => running,
            Err(_) => return run::CANCELED,
        };
        let token = running.token();
        let vm = match env.get_java_vm() {
            Ok(vm) => vm,
            Err(_) => return run::FAILED,
        };
        let owner = match env.new_global_ref(&active) {
            Ok(owner) => owner,
            Err(_) => return run::FAILED,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let watch_stop = stop.clone();
        let watch_token = token.clone();
        std::thread::scope(|scope| {
            let _stop = StopWatcher(stop);
            scope.spawn(move || {
                let Ok(mut watcher) = vm.attach_current_thread() else {
                    watch_token.cancel();
                    return;
                };
                while !watch_stop.load(Ordering::Acquire) && !watch_token.is_cancelled() {
                    if !current(&mut watcher, owner.as_obj()) {
                        watch_token.cancel();
                        return;
                    }
                    std::thread::park_timeout(Duration::from_millis(100));
                }
            });
            dispatch(
                &mut env,
                Dispatch {
                    payload: &payload,
                    size,
                    context: &context,
                    stage: &stage,
                    active: &active,
                    progress: &progress,
                },
                &token,
            )
        })
    }))
    .unwrap_or(run::FAILED);
    wipe(&mut env, &payload, size);
    if env.exception_check().unwrap_or(true) {
        let _ = env.exception_clear();
        return run::FAILED;
    }
    result
}
