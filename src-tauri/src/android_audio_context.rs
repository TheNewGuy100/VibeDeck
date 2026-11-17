//! The Android audio output (cpal, through oboe) reads the Activity from `ndk-context`, which only
//! `android-activity` initializes; a Tauri app does not use that crate, so the first track died with
//! "android context was not initialized". The context is handed over from the Activity Tauri
//! already holds, as soon as the app starts (long before any audio is opened).

use std::sync::atomic::{AtomicBool, Ordering};

static DONE: AtomicBool = AtomicBool::new(false);

pub fn init() {
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    // `dispatch` panics when there is no activity yet; nothing is lost if that happens, the
    // context is only needed once audio starts and the next start of the app tries again.
    let _ = std::panic::catch_unwind(|| {
        wry::prelude::dispatch(|env, activity, _webview| {
            let (Ok(vm), Ok(global)) = (env.get_java_vm(), env.new_global_ref(activity)) else {
                DONE.store(false, Ordering::SeqCst);
                return;
            };
            // SAFETY: the VM pointer lives as long as the process and the global reference is
            // leaked on purpose, so the context stays valid for the audio threads.
            unsafe {
                ndk_context::initialize_android_context(
                    vm.get_java_vm_pointer().cast(),
                    global.as_obj().as_raw().cast(),
                );
            }
            std::mem::forget(global);
        });
    });
}
