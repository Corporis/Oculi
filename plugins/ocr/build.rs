//! ONNX Runtime's prebuilt library calls `__isPlatformVersionAtLeast`, which
//! clang keeps in its own runtime; rustc does not link that by itself.

use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let output = Command::new("xcrun")
        .args(["clang", "-print-resource-dir"])
        .output()
        .expect("xcrun runs: install Xcode");
    assert!(output.status.success(), "xcrun found no clang: install Xcode");
    let dir = String::from_utf8(output.stdout).expect("a path in UTF-8");
    println!("cargo:rustc-link-search=native={}/lib/darwin", dir.trim());
    println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
}
