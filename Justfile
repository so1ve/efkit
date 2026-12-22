set shell := ["bash", "-euo", "pipefail", "-c"]

# List available recipes
default:
    @just --list

# Start SvelteKit dev server
dev:
    npx vite dev --host 127.0.0.1 --port 5180

# Preview production build
preview:
    npx vite preview --host 127.0.0.1 --port 5180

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

# Verify operator registries, catalogs, and zero Rust prod CJK strings
check-operators:
    node scripts/check-operators.mjs

# Build multi-threaded WASM solver into src/lib/wasm
build-wasm:
    cargo xtask build-wasm

# Run SvelteKit sync and typecheck
typecheck:
    npx svelte-kit sync && npx svelte-check --tsconfig ./tsconfig.json

# Format Rust workspace
fmt:
    cargo fmt --all

# Run Rust formatting and Clippy lint checks
lint-rust:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --features endfield_solver/ts-export -- -D warnings -W clippy::large_enum_variant -W clippy::type_complexity -W clippy::needless_range_loop

# Run TypeScript unit tests
test-ts:
    npx vitest run

# Run TypeScript unit tests in watch mode
test-ts-watch:
    npx vitest

# Run Rust solver release tests
test-rust:
    cargo test -p endfield_solver --release

# Run consistency checks, TS tests, and Rust tests
test: check-operators check-ts-bindings test-ts test-rust

# Typecheck and build production static bundle
build: typecheck
    npx vite build

# Rebuild everything from scratch (codegen -> bindings -> wasm -> web)
build-all: codegen ts-bindings build-wasm build

# Run full CI checks locally
ci: lint-rust check-operators check-ts-bindings build-wasm test-ts test-rust build deploy-dry-run

# Validate Cloudflare Workers static assets deployment
deploy-dry-run:
    npx cf deploy ./dist --dry-run

# Deploy preview to Cloudflare Workers
deploy-preview:
    npx cf previews deploy ./dist

# Deploy production to Cloudflare Workers
deploy:
    npx cf deploy ./dist
