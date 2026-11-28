//! Gives the client's main thread a larger stack on Windows, where the default 1 MiB is too little for the frames that
//! building the client's schedule and first frames needs once the Vantage and engine systems are all present.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") && std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
}
