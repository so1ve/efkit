use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const WASM_BG_FILE: &str = "endfield_solver_bg.wasm";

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

fn collect_relative_files(
    base: &Path,
    dir: &Path,
    out: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}", dir.display()))? {
        let entry = entry.map_err(|err| format!("read dir entry {}: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_relative_files(base, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|err| format!("strip prefix {}: {err}", path.display()))?;
            out.insert(rel.to_path_buf());
        }
    }
    Ok(())
}

fn publish_file_if_changed(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.is_file() {
        let src_bytes = fs::read(src).map_err(|err| format!("read {}: {err}", src.display()))?;
        let dst_bytes = fs::read(dst).map_err(|err| format!("read {}: {err}", dst.display()))?;
        if src_bytes == dst_bytes {
            return Ok(());
        }
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("create dir {}: {err}", parent.display()))?;
    }
    fs::rename(src, dst)
        .map_err(|err| format!("rename {} -> {}: {err}", src.display(), dst.display()))
}

fn prune_stale_entries(base: &Path, dir: &Path, keep: &BTreeSet<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}", dir.display()))? {
        let entry = entry.map_err(|err| format!("read dir entry {}: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            prune_stale_entries(base, &path, keep)?;
            let is_empty = fs::read_dir(&path)
                .map_err(|err| format!("read dir {}: {err}", path.display()))?
                .next()
                .is_none();
            if is_empty {
                fs::remove_dir(&path)
                    .map_err(|err| format!("remove empty dir {}: {err}", path.display()))?;
            }
        } else {
            let rel = path
                .strip_prefix(base)
                .map_err(|err| format!("strip prefix {}: {err}", path.display()))?;
            if !keep.contains(rel) {
                fs::remove_file(&path)
                    .map_err(|err| format!("remove stale file {}: {err}", path.display()))?;
            }
        }
    }
    Ok(())
}

fn sync_snippets(staged_snippets: &Path, out_snippets: &Path) -> Result<(), String> {
    if !staged_snippets.is_dir() {
        if out_snippets.exists() {
            fs::remove_dir_all(out_snippets)
                .map_err(|err| format!("remove stale snippets dir: {err}"))?;
        }
        return Ok(());
    }

    let mut staged_files = BTreeSet::new();
    collect_relative_files(staged_snippets, staged_snippets, &mut staged_files)?;
    for rel in &staged_files {
        publish_file_if_changed(&staged_snippets.join(rel), &out_snippets.join(rel))?;
    }
    if out_snippets.is_dir() {
        prune_stale_entries(out_snippets, out_snippets, &staged_files)?;
    }
    Ok(())
}

fn stage_and_publish(
    root: &Path,
    wasm_in: &Path,
    out_dir: &Path,
    staging_dir: &Path,
) -> Result<(), String> {
    run_cmd(
        Command::new("wasm-bindgen")
            .current_dir(root)
            .args(["--target", "web", "--out-dir"])
            .arg(staging_dir)
            .arg(wasm_in),
        "wasm-bindgen",
    )?;

    fs::write(
        staging_dir.join("package.json"),
        "{\"type\":\"module\",\"module\":\"./endfield_solver.js\",\"main\":\"./endfield_solver.js\"}\n",
    )
    .map_err(|err| format!("write staged package.json: {err}"))?;

    let staged_wasm_bg = staging_dir.join(WASM_BG_FILE);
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
                .arg(&staged_wasm_bg)
                .arg("-o")
                .arg(&staged_wasm_bg),
            "wasm-opt",
        )?;
    }

    // Publish supporting JS/snippet/type files before the binary so readers observing
    // the atomic `.wasm` swap always see consistent glue code on disk.
    sync_snippets(&staging_dir.join("snippets"), &out_dir.join("snippets"))?;

    for entry in fs::read_dir(staging_dir)
        .map_err(|err| format!("read staging dir {}: {err}", staging_dir.display()))?
    {
        let entry = entry.map_err(|err| format!("read staging entry: {err}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        if name == WASM_BG_FILE {
            continue;
        }
        publish_file_if_changed(&path, &out_dir.join(name))?;
    }

    // Atomically swap the optimized WASM binary last as the single commit point for HMR watchers.
    let out_wasm_bg = out_dir.join(WASM_BG_FILE);
    fs::rename(&staged_wasm_bg, &out_wasm_bg)
        .map_err(|err| format!("publish {}: {err}", out_wasm_bg.display()))?;

    Ok(())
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
    fs::create_dir_all(&out_dir)
        .map_err(|err| format!("create dir {}: {err}", out_dir.display()))?;

    let staging_dir = out_dir.join(".staging");
    if staging_dir.exists() {
        fs::remove_dir_all(&staging_dir)
            .map_err(|err| format!("clean staging dir {}: {err}", staging_dir.display()))?;
    }
    fs::create_dir_all(&staging_dir)
        .map_err(|err| format!("create staging dir {}: {err}", staging_dir.display()))?;

    let wasm_in = root.join("target/wasm32-unknown-unknown/release/endfield_solver.wasm");
    let result = stage_and_publish(root, &wasm_in, &out_dir, &staging_dir);
    let _ = fs::remove_dir_all(&staging_dir);
    result
}
