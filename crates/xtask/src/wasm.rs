use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MT_WASM_RUSTFLAGS: &str = "\
-C target-feature=+simd128,+atomics,+bulk-memory,+mutable-globals \
-C link-arg=--shared-memory \
-C link-arg=--import-memory \
-C link-arg=--max-memory=1073741824 \
-C link-arg=--export=__wasm_init_tls \
-C link-arg=--export=__tls_size \
-C link-arg=--export=__tls_align \
-C link-arg=--export=__tls_base";

const MT_WASM_OPT_FLAGS: &[&str] = &[
    "-O3",
    "--enable-simd",
    "--enable-threads",
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-mutable-globals",
];

const ST_WASM_OPT_FLAGS: &[&str] = &[
    "-O3",
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-mutable-globals",
    "--enable-sign-ext",
    "--enable-multivalue",
];

struct WasmBuildSpec {
    package: &'static str,
    subdir: &'static str,
    target_subdir: &'static str,
    rustflags: &'static str,
    build_std: bool,
    wasm_opt_flags: &'static [&'static str],
}

const WASM_TARGETS: &[WasmBuildSpec] = &[
    WasmBuildSpec {
        package: "endfield_combat_solver",
        subdir: "combat",
        target_subdir: "target/wasm-combat",
        rustflags: MT_WASM_RUSTFLAGS,
        build_std: true,
        wasm_opt_flags: MT_WASM_OPT_FLAGS,
    },
    WasmBuildSpec {
        package: "endfield_dijiang_solver",
        subdir: "dijiang",
        target_subdir: "target/wasm-dijiang",
        rustflags: "",
        build_std: false,
        wasm_opt_flags: ST_WASM_OPT_FLAGS,
    },
];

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

fn prune_stale_top_level(
    out_dir: &Path,
    keep_files: &BTreeSet<OsString>,
    has_snippets: bool,
) -> Result<(), String> {
    for entry in
        fs::read_dir(out_dir).map_err(|err| format!("read dir {}: {err}", out_dir.display()))?
    {
        let entry = entry.map_err(|err| format!("read dir entry {}: {err}", out_dir.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        if name == ".staging" {
            continue;
        }
        if path.is_dir() {
            if !(has_snippets && name == "snippets") {
                fs::remove_dir_all(&path)
                    .map_err(|err| format!("remove stale dir {}: {err}", path.display()))?;
            }
        } else if !keep_files.contains(&name) {
            fs::remove_file(&path)
                .map_err(|err| format!("remove stale file {}: {err}", path.display()))?;
        }
    }
    Ok(())
}

fn stage_and_publish(
    root: &Path,
    spec: &WasmBuildSpec,
    wasm_in: &Path,
    out_dir: &Path,
    staging_dir: &Path,
) -> Result<(), String> {
    let wasm_bg_file = format!("{}_bg.wasm", spec.package);

    run_cmd(
        Command::new("wasm-bindgen")
            .current_dir(root)
            .args(["--target", "web", "--out-dir"])
            .arg(staging_dir)
            .arg(wasm_in),
        &format!("wasm-bindgen ({})", spec.package),
    )?;

    fs::write(
        staging_dir.join("package.json"),
        format!(
            "{{\"type\":\"module\",\"module\":\"./{pkg}.js\",\"main\":\"./{pkg}.js\"}}\n",
            pkg = spec.package
        ),
    )
    .map_err(|err| format!("write staged package.json: {err}"))?;

    let staged_wasm_bg = staging_dir.join(&wasm_bg_file);
    if find_in_path("wasm-opt") {
        run_cmd(
            Command::new("wasm-opt")
                .current_dir(root)
                .args(spec.wasm_opt_flags)
                .arg(&staged_wasm_bg)
                .arg("-o")
                .arg(&staged_wasm_bg),
            &format!("wasm-opt ({})", spec.package),
        )?;
    }

    let staged_snippets = staging_dir.join("snippets");
    let has_snippets = staged_snippets.is_dir();

    // Publish supporting JS/snippet/type files before the binary so readers observing
    // the atomic `.wasm` swap always see consistent glue code on disk.
    sync_snippets(&staged_snippets, &out_dir.join("snippets"))?;

    let mut keep_top_files = BTreeSet::new();
    keep_top_files.insert(OsString::from(&wasm_bg_file));

    for entry in fs::read_dir(staging_dir)
        .map_err(|err| format!("read staging dir {}: {err}", staging_dir.display()))?
    {
        let entry = entry.map_err(|err| format!("read staging entry: {err}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name();
        if name == wasm_bg_file.as_str() {
            continue;
        }
        keep_top_files.insert(name.clone());
        publish_file_if_changed(&path, &out_dir.join(&name))?;
    }

    // Atomically swap the optimized WASM binary last as the single commit point for HMR watchers.
    let out_wasm_bg = out_dir.join(&wasm_bg_file);
    fs::rename(&staged_wasm_bg, &out_wasm_bg)
        .map_err(|err| format!("publish {}: {err}", out_wasm_bg.display()))?;

    prune_stale_top_level(out_dir, &keep_top_files, has_snippets)?;
    Ok(())
}

fn build_target(
    root: &Path,
    cargo: &str,
    wasm_root: &Path,
    spec: &WasmBuildSpec,
) -> Result<(), String> {
    let target_dir = root.join(spec.target_subdir);
    let mut cmd = Command::new(cargo);
    cmd.current_dir(root)
        .env(
            "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS",
            spec.rustflags,
        )
        .args([
            "build",
            "-p",
            spec.package,
            "--target",
            "wasm32-unknown-unknown",
            "--release",
            "--target-dir",
        ])
        .arg(&target_dir);
    if spec.build_std {
        cmd.args(["-Z", "build-std=panic_abort,std"]);
    }
    run_cmd(&mut cmd, &format!("cargo build wasm32 ({})", spec.package))?;

    let out_dir = wasm_root.join(spec.subdir);
    fs::create_dir_all(&out_dir)
        .map_err(|err| format!("create dir {}: {err}", out_dir.display()))?;

    let staging_dir = out_dir.join(".staging");
    if staging_dir.exists() {
        fs::remove_dir_all(&staging_dir)
            .map_err(|err| format!("clean staging dir {}: {err}", staging_dir.display()))?;
    }
    fs::create_dir_all(&staging_dir)
        .map_err(|err| format!("create staging dir {}: {err}", staging_dir.display()))?;

    let wasm_in = target_dir
        .join("wasm32-unknown-unknown/release")
        .join(format!("{}.wasm", spec.package));
    let result = stage_and_publish(root, spec, &wasm_in, &out_dir, &staging_dir);
    let _ = fs::remove_dir_all(&staging_dir);
    result
}

fn prune_legacy_flat_outputs(wasm_root: &Path) -> Result<(), String> {
    let keep_dirs: BTreeSet<&str> = WASM_TARGETS.iter().map(|t| t.subdir).collect();
    for entry in
        fs::read_dir(wasm_root).map_err(|err| format!("read dir {}: {err}", wasm_root.display()))?
    {
        let entry =
            entry.map_err(|err| format!("read dir entry {}: {err}", wasm_root.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        let keep = name
            .to_str()
            .is_some_and(|s| path.is_dir() && keep_dirs.contains(s));
        if keep {
            continue;
        }
        if path.is_dir() {
            fs::remove_dir_all(&path)
                .map_err(|err| format!("remove legacy dir {}: {err}", path.display()))?;
        } else {
            fs::remove_file(&path)
                .map_err(|err| format!("remove legacy file {}: {err}", path.display()))?;
        }
    }
    Ok(())
}

pub fn build(root: &Path) -> Result<(), String> {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let wasm_root = root.join("src/lib/wasm");
    fs::create_dir_all(&wasm_root)
        .map_err(|err| format!("create dir {}: {err}", wasm_root.display()))?;

    for spec in WASM_TARGETS {
        build_target(root, &cargo, &wasm_root, spec)?;
    }

    prune_legacy_flat_outputs(&wasm_root)?;
    Ok(())
}
