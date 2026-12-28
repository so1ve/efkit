# efkit Engineering & Architecture Guidelines

This repository is the *Arknights: Endfield* toolkit (`efkit`): Svelte 5 + SvelteKit + Vite + TypeScript frontend paired with split Rust WASM solvers — a multi-threaded combat solver (`crates/combat-solver` -> `src/lib/wasm/combat/`) and a single-threaded Dijiang solver (`crates/dijiang-solver` -> `src/lib/wasm/dijiang/`), sharing canonical operator IDs in `crates/operators` and orchestrated by `crates/xtask`.

## 1. Source of Truth & Tooling

- Always run commands inside the project Nix/devenv shell (`direnv exec . ...` or `just <recipe>`). See `Justfile` for canonical recipes.
- **Canonical solver data**: `crates/combat-solver/data/combat-solver.json` (raw `bbMods` values are canonical truth; do not adopt rounded display text), `crates/dijiang-solver/data/dijiang-solver.json`, `src/lib/data/ship-data.json` (same structured effect schema as `dijiang-solver.json`), `src/lib/data/combat-ui.json`, `src/lib/data/atlas-details.json`, `src/lib/data/weapons-meta.json`, and `scripts/operator-identity.json`.
- Never reintroduce the deleted monolithic `src/lib/data/combat-catalog.json`.
- Changes to the operator list or kit dispatch trait MUST be generated via `just codegen` (`scripts/codegen-operators.mjs`, emitting `operators.gen.ts`, `crates/operators/src/id_gen.rs`, and `crates/combat-solver/src/operators/registry_gen.rs`).
- Changes to Rust FFI request/response types MUST be synced via `just ts-bindings` (`cargo xtask ts-bindings`).

## 2. Hard Architecture & Layering Rules

The Rust combat solver follows a strict dependency hierarchy. These boundaries are **hard constraints** enforced statically by `just check-operators` (`scripts/check-operators.mjs`):

```text
api / catalog
   ↓
engine (world, scheduler, damage, reactions)   <-- 100% operator- & gear-agnostic
   ↑ (generic traits, events, effects)
operators/<slug>.rs   &   equipment/*          <-- all operator/weapon/suit specifics live here
   ↑
build / plan / report                          <-- general optimization driven by metadata & real sim
```

### 2.1 `crates/combat-solver/src/engine/` (Core Simulation Engine)
- **Zero operator knowledge**: NEVER reference any operator slug, `OperatorId::*`, concrete `LocalStateEnum::<Op>`, operator skill name, or operator-specific string keys (`"gilberta_gravity_vuln"`, `"originium_crystal"`, `"water_field"`, `gravity_*`, etc.) in production code.
- **Zero concrete gear knowledge**: NEVER match concrete `Weapon::*`, `CompiledWeaponPassive::*`, or `CompiledSuitPassive::*` variants inside `engine/`. Expose generic hooks/methods in `equipment/` and invoke those from `engine/`.
- **Generic world/target state only**: `TargetWorldState`, `TargetAttachment`, and `ActiveFieldInstance` may only store universal combat mechanics (e.g. `immobilizes: bool`, `status_taken: Option<(ElemFilter, f64)>`, `consume_on_plunge: bool`), never private fields belonging to one operator.
- Placeholder/empty slot states MUST use a generic `LocalStateEnum::Empty` (default), never a real operator's state.

### 2.2 `crates/combat-solver/src/operators/{types,effects,helpers,builder}.rs` (Shared Kit Contract)
- **No single-operator variants or fields**: NEVER add operator-named or single-operator-only variants to `WorldEffect` or `BuffStat` (e.g. `GravityField`, `GravityVuln`, `ApplyCorruptingInfliction`, `ApplySecondaryAnomaly`, `ConsumeSecondaryCorruption`, `GainTimedLink`, `EndSlow`, `SelfShield`), nor single-element boolean fields to `WorldView` (e.g. `target_has_pulse_vuln`, `target_has_phys_vuln`).
- **Parameterize generic primitives instead**:
  - Target selection uses `TargetScope` (`PrimaryOnly`, `SecondaryOnly`, `AllTargets`, etc.).
  - Elemental/status queries use bitmasks (`target_vuln_elem_mask` + `target_has_vuln(Elem)`), `ElemFilter`, and `SkillMask`.
  - Dynamic operator mechanics (such as recalculating vulnerability when target Break stacks change, extending control while a personal field is active, or tracking personal stack timers) belong inside `operators/<slug>.rs` via `LocalState`, `on_fact`, scheduled cues, and generic `WorldEffect::ApplyBuff` / `SetTargetControl`.

### 2.3 `crates/combat-solver/src/equipment/` (Weapons & Suits)
- Owns all weapon and suit proc dispatch, ICDs, stack timers, and same-name non-stacking rules.
- Expose narrow, generic hook entry points for `engine/` (e.g. `on_enter_combat`, `on_suit_event` taking `SuitEvent`, `on_weapon_event` taking `WeaponEvent`, `on_phys_anomaly_extra_hits`, `gear_pre_buff_hit_stats`, `gear_post_buff_hit_dmg_mods`, `on_post_hit_crit`, `weapon_hit_segment_dmg_bonus`, `weapon_hit_segment_post`, `CompiledWeaponPassive::on_support_event`) so `engine/` never branches on concrete weapon or suit variants.
- Keep `GearLocalState` enums compact (`gear_local_state_enums_remain_compact`).

### 2.4 `crates/combat-solver/src/build/` & `plan/` (Build Pruning & Rotation Search)
- **Zero operator-specific heuristics**: NEVER branch on operator slugs or `OperatorId::*` variants in production code (only generic user-input lookup via `OperatorId::from_id_or_alias` is permitted).
- Drive Pareto masks, stance reachability, role resolution, and search candidates exclusively from generic kit metadata, capability methods (e.g. `has_wisd_will_threshold()`, `is_team_aura()`, `query_operator_stances()`), and real simulation results.
- Keep search monotonic across expanded scopes (`WeaponsAndEquips >= KeepWeapons` on the same tier/scenario) and strict on feasibility for fixed manual programs.

## 3. Code Design & Hygiene Standards

- **Fix the root cause at the owning layer**: Never patch around a core bug inside a downstream module or add an ad-hoc special case for a failing preset/test. Delete superseded paths and migrate callers cleanly.
- **Zero CJK string literals in Rust production code**: All production code across `crates/operators/src/`, `crates/dijiang-solver/src/`, and `crates/combat-solver/src/` (outside `#[cfg(test)]`) MUST contain zero Chinese characters (`just check-operators`). All UI copy lives in `src/lib/i18n/`.
- **Zero middle-dot characters (`U+00B7`)**: Forbidden across `src/`, `crates/`, and `scripts/` (`just check-operators`). Draw visual separators with CSS.
- **Zero hardcoded Chinese operator names**: Outside generated registries (`operators.gen.ts`, `registry_gen.rs`), always resolve operator names through canonical IDs (`OperatorId` / `OPERATOR_META`).
- **Keep production APIs narrow**: Do not expose internal state or add production switches solely for tests; use plain `pub` for public APIs and keep internals private.

## 4. Frontend & UI Standards

- Use Svelte 5 runes (`$state`, `$derived`, `$effect`), scoped `<style>`, and existing CSS custom properties (`--surface`, `--border`, `--ink`, `--accent`, etc.). Do not introduce a parallel styling framework.
- Reuse shared UI primitives (`ResponsivePopover` for desktop dropdown + mobile drawer, `SelectMenu`, `SegmentedControl`, `OperatorPicker`, `ScrollArea`).
- Keep UI microcopy plain, concise, and aligned with community terminology; avoid redundant subtitles or filler copy.
- Verify desktop and narrow mobile (375px / 320px) layouts and keyboard interaction before finishing UI changes.

## 5. Formatting, Testing & Git Workflow

- Format directly via `just fmt` (`cargo fmt --all`); never hand-edit formatting after `--check`.
- Required verification chain for solver/frontend changes:
  1. `just fmt`
  2. `just lint-rust` (Clippy `-D warnings`)
  3. `just check-operators` (registries, catalogs, 0 CJK, 0 `U+00B7`, core layer isolation guard)
  4. `just check-ts-bindings`
  5. `just test-rust` (`cargo test --workspace --exclude xtask --release`)
  6. `just build-wasm` (builds MT `src/lib/wasm/combat/` + ST `src/lib/wasm/dijiang/`)
  7. `just test-ts` (`pnpm exec vitest run`)
  8. `just build` (`svelte-check` + `vite build`)
- **Snapshot discipline**:
  - For **pure architectural refactors**, ALL `insta` snapshots MUST pass unchanged under `INSTA_UPDATE=no`.
  - For intentional formula/search changes, inspect every snapshot diff before updating and verify no unintended regressions.
- **Git**: NEVER run `git commit` or `git push` unless explicitly requested by the user.
