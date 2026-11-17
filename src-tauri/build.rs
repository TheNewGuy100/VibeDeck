fn main() {
    println!("cargo:rerun-if-changed=../.env");
    if let Ok(contents) = std::fs::read_to_string("../.env") {
        for line in contents.lines() {
            if let Some(secret) = line.strip_prefix("GOOGLE_CLIENT_SECRET=") {
                println!("cargo:rustc-env=VIBE_GOOGLE_CLIENT_SECRET={secret}");
            }
        }
    }
    // The audio output (cpal/oboe) is C++: on Android the library has to name the shared C++ runtime
    // as a dependency, otherwise it loads with `cannot locate symbol "__cxa_pure_virtual"`. The
    // runtime itself is packaged by the Tauri CLI, which links it into `jniLibs` once it is listed.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-lib=c++_shared");
    }
    tauri_build::build()
}
