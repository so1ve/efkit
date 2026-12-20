#!/usr/bin/env python3
"""
Unified data synchronization and normalization CLI for efkit.

Targets:
  - normalize: Clean middle-dots (U+00B7) across all 4 data catalogs and
               normalize operator keys/metadata (id, slug, name, enName, portrait, aliases)
               in-place without requiring remote icon downloads.
  - planner:   Run sync-planner-data.py from TableCfg.
  - essence:   Run sync-essence-data.py from TableCfg.
  - combat:    Run sync-combat-data.py from TableCfg.
  - all:       Run normalize(ship) -> planner -> essence -> combat -> normalize.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

from _tablecfg import (
    COMBAT_JSON,
    ENDMIN_ALIASES,
    ENDMIN_CANONICAL_ID,
    ESSENCE_JSON,
    PLANNER_JSON,
    SHIP_JSON,
    build_operator_identities,
    canonical_char_id,
    eng_name_to_slug,
    resolve_portrait_path,
    sanitize_no_middot,
    write_json_clean,
)

SCRIPTS_DIR = Path(__file__).resolve().parent


def normalize_existing_catalogs() -> None:
    # 1. Normalize ship-data.json: deduplicate Endministrator variants onto chr_9000_endmin,
    # enrich slug + portrait + aliases, and scrub U+00B7 everywhere.
    ship = sanitize_no_middot(json.loads(SHIP_JSON.read_text("utf-8")))
    dedup_ops = []
    seen_ids: set[str] = set()
    for op in ship.get("operators", []):
        cid = canonical_char_id(op["charId"])
        if cid in seen_ids:
            continue
        seen_ids.add(cid)
        en_name = op.get("enName") or "Endministrator"
        slug = eng_name_to_slug(en_name)
        portrait = resolve_portrait_path(cid)
        aliases = list(ENDMIN_ALIASES) if cid == ENDMIN_CANONICAL_ID else []
        merged = {
            **op,
            "charId": cid,
            "slug": slug,
            "enName": en_name,
            "portrait": portrait,
            **({"aliases": aliases} if aliases else {}),
        }
        dedup_ops.append(merged)
    ship["operators"] = dedup_ops
    write_json_clean(SHIP_JSON, ship, pretty=True)

    identities = build_operator_identities()
    by_name = {meta["name"]: cid for cid, meta in identities.items()}

    def resolve_op_id(key_or_name: str) -> str:
        if key_or_name in identities:
            return key_or_name
        canon = canonical_char_id(key_or_name)
        if canon in identities:
            return canon
        if key_or_name in by_name:
            return by_name[key_or_name]
        raise KeyError(f"Unknown operator identifier in catalog: {key_or_name!r}")

    # 2. Normalize planner-catalog.json: key operators by canonical charId + enrich slug/enName/portrait
    planner = sanitize_no_middot(json.loads(PLANNER_JSON.read_text("utf-8")))
    norm_planner_ops = {}
    for raw_key, op in planner.get("operators", {}).items():
        cid = resolve_op_id(op.get("id") or raw_key)
        ident = identities[cid]
        norm_planner_ops[cid] = {
            "id": cid,
            "slug": ident["slug"],
            "name": ident["name"],
            "enName": ident["enName"],
            "portrait": ident["portrait"],
            **{k: v for k, v in op.items() if k not in ("id", "slug", "name", "enName", "portrait")},
        }
    # Preserve deterministic canonical operator ordering
    planner["operators"] = {
        cid: norm_planner_ops[cid]
        for cid in identities.keys()
        if cid in norm_planner_ops
    }
    write_json_clean(PLANNER_JSON, planner)

    # 3. Normalize essence-catalog.json: convert signatureFor / recommendedFor to canonical charIds & scrub U+00B7
    essence = sanitize_no_middot(json.loads(ESSENCE_JSON.read_text("utf-8")))
    for wid, w in essence.get("weapons", {}).items():
        w["signatureFor"] = [resolve_op_id(x) for x in w.get("signatureFor", [])]
        w["recommendedFor"] = [resolve_op_id(x) for x in w.get("recommendedFor", [])]
    write_json_clean(ESSENCE_JSON, essence)

    # 4. Normalize combat-catalog.json: key operators by canonical charId + enrich slug/enName/portrait
    combat = sanitize_no_middot(json.loads(COMBAT_JSON.read_text("utf-8")))
    norm_combat_ops = {}
    for raw_key, op in combat.get("operators", {}).items():
        cid = resolve_op_id(op.get("id") or raw_key)
        ident = identities[cid]
        norm_combat_ops[cid] = {
            "id": cid,
            "slug": ident["slug"],
            "name": ident["name"],
            "enName": ident["enName"],
            "portrait": ident["portrait"],
            **{k: v for k, v in op.items() if k not in ("id", "slug", "name", "enName", "portrait")},
        }
    combat["operators"] = {
        cid: norm_combat_ops[cid]
        for cid in identities.keys()
        if cid in norm_combat_ops
    }
    write_json_clean(COMBAT_JSON, combat)

    print(
        f"Normalized 4 catalogs: "
        f"ship={len(ship['operators'])} ops, "
        f"planner={len(planner['operators'])} ops, "
        f"essence={len(essence['weapons'])} weapons, "
        f"combat={len(combat['operators'])} ops (0 U+00B7)."
    )


def run_child(script_name: str) -> None:
    subprocess.run([sys.executable, str(SCRIPTS_DIR / script_name)], check=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="efkit data sync and normalization CLI")
    parser.add_argument(
        "--target",
        choices=("normalize", "planner", "essence", "combat", "all"),
        default="normalize",
        help="Sync or normalize target (default: normalize)",
    )
    args = parser.parse_args()

    if args.target == "normalize":
        normalize_existing_catalogs()
    elif args.target == "planner":
        normalize_existing_catalogs()
        run_child("sync-planner-data.py")
    elif args.target == "essence":
        normalize_existing_catalogs()
        run_child("sync-essence-data.py")
    elif args.target == "combat":
        normalize_existing_catalogs()
        run_child("sync-combat-data.py")
    elif args.target == "all":
        normalize_existing_catalogs()
        run_child("sync-planner-data.py")
        run_child("sync-essence-data.py")
        run_child("sync-combat-data.py")
        normalize_existing_catalogs()


if __name__ == "__main__":
    main()
