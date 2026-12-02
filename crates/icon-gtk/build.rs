//! Bakes the version into APP_VERSION for Help > About: RELEASE_VERSION
//! (what scripts/dist stamps), else the crate's version with "-dev".

fn main() {
    println!("cargo:rerun-if-env-changed=RELEASE_VERSION");
    let version = std::env::var("RELEASE_VERSION").unwrap_or_else(|_| format!("{}-dev", std::env::var("CARGO_PKG_VERSION").unwrap_or_default()));
    println!("cargo:rustc-env=APP_VERSION={version}");
}
