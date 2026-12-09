use std::{env, fs, path::PathBuf};
use winresource::{VersionInfo, WindowsResource};

fn main() {
    println!("cargo:rerun-if-changed=../public/favicon.ico");
    println!("cargo:rerun-if-changed=../package.json");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"))
        .join("..");
    let package = fs::read_to_string(root.join("package.json")).expect("read Flect version");
    let version = package
        .lines()
        .find_map(|line| line.trim().strip_prefix("\"version\":"))
        .and_then(|value| value.trim().split('"').nth(1))
        .expect("Flect package.json version");
    let mut numeric = [0u16; 4];
    for (slot, component) in numeric
        .iter_mut()
        .zip(version.split('-').next().unwrap().split('.'))
    {
        *slot = component
            .parse()
            .expect("numeric Windows version component");
    }
    let value = numeric
        .iter()
        .fold(0u64, |packed, &part| (packed << 16) | u64::from(part));
    let icon = root.join("public").join("favicon.ico");
    WindowsResource::new()
        .set_icon(icon.to_str().expect("Windows icon path is UTF-8"))
        .set("CompanyName", "L.A.P. Tutorials")
        .set("FileDescription", "Flect Preview")
        .set("ProductName", "Flect Preview")
        .set("OriginalFilename", "flect-preview.exe")
        .set("FileVersion", version)
        .set("ProductVersion", version)
        .set_version_info(VersionInfo::FILEVERSION, value)
        .set_version_info(VersionInfo::PRODUCTVERSION, value)
        .compile()
        .expect("compile Flect Windows icon and version resources");
}
