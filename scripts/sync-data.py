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
import subprocess

from gamedata.akedata import (
    SCRIPTS_DIR,
    WEAPONS_META_JSON,
    AkeDataSource,
    write_json_clean,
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
        help="TableCfg version ('<ver>@<rev>' or 'latest'; defaults to EFKIT_TABLE_VERSION or pinned default)",
    )
    parser.add_argument(
        "--no-cache",
        action="store_true",
        help="Bypass local TableCfg disk cache and re-fetch from AKEData",
    )
    args = parser.parse_args()

    source = AkeDataSource(version=args.version, use_cache=not args.no_cache)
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

    if args.target == "all":
        _run_node("codegen-operators.mjs")
        _run_node("check-operators.mjs", "--data-only")


if __name__ == "__main__":
    main()
