//! Compiles the Blood search kernel into a static library.
//!
//! Without a Blood toolchain the crate uses its `memchr` search instead, so
//! contributors and Windows (where Blood cannot emit static libraries) still
//! build. `CELLAR_REQUIRE_BLOOD=1` turns that into an error.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo::rustc-check-cfg=cfg(blood_kernel)");
    println!("cargo::rerun-if-changed=blood/find.blood");
    println!("cargo::rerun-if-changed=blood/package.blood");
    println!("cargo::rerun-if-env-changed=CELLAR_REQUIRE_BLOOD");
    println!("cargo::rerun-if-env-changed=PATH");
    match build_kernel() {
        Ok(directory) => {
            println!("cargo::rustc-cfg=blood_kernel");
            println!("cargo::rustc-link-search=native={}", directory.display());
            println!("cargo::rustc-link-lib=static=cellar_find_kernel");
        }
        Err(reason) if env::var("CELLAR_REQUIRE_BLOOD").is_ok_and(|value| value == "1") => {
            panic!("the Blood search kernel is required but was not built: {reason}")
        }
        Err(reason) => {
            println!("cargo::warning=grid search uses memchr, not the Blood kernel: {reason}")
        }
    }
}

fn build_kernel() -> Result<PathBuf, String> {
    let variable = |name: &str| env::var(name).map_err(|error| format!("{name}: {error}"));
    let target = match variable("TARGET")?.as_str() {
        "aarch64-apple-darwin" => "macos-arm64",
        "x86_64-unknown-linux-gnu" => "linux-x64",
        "aarch64-unknown-linux-gnu" => "linux-arm64",
        other => return Err(format!("Blood has no static library target for {other}")),
    };
    let output = PathBuf::from(variable("OUT_DIR")?);
    let installed = env::home_dir()
        .map(|home| home.join(".blood/bin/blood"))
        .filter(|path| path.exists());
    let blood = installed.unwrap_or_else(|| "blood".into());
    let run = Command::new(blood)
        .current_dir("blood")
        // Keeps compiler state out of the source tree.
        .env("BLOOD_DB", output.join("blood-store"))
        .args(["build", "cellar_find", "--emit", "staticlib", "--opt", "3"])
        .args(["--target", target, "-o"])
        .arg(output.join("libcellar_find_kernel.a"))
        .output()
        .map_err(|error| format!("could not run blood: {error}"))?;
    if run.status.success() {
        Ok(output)
    } else {
        Err(String::from_utf8_lossy(&run.stderr).replace('\n', " "))
    }
}
