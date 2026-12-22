#!/usr/bin/env python3
"""
Unified one-pass DAG data synchronization CLI for efkit.

Pipeline (--target all):
  1. Read TableCfg (/tmp/efkit_tablecfg) + scripts/operator-identity.json
  2. Emit Dijiang artifacts:
       - crates/solver/data/dijiang-solver.json (structured solver rules, zero text matching)
       - src/lib/data/ship-data.json            (lightweight UI display metadata)
  3. Emit shared weapon identity artifact:
       - src/lib/data/weapons-meta.json         (87 weapons single source of truth)
  4. Emit domain JSON artifacts:
       - src/lib/data/planner-catalog.json      (via sync-planner-data.py)
       - src/lib/data/essence-catalog.json      (via sync-essence-data.py)
       - crates/solver/data/combat-solver.json  (via sync-combat-data.py)
       - src/lib/data/combat-ui.json            (via sync-combat-data.py)
       - src/lib/data/atlas-details.json        (via sync-combat-data.py)
  5. Validate cross-file schema consistency (36 operators, 87 weapons, 0 missing refs, 0 U+00B7)
  6. Run node scripts/codegen-operators.mjs (updates operators.gen.ts & registry_gen.rs)
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

from _tablecfg import (
    ATLAS_DETAILS_JSON,
    COMBAT_SOLVER_JSON,
    COMBAT_UI_JSON,
    DIJIANG_SOLVER_JSON,
    ESSENCE_JSON,
    PLANNER_JSON,
    SCRIPTS_DIR,
    SHIP_JSON,
    TABLE_VERSION,
    WEAPONS_META_JSON,
    build_operator_identities,
    load_table,
    make_translator,
    write_json_clean,
)

PROFESSION_NAMES = {
    0: "近卫",
    2: "重装",
    4: "辅助",
    5: "术师",
    7: "先锋",
    8: "突击",
}

ROOM_NAMES = {
    0: "总控中枢",
    1: "制造舱",
    2: "培养舱",
    3: "会客室",
    5: "会客室",
}

EXP_TYPE_KEY = {
    1: "op_exp",
    2: "wp_exp",
}

GROW_TYPE_KEY = {
    1: "fungus",
    2: "crystal",
    3: "mineral",
}


def _param_float(params: list[dict[str, Any]], idx: int) -> float:
    p = params[idx]
    if p.get("valueFloatList"):
        return round(float(p["valueFloatList"][0]), 4)
    if p.get("valueIntList"):
        return float(p["valueIntList"][0])
    raise ValueError(f"Missing numeric parameter at index {idx}: {params!r}")


def _param_int(params: list[dict[str, Any]], idx: int) -> int:
    p = params[idx]
    if p.get("valueIntList"):
        return int(p["valueIntList"][0])
    if p.get("valueFloatList"):
        return int(round(float(p["valueFloatList"][0])))
    raise ValueError(f"Missing integer parameter at index {idx}: {params!r}")


def _decode_spaceship_effect(
    effect_type: int,
    params: list[dict[str, Any]],
) -> tuple[dict[str, Any], dict[str, Any]]:
    """
    Decode structured TableCfg SpaceshipSkillTable effectType + parameters into:
      (solver_effect, ui_effect)
    with ZERO Chinese text parsing.
    """
    if effect_type == 0:
        rate = _param_float(params, 0)
        return (
            {"kind": "mood_recovery_all", "rate": rate},
            {"type": 0, "key": "MoodRecoveryAll", "rate": rate},
        )
    if effect_type == 1:
        rate = _param_float(params, 0)
        return (
            {"kind": "room_mood_consume_down", "rate": rate},
            {"type": 1, "key": "RoomMoodConsumeDown", "rate": rate},
        )
    if effect_type == 3:
        rate = _param_float(params, 0)
        grow_type = _param_int(params, 1)
        if grow_type not in GROW_TYPE_KEY:
            raise ValueError(f"Unknown growType {grow_type} in SpaceshipSkillTable")
        return (
            {"kind": "grow_speed_up", "growType": GROW_TYPE_KEY[grow_type], "rate": rate},
            {"type": 3, "key": "GrowSpeedUp", "rate": rate, "growType": grow_type},
        )
    if effect_type == 4:
        rate = _param_float(params, 0)
        return (
            {"kind": "clue_efficiency_up", "rate": rate},
            {"type": 4, "key": "ClueEfficiencyUp", "rate": rate},
        )
    if effect_type == 6:
        clue_no = _param_int(params, 0)
        tier = _param_int(params, 1)
        return (
            {"kind": "clue_probability_up", "clueNo": clue_no, "tier": tier},
            {"type": 6, "key": "ClueProbabilityUp", "clueNo": clue_no, "tier": tier},
        )
    if effect_type == 7:
        rate = _param_float(params, 0)
        exp_type = _param_int(params, 1)
        if exp_type not in EXP_TYPE_KEY:
            raise ValueError(f"Unknown expType {exp_type} in SpaceshipSkillTable")
        return (
            {"kind": "manufacture_efficiency_up", "expType": EXP_TYPE_KEY[exp_type], "rate": rate},
            {"type": 7, "key": "ManufactureEfficiencyUp", "rate": rate, "expType": exp_type},
        )
    raise ValueError(f"Unsupported SpaceshipSkillTable effectType={effect_type}")


def sync_dijiang_data() -> None:
    char_tbl = load_table("CharacterTable")
    growth_tbl = load_table("CharGrowthTable")
    scst = load_table("SpaceshipCharSkillTable")
    sst = load_table("SpaceshipSkillTable")
    zh = load_table("I18nTextTable_CN")

    tr = make_translator(zh)
    identities = build_operator_identities(char_tbl, zh)

    solver_ops = []
    ui_ops = []

    for cid, ident in identities.items():
        # Exact unlock breakStage from CharGrowthTable factorySkillNodeInfo (nodeType == 5)
        unlock_map: dict[tuple[int, int], int] = {}
        for node in growth_tbl.get(cid, {}).get("talentNodeMap", {}).values():
            if node.get("nodeType") == 5:
                fi = node.get("factorySkillNodeInfo", {})
                unlock_map[(int(fi.get("index", 0)) + 1, int(fi.get("level", 1)))] = int(
                    fi.get("breakStage", 1)
                )

        solver_skills = []
        ui_skills = []
        char_ship = scst.get(cid)
        if char_ship:
            for item in char_ship.get("skillList", []):
                sid = item["skillId"]
                slot = int(item["skillIndex"]) + 1
                srow = sst[sid]
                lv = int(srow["level"])
                room_type = int(srow["roomType"])
                effect_type = int(srow["effectType"])
                unlock = unlock_map.get(
                    (slot, lv),
                    (1 if lv == 1 else 3) if slot == 1 else (2 if lv == 1 else 4),
                )
                solver_eff, ui_eff = _decode_spaceship_effect(
                    effect_type, srow.get("parameters", [])
                )

                solver_skills.append(
                    {
                        "skillId": sid,
                        "slot": slot,
                        "level": lv,
                        "unlock": unlock,
                        "roomType": room_type,
                        "effect": solver_eff,
                    }
                )
                clean_desc = re.sub(r"<[^>]*>", "", tr(srow.get("desc", {}))).strip()
                ui_skills.append(
                    {
                        "skillId": sid,
                        "slot": slot,
                        "level": lv,
                        "unlock": unlock,
                        "roomType": room_type,
                        "roomName": ROOM_NAMES.get(room_type, "舱室"),
                        "name": tr(srow.get("name", {})),
                        "icon": (srow.get("icon") or "").strip(),
                        "desc": clean_desc,
                        "effect": ui_eff,
                    }
                )

        if solver_skills:
            solver_ops.append(
                {
                    "id": cid,
                    "name": ident["name"],
                    "skills": solver_skills,
                }
            )

        ui_op: dict[str, Any] = {
            "charId": cid,
            "slug": ident["slug"],
            "name": ident["name"],
            "enName": ident["enName"],
            "portrait": ident["portrait"],
            "rarity": ident["rarity"],
            "profession": ident["profession"],
            "professionName": PROFESSION_NAMES.get(ident["profession"], ""),
            "shipSkills": ui_skills,
        }
        if ident["aliases"]:
            ui_op["aliases"] = ident["aliases"]
        ui_ops.append(ui_op)

    write_json_clean(
        DIJIANG_SOLVER_JSON,
        {"version": TABLE_VERSION, "operators": solver_ops},
    )
    write_json_clean(
        SHIP_JSON,
        {"version": TABLE_VERSION, "operators": ui_ops},
    )
    print(
        f"Synced dijiang data: "
        f"dijiang-solver.json ({DIJIANG_SOLVER_JSON.stat().st_size / 1024:.1f} KB, {len(solver_ops)} schedulable ops), "
        f"ship-data.json ({SHIP_JSON.stat().st_size / 1024:.1f} KB, {len(ui_ops)} ops)"
    )


def sync_weapons_meta() -> None:
    char_tbl = load_table("CharacterTable")
    growth_tbl = load_table("CharGrowthTable")
    wpn_rec = load_table("CharWpnRecommendTable")
    wpn_basic = load_table("WeaponBasicTable")
    item_tbl = load_table("ItemTable")
    zh = load_table("I18nTextTable_CN")
    en = load_table("I18nTextTable_EN")

    tr_zh = make_translator(zh)
    tr_en = make_translator(en)
    identities = build_operator_identities(char_tbl, zh)

    # 1. Per-operator recommended & default weapons + reverse signatureFor / recommendedFor maps
    used_weapons: set[str] = set()
    operator_weapons: dict[str, dict[str, Any]] = {}
    sig_ops_by_wpn: dict[str, list[str]] = {}
    rec_ops_by_wpn: dict[str, list[str]] = {}

    for cid in identities.keys():
        cg = growth_tbl.get(cid, {})
        rec_entry = wpn_rec.get(cid, {})
        rec_ids: list[str] = []
        for k in ("weaponIds1", "weaponIds2", "weaponIds3"):
            for wid in rec_entry.get(k, []) or []:
                if wid in wpn_basic and wid not in rec_ids:
                    rec_ids.append(wid)
                    used_weapons.add(wid)
        def_wpn = cg.get("defaultWeaponId", "")
        if def_wpn in wpn_basic:
            used_weapons.add(def_wpn)
        else:
            def_wpn = ""

        operator_weapons[cid] = {
            "recommended": rec_ids,
            "default": def_wpn,
        }
        for idx, wid in enumerate(rec_ids):
            rec_ops_by_wpn.setdefault(wid, []).append(cid)
            if idx == 0:
                sig_ops_by_wpn.setdefault(wid, []).append(cid)

    # 2. All playable weapons (non-story 4★/5★/6★ + any recommended/default weapon)
    weapons_out: dict[str, dict[str, Any]] = {}
    for wid, w in sorted(wpn_basic.items()):
        rarity = int(w.get("rarity", 3))
        if w.get("isStoryWeapon") and wid not in used_weapons:
            continue
        if rarity < 4 and wid not in used_weapons:
            continue
        it = item_tbl.get(wid, {})
        wname = tr_zh(it.get("name")) or tr_zh(w.get("engName")) or wid
        if not wname or wname == wid:
            continue
        wen_name = tr_en(it.get("name")) or tr_en(w.get("engName")) or wname
        weapons_out[wid] = {
            "id": wid,
            "name": wname,
            "enName": wen_name,
            "rarity": rarity,
            "weaponType": int(w.get("weaponType", 1)),
            "icon": f"/images/weapons/{wid}.png",
            "signatureFor": sig_ops_by_wpn.get(wid, []),
            "recommendedFor": rec_ops_by_wpn.get(wid, []),
        }

    write_json_clean(
        WEAPONS_META_JSON,
        {
            "version": TABLE_VERSION,
            "weapons": weapons_out,
            "operatorWeapons": operator_weapons,
        },
    )
    print(
        f"Synced weapons-meta.json ({WEAPONS_META_JSON.stat().st_size / 1024:.1f} KB) | "
        f"{len(weapons_out)} weapons, {len(operator_weapons)} operator weapon maps"
    )


def run_child(script_name: str) -> None:
    subprocess.run([sys.executable, str(SCRIPTS_DIR / script_name)], check=True)


def run_codegen() -> None:
    subprocess.run(["node", str(SCRIPTS_DIR / "codegen-operators.mjs")], check=True)


def validate_all_artifacts() -> None:
    identities = build_operator_identities()
    expected_op_ids = set(identities.keys())
    assert len(expected_op_ids) == 36, f"Expected 36 canonical operators, got {len(expected_op_ids)}"

    weapons_meta = json.loads(WEAPONS_META_JSON.read_text("utf-8"))
    expected_wpn_ids = set(weapons_meta["weapons"].keys())
    assert len(expected_wpn_ids) == 87, f"Expected 87 weapons in weapons-meta.json, got {len(expected_wpn_ids)}"

    ship = json.loads(SHIP_JSON.read_text("utf-8"))
    dijiang_solver = json.loads(DIJIANG_SOLVER_JSON.read_text("utf-8"))
    planner = json.loads(PLANNER_JSON.read_text("utf-8"))
    essence = json.loads(ESSENCE_JSON.read_text("utf-8"))
    combat_solver = json.loads(COMBAT_SOLVER_JSON.read_text("utf-8"))
    combat_ui = json.loads(COMBAT_UI_JSON.read_text("utf-8"))
    atlas = json.loads(ATLAS_DETAILS_JSON.read_text("utf-8"))

    # Operator ID consistency across all catalogs
    assert set(op["charId"] for op in ship["operators"]) == expected_op_ids
    assert set(planner["operators"].keys()) == expected_op_ids
    assert set(combat_solver["operators"].keys()) == expected_op_ids
    assert set(combat_ui["operators"].keys()) == expected_op_ids
    assert set(atlas["operators"].keys()) == expected_op_ids
    assert set(weapons_meta["operatorWeapons"].keys()) == expected_op_ids

    dijiang_ids = set(op["id"] for op in dijiang_solver["operators"])
    assert dijiang_ids == expected_op_ids - {"chr_9000_endmin"}, (
        f"Unexpected dijiang-solver operator set: diff={dijiang_ids ^ (expected_op_ids - {'chr_9000_endmin'})}"
    )

    # Weapon ID consistency across all catalogs
    assert set(planner["weapons"].keys()) == expected_wpn_ids
    assert set(combat_solver["weapons"].keys()) == expected_wpn_ids
    assert set(combat_ui["weapons"].keys()) == expected_wpn_ids
    assert set(atlas["weapons"].keys()) == expected_wpn_ids
    essence_wpn_ids = set(essence["weapons"].keys())
    assert essence_wpn_ids.issubset(expected_wpn_ids), f"Unknown essence weapons: {essence_wpn_ids - expected_wpn_ids}"

    # Verify all weapon -> operator references are canonical
    for wid, w in weapons_meta["weapons"].items():
        for ref in [*w.get("signatureFor", []), *w.get("recommendedFor", [])]:
            assert ref in expected_op_ids, f"Weapon {wid} references unknown operator {ref!r}"

    # Verify combat-ui.json does NOT contain heavy solver-only fields
    for cid, op in combat_ui["operators"].items():
        assert "baseCurves" not in op, f"combat-ui operator {cid} must not contain baseCurves"
        assert "potentials" not in op, f"combat-ui operator {cid} must not contain potentials"
        assert "talents" not in op, f"combat-ui operator {cid} must not contain talents"
        for sk_name, sk in op["skills"].items():
            assert "subSkills" not in sk, f"combat-ui {cid}.{sk_name} must not contain subSkills"
    for wid, w in combat_ui["weapons"].items():
        assert "baseAtk" not in w, f"combat-ui weapon {wid} must not contain baseAtk"
    for sid, s in combat_ui["suits"].items():
        assert "bb" not in s, f"combat-ui suit {sid} must not contain bb"
    for en in combat_ui["enemies"]:
        assert "hpByLevel" not in en, f"combat-ui enemy {en['id']} must not contain hpByLevel"
    assert "battleConst" not in combat_ui, "combat-ui.json must not contain battleConst"

    # Verify zero U+00B7 in all emitted artifacts
    emitted: list[Path] = [
        SHIP_JSON,
        DIJIANG_SOLVER_JSON,
        WEAPONS_META_JSON,
        PLANNER_JSON,
        ESSENCE_JSON,
        COMBAT_SOLVER_JSON,
        COMBAT_UI_JSON,
        ATLAS_DETAILS_JSON,
    ]
    for path in emitted:
        text = path.read_text("utf-8")
        assert "\u00b7" not in text, f"Forbidden U+00B7 found in {path}"

    print(
        f"Validated all 8 artifacts cleanly: 36 operators, {len(dijiang_ids)} dijiang ops, "
        f"{len(expected_wpn_ids)} weapons ({len(essence_wpn_ids)} essence), 0 missing refs, 0 U+00B7."
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="efkit unified one-pass data sync CLI")
    parser.add_argument(
        "--target",
        choices=("dijiang", "weapons", "planner", "essence", "combat", "all"),
        default="all",
        help="Sync target (default: all)",
    )
    args = parser.parse_args()

    if args.target == "dijiang":
        sync_dijiang_data()
    elif args.target == "weapons":
        sync_weapons_meta()
    elif args.target == "planner":
        sync_weapons_meta()
        run_child("sync-planner-data.py")
    elif args.target == "essence":
        sync_weapons_meta()
        run_child("sync-essence-data.py")
    elif args.target == "combat":
        sync_weapons_meta()
        run_child("sync-combat-data.py")
    elif args.target == "all":
        sync_dijiang_data()
        sync_weapons_meta()
        run_child("sync-planner-data.py")
        run_child("sync-essence-data.py")
        run_child("sync-combat-data.py")
        validate_all_artifacts()
        run_codegen()


if __name__ == "__main__":
    main()
