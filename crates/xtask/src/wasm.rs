use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

fn run_cmd(cmd: &mut Command, label: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|err| format!("failed to spawn {label}: {err}"))?;
    if !status.success() {
        return Err(format!("{label} exited with status {status}"));
    }
    Ok(())
}

fn find_in_path(bin: &str) -> bool {
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&paths).any(|dir| dir.join(bin).is_file())
}

pub fn build(root: &Path) -> Result<(), String> {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    run_cmd(
        Command::new(cargo).current_dir(root).args([
            "build",
            "-p",
            "endfield_solver",
            "--target",
            "wasm32-unknown-unknown",
            "--release",
            "-Z",
            "build-std=panic_abort,std",
        ]),
        "cargo build (wasm32)",
    )?;

    let out_dir = root.join("src/lib/wasm");
    let wasm_in = root.join("target/wasm32-unknown-unknown/release/endfield_solver.wasm");
    run_cmd(
        Command::new("wasm-bindgen")
            .current_dir(root)
            .args(["--target", "web", "--out-dir"])
            .arg(&out_dir)
            .arg(&wasm_in),
        "wasm-bindgen",
    )?;

    fs::write(
        out_dir.join("package.json"),
        "{\"type\":\"module\",\"module\":\"./endfield_solver.js\",\"main\":\"./endfield_solver.js\"}\n",
    )
    .map_err(|err| format!("write src/lib/wasm/package.json: {err}"))?;

    let wasm_bg = out_dir.join("endfield_solver_bg.wasm");
    if find_in_path("wasm-opt") {
        run_cmd(
            Command::new("wasm-opt")
                .current_dir(root)
                .args([
                    "-O3",
                    "--enable-simd",
                    "--enable-threads",
                    "--enable-bulk-memory",
                    "--enable-nontrapping-float-to-int",
                    "--enable-mutable-globals",
                ])
                .arg(&wasm_bg)
                .arg("-o")
                .arg(&wasm_bg),
            "wasm-opt",
        )?;
    }

    Ok(())
}
