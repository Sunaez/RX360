//! Puts the icon, the name and version, and the manifest into the Windows program, so that Windows and
//! the user can tell what it is.
use std::{env, fs, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/rx360.ico");
    println!("cargo:rerun-if-changed=assets/rx360.manifest");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = env::var("OUT_DIR").unwrap();
    let assets = format!("{}/assets", env::var("CARGO_MANIFEST_DIR").unwrap()).replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = version.replace('.', ",");
    let rc = Path::new(&out).join("rx360.rc");
    let text = format!(
        r#"1 ICON "{assets}/rx360.ico"
1 24 "{assets}/rx360.manifest"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "RX360 (github.com/Sunaez/RX360)"
      VALUE "FileDescription", "RX360"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "rx360"
      VALUE "OriginalFilename", "rx360.exe"
      VALUE "ProductName", "RX360"
      VALUE "ProductVersion", "{version}"
      VALUE "Comments", "Open source: https://github.com/Sunaez/RX360"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    fs::write(&rc, text).unwrap();
    let gnu = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let done = Path::new(&out).join(if gnu { "rx360.o" } else { "rx360.res" });
    let ran = if gnu {
        ["x86_64-w64-mingw32-windres", "windres"].iter().any(|w| Command::new(w).arg(&rc).arg("-O").arg("coff").arg("-o").arg(&done).status().is_ok_and(|s| s.success()))
    } else {
        ["rc.exe", "llvm-rc"].iter().any(|r| Command::new(r).arg("/fo").arg(&done).arg(&rc).status().is_ok_and(|s| s.success()))
    };
    if ran {
        println!("cargo:rustc-link-arg-bins={}", done.display());
    } else {
        println!("cargo:warning=No resource compiler was found, so rx360.exe will have no icon and no version");
    }
}
