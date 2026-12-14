use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    // The resource (exe icon + version info) only exists for Windows builds.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("bc1-emulator-res.o");

    // GNU toolchains ship `windres`; when cross-compiling from Linux it is
    // usually prefixed with the target triple.
    let mut built = false;
    for tool in ["x86_64-w64-mingw32-windres", "windres", "llvm-rc"] {
        let mut cmd = Command::new(tool);
        if tool == "llvm-rc" {
            cmd.current_dir(manifest.join("assets"))
                .arg("/fo")
                .arg(&out)
                .arg("app.rc");
        } else {
            cmd.current_dir(manifest.join("assets"))
                .args(["app.rc", "-O", "coff", "-o"])
                .arg(&out);
        }
        if matches!(cmd.status(), Ok(s) if s.success()) {
            built = true;
            break;
        }
    }

    if built {
        println!("cargo:rustc-link-arg={}", out.display());
    } else {
        println!(
            "cargo:warning=windres/llvm-rc non trovato: icona e versione Windows non incorporate"
        );
    }
}
