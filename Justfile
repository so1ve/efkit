set shell := ["bash", "-euo", "pipefail", "-c"]

# List available recipes
default:
    @just --list

# Start SvelteKit dev server
dev:
    pnpm exec vite dev --host 127.0.0.1 --port 5180

# Preview production build
preview:
    pnpm exec vite preview --host 127.0.0.1 --port 5180

# Sync game data from TableCfg and regenerate operator registries
sync-data target="all":
    python3 scripts/sync-data.py --target {{ target }}

# Regenerate dual-end operator registries (TS + Rust)
codegen:
    node scripts/codegen-operators.mjs

# Generate TypeScript bindings from Rust FFI types
ts-bindings:
    cargo xtask ts-bindings

# Verify generated TypeScript bindings have no drift
check-ts-bindings:
    cargo xtask ts-bindings --check

# Verify operator registries, catalogs, AST isolation, and zero Rust prod CJK strings
check-operators:
    node scripts/check-operators.mjs
    cargo xtask check-isolation

# Build combat (MT) and dijiang (ST) WASM solvers into src/lib/wasm/{combat,dijiang}
build-wasm:
    cargo xtask build-wasm

# Run SvelteKit sync and typecheck
typecheck:
    pnpm exec svelte-kit sync && pnpm exec svelte-check --tsconfig ./tsconfig.json

# Format Rust workspace
fmt:
    cargo fmt --all

# Run Rust formatting and Clippy lint checks
lint-rust:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --features endfield_combat_solver/ts-export,endfield_dijiang_solver/ts-export -- -D warnings

# Run TypeScript unit tests
test-ts:
    pnpm exec vitest run

# Run TypeScript unit tests in watch mode
test-ts-watch:
    pnpm exec vitest

# Run Rust workspace release tests
test-rust:
    cargo test --workspace --exclude xtask --release

# Run consistency checks, TS tests, and Rust tests
test: check-operators check-ts-bindings test-ts test-rust

# Typecheck and build production static bundle
build: typecheck
    pnpm exec vite build

# Rebuild everything from scratch (codegen -> bindings -> wasm -> web)
build-all: codegen ts-bindings build-wasm build

# Run full CI checks locally
ci: lint-rust check-operators check-ts-bindings build-wasm test-ts test-rust build deploy-dry-run

# Validate Cloudflare Workers deployment
deploy-dry-run:
    pnpm exec cf deploy --prebuilt --dry-run

# Deploy preview to Cloudflare Workers
deploy-preview:
    pnpm exec cf previews deploy --prebuilt

# Deploy production to Cloudflare Workers
deploy:
    pnpm exec cf deploy --prebuilt
