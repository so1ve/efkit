#!/usr/bin/env python3
"""
Unified one-pass game-data synchronization CLI for efkit.

Pipeline (--target all):
  1. Resolve AKEData TableCfg source (pinned default or `--version latest`) into ONE AkeDataSource
  2. Export all domain JSON artifacts sharing in-memory TableCfg, identities, weapons, and foresight data:
       - crates/dijiang-solver/data/dijiang-solver.json & src/lib/data/ship-data.json
       - src/lib/data/weapons-meta.json
       - src/lib/data/planner-catalog.json
       - src/lib/data/essence-catalog.json
       - crates/combat-solver/data/combat-solver.json, src/lib/data/combat-ui.json & atlas-details.json
  3. Flush deduplicated sprite downloads once from AKEData CDN
  4. Regenerate operator registries (scripts/codegen-operators.mjs)
  5. Verify data contracts & invariants (scripts/check-operators.mjs --data-only)
"""
from __future__ import annotations

import argparse
import json
import pathlib
import subprocess

from gamedata.akedata import (
    COMBAT_SOLVER_JSON,
    OPERATOR_IDENTITY_JSON,
    ROOT,
    SCRIPTS_DIR,
    WEAPONS_META_JSON,
    AkeDataSource,
    canonical_char_id,
    read_pinned_table_version,
    write_json_clean,
    write_pinned_table_version,
)
from gamedata.combat_atlas import export_combat_atlas
from gamedata.dijiang import export_dijiang
from gamedata.essence import export_essence
from gamedata.planner import export_planner


def export_weapons_meta(source: AkeDataSource) -> None:
    meta = source.weapons_meta
    write_json_clean(WEAPONS_META_JSON, meta)
    print(
        f"Synced weapons-meta.json ({WEAPONS_META_JSON.stat().st_size / 1024:.1f} KB) | "
        f"{len(meta['weapons'])} weapons, {len(meta['operatorWeapons'])} operator weapon maps"
    )


def _run_node(script_name: str, *args: str) -> None:
    subprocess.run(["node", str(SCRIPTS_DIR / script_name), *args], check=True)


def _load_existing_ids() -> tuple[set[str], set[str], set[str]]:
    ops: set[str] = set()
    if OPERATOR_IDENTITY_JSON.exists():
        raw = json.loads(OPERATOR_IDENTITY_JSON.read_text("utf-8"))
        ops = {str(op["charId"]) for op in raw.get("operators", [])}
    wpns: set[str] = set()
    if WEAPONS_META_JSON.exists():
        raw = json.loads(WEAPONS_META_JSON.read_text("utf-8"))
        wpns = set((raw.get("weapons") or {}).keys())
    suits: set[str] = set()
    if COMBAT_SOLVER_JSON.exists():
        raw = json.loads(COMBAT_SOLVER_JSON.read_text("utf-8"))
        suits = set((raw.get("suits") or {}).keys())
    return ops, wpns, suits


def _collect_sync_summary(
    source: AkeDataSource,
    previous_version: str,
    prev_ops: set[str],
    prev_wpns: set[str],
    prev_suits: set[str],
) -> dict[str, object]:
    char_tbl = source.table("CharacterTable")
    tr = source.tr_zh
    live_chars = {
        canonical_char_id(cid)
        for cid, crow in char_tbl.items()
        if isinstance(crow, dict) and crow.get("engName")
    }
    unregistered_ops = sorted(
        {
            cid: tr(char_tbl.get(cid, {}).get("name")) or cid
            for cid in live_chars
            if cid not in prev_ops
        }.items()
    )
    new_wpns = sorted(
        f"{wid} ({w['name']})"
        for wid, w in source.weapons_meta["weapons"].items()
        if wid not in prev_wpns
    )
    cur_suits: dict[str, dict[str, object]] = {}
    if COMBAT_SOLVER_JSON.exists():
        cur_suits = json.loads(COMBAT_SOLVER_JSON.read_text("utf-8")).get("suits") or {}
    new_suits = sorted(
        f"{sid} ({s.get('name', sid)})"
        for sid, s in cur_suits.items()
        if sid not in prev_suits
    )
    ops_dir = ROOT / "crates" / "combat-solver" / "src" / "operators"
    missing_kits = sorted(
        ident["slug"]
        for ident in source.identities.values()
        if not (ops_dir / f"{ident['slug']}.rs").exists()
    )
    return {
        "previousVersion": previous_version,
        "version": source.version,
        "unregisteredTableOperators": [
            {"charId": cid, "name": name} for cid, name in unregistered_ops
        ],
        "newWeapons": new_wpns,
        "newSuits": new_suits,
        "missingRustKits": missing_kits,
        "staleForesightOverrides": list(source.stale_overrides),
        "warnings": list(source.warnings),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="efkit unified one-pass game-data sync CLI")
    parser.add_argument(
        "--target",
        choices=("dijiang", "weapons", "planner", "essence", "combat", "all"),
        default="all",
        help="Export target (default: all)",
    )
    parser.add_argument(
        "--version",
        default=None,
        help="TableCfg version ('<ver>@<rev>' or 'latest'; defaults to EFKIT_TABLE_VERSION or scripts/tablecfg-version.txt)",
    )
    parser.add_argument(
        "--no-cache",
        action="store_true",
        help="Bypass local TableCfg disk cache and re-fetch from AKEData",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Treat unknown TableCfg enum values as fatal errors instead of warnings",
    )
    parser.add_argument(
        "--update-pin",
        action="store_true",
        help="Write the resolved TableCfg version into scripts/tablecfg-version.txt",
    )
    parser.add_argument(
        "--summary-json",
        default=None,
        help="Optional path to write a structured JSON sync summary (for CI PR descriptions)",
    )
    args = parser.parse_args()

    previous_version = read_pinned_table_version()
    prev_ops, prev_wpns, prev_suits = _load_existing_ids()

    source = AkeDataSource(
        version=args.version,
        use_cache=not args.no_cache,
        strict=args.strict,
    )
    print(f"Sync source: {source.version} ({source.table_base})")

    if args.target == "dijiang":
        export_dijiang(source)
    elif args.target == "weapons":
        export_weapons_meta(source)
    elif args.target == "planner":
        export_weapons_meta(source)
        export_planner(source)
    elif args.target == "essence":
        export_weapons_meta(source)
        export_essence(source)
    elif args.target == "combat":
        export_weapons_meta(source)
        export_combat_atlas(source)
    elif args.target == "all":
        export_dijiang(source)
        export_weapons_meta(source)
        export_planner(source)
        export_essence(source)
        export_combat_atlas(source)

    ok_sprites, total_sprites = source.flush_sprites()
    if total_sprites > 0:
        print(f"Sprites ready: {ok_sprites}/{total_sprites}")
    source.report_foresight_status()

    if args.update_pin:
        write_pinned_table_version(source.version)
        print(f"Updated scripts/tablecfg-version.txt -> {source.version}")

    if args.summary_json:
        summary = _collect_sync_summary(
            source, previous_version, prev_ops, prev_wpns, prev_suits
        )
        out_path = pathlib.Path(args.summary_json)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(
            json.dumps(summary, ensure_ascii=False, indent=2) + "\n",
            "utf-8",
        )

    if args.target == "all":
        _run_node("codegen-operators.mjs")
        _run_node("check-operators.mjs", "--data-only")


if __name__ == "__main__":
    main()
