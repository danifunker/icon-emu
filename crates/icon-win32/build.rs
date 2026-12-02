//! The program's resources: the icon, the manifest (common controls 6,
//! per-monitor DPI v2, the UTF-8 code page) and the version information from
//! RELEASE_VERSION (what scripts/dist stamps), compiled with embed-resource.
//! Also bakes the version into APP_VERSION for Help > About.

fn main() {
    println!("cargo:rerun-if-env-changed=RELEASE_VERSION");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/AppIcon.ico");
    let version = std::env::var("RELEASE_VERSION").unwrap_or_else(|_| format!("{}-dev", std::env::var("CARGO_PKG_VERSION").unwrap_or_default()));
    println!("cargo:rustc-env=APP_VERSION={version}");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        resources(&version);
    }
}

/// "1.2.3" -> "1,2,3,0"; "nightly.2026.12.02" -> "2026,12,2,0"; anything else 0,0,0,0.
fn numeric(version: &str) -> String {
    let mut n: Vec<u16> = version.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).take(4).collect();
    n.resize(4, 0);
    n.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

/// app.rc with VER_NUM and VER_STR filled in and its paths made absolute,
/// written to OUT_DIR and compiled from there.
fn resources(version: &str) {
    find_rc();
    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it"));
    let abs = |p: &str| dir.join(p).display().to_string().replace('\\', "/");
    let rc = std::fs::read_to_string(dir.join("app.rc"))
        .expect("app.rc")
        .replace("\"assets/AppIcon.ico\"", &format!("\"{}\"", abs("assets/AppIcon.ico")))
        .replace("\"app.manifest\"", &format!("\"{}\"", abs("app.manifest")))
        .replace("VER_NUM", &numeric(version))
        .replace("VER_STR", &format!("\"{}\"", version.replace('"', "")));
    let path = out.join("icon-win32.rc");
    std::fs::write(&path, rc).expect("writing the resource script");
    // Required, not optional: without the manifest Windows loads the old
    // common controls, which lack TaskDialogIndirect, and the program stops
    // at start with "entry point not found".
    if let Err(e) = embed_resource::compile(&path, embed_resource::NONE).manifest_required() {
        panic!("the icon and the manifest could not be compiled into icon-win32: {e}");
    }
}

/// embed-resource looks for rc.exe through the registry and does not always
/// find it; a binary without its manifest cannot start. When neither `RC`
/// nor the PATH names one, use the newest Windows SDK's (as IRIS does).
fn find_rc() {
    println!("cargo:rerun-if-env-changed=RC");
    if std::env::var_os("RC").is_some() || std::process::Command::new("rc.exe").arg("/?").output().is_ok() {
        return;
    }
    let host = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let mut found: Vec<std::path::PathBuf> = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|r| std::path::PathBuf::from(r).join("Windows Kits").join("10").join("bin"))
        .filter_map(|bin| std::fs::read_dir(bin).ok())
        .flatten()
        .flatten()
        .map(|v| v.path().join(host).join("rc.exe"))
        .filter(|rc| rc.is_file())
        .collect();
    found.sort();
    if let Some(rc) = found.pop() {
        std::env::set_var("RC", rc);
    }
}
