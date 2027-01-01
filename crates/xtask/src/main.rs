mod isolation;
mod ts_bindings;
mod wasm;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn print_usage() {
    eprintln!(
        "Usage: cargo xtask <command> [options]\n\n\
         Commands:\n  \
           ts-bindings [--check]   Generate or verify Rust -> TypeScript API bindings\n  \
           check-isolation         Run AST-level static isolation & prod-CJK gate\n  \
           build-wasm              Build combat (MT) and dijiang (ST) WASM solvers into src/lib/wasm"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = repo_root();

    let result = match args.first().map(String::as_str) {
        Some("ts-bindings") => match args.get(1).map(String::as_str) {
            None => ts_bindings::run(&root, false),
            Some("--check") if args.len() == 2 => ts_bindings::run(&root, true),
            _ => {
                eprintln!("Unknown arguments for ts-bindings: {:?}", &args[1..]);
                print_usage();
                return ExitCode::FAILURE;
            }
        },
        Some("check-isolation") if args.len() == 1 => isolation::run(&root),
        Some("build-wasm") if args.len() == 1 => wasm::build(&root),
        Some("-h" | "--help" | "help") => {
            print_usage();
            return ExitCode::SUCCESS;
        }
        _ => {
            if let Some(cmd) = args.first() {
                eprintln!("Unknown xtask command: {cmd}");
            }
            print_usage();
            return ExitCode::FAILURE;
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask failed: {err}");
            ExitCode::FAILURE
        }
    }
}
