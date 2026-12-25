use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=bob.rc");
    println!("cargo:rerun-if-changed=bob.ico");
    println!("cargo:rerun-if-changed=assets/ibm-plex-mono/OFL.txt");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bob.res");
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let compiler = fs::read_dir(sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(compiler)
        .args(["/nologo", "/fo"])
        .arg(&output)
        .arg("bob.rc")
        .status()
        .expect("Install the Windows SDK resource compiler (rc.exe)");
    assert!(status.success(), "Could not compile the Bob icon");
    println!("cargo:rustc-link-arg-bin=bob={}", output.display());
}
