use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/CrabCap.ico");
    println!("cargo:rerun-if-changed=assets/CrabCap.rc");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("CrabCap.res");
    let sdk = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(
                env::var_os("ProgramFiles(x86)")
                    .unwrap_or_else(|| r"C:\Program Files (x86)".into()),
            )
            .join(r"Windows Kits\10")
        });
    let compiler = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            std::fs::read_dir(sdk.join("bin"))
                .ok()?
                .flatten()
                .map(|dir| dir.path().join("x64").join("rc.exe"))
                .filter(|rc| rc.is_file())
                .max()
        })
        .unwrap_or_else(|| "rc.exe".into());
    let result = Command::new(compiler)
        .arg("/nologo")
        .arg("/fo")
        .arg(&out)
        .arg("assets/CrabCap.rc")
        .status()
        .expect("Instala el SDK de Windows o indica la ruta de rc.exe con RC");
    assert!(result.success(), "Error al generar los recursos de CrabCap");
    println!("cargo:rustc-link-arg-bin=crabcap={}", out.display());
}
