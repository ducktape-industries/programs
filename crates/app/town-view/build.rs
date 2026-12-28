use std::{env, path::PathBuf, process::Command};

fn main() {
    sentences::build();
    println!("cargo:rerun-if-changed=web");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out = env::var_os("OUT_DIR").expect("build output directory");
    let status = Command::new("python3")
        .arg(root.join("web/build.py"))
        .arg(root.join("web"))
        .arg(out)
        .status()
        .expect("Town's offline page build requires python3");
    assert!(status.success(), "Town page build failed");
}
