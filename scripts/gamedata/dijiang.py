"""Export Dijiang solver rules (dijiang-solver.json) and UI metadata (ship-data.json)."""
from __future__ import annotations

import re
from typing import Any

from .akedata import DIJIANG_SOLVER_JSON, SHIP_JSON, AkeDataSource, write_json_clean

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
    source: AkeDataSource,
    skill_id: str,
    effect_type: int,
    params: list[dict[str, Any]],
) -> dict[str, Any] | None:
    if effect_type == 0:
        return {"kind": "mood_recovery_all", "rate": _param_float(params, 0)}
    if effect_type == 1:
        return {"kind": "room_mood_consume_down", "rate": _param_float(params, 0)}
    if effect_type == 3:
        rate = _param_float(params, 0)
        grow_type = _param_int(params, 1)
        if grow_type not in GROW_TYPE_KEY:
            msg = f"Unknown growType {grow_type} in SpaceshipSkillTable ({skill_id})"
            if source.strict:
                raise ValueError(msg)
            source.record_warning(f"{msg}; skipping solver effect")
            return None
        return {"kind": "grow_speed_up", "growType": GROW_TYPE_KEY[grow_type], "rate": rate}
    if effect_type == 4:
        return {"kind": "clue_efficiency_up", "rate": _param_float(params, 0)}
    if effect_type == 6:
        return {
            "kind": "clue_probability_up",
            "clueNo": _param_int(params, 0),
            "tier": _param_int(params, 1),
        }
    if effect_type == 7:
        rate = _param_float(params, 0)
        exp_type = _param_int(params, 1)
        if exp_type not in EXP_TYPE_KEY:
            msg = f"Unknown expType {exp_type} in SpaceshipSkillTable ({skill_id})"
            if source.strict:
                raise ValueError(msg)
            source.record_warning(f"{msg}; skipping solver effect")
            return None
        return {
            "kind": "manufacture_efficiency_up",
            "expType": EXP_TYPE_KEY[exp_type],
            "rate": rate,
        }
    msg = f"Unsupported SpaceshipSkillTable effectType={effect_type} ({skill_id})"
    if source.strict:
        raise ValueError(msg)
    source.record_warning(f"{msg}; skipping solver effect")
    return None


def export_dijiang(source: AkeDataSource) -> None:
    source.prefetch(
        "CharacterTable",
        "CharGrowthTable",
        "CharProfessionTable",
        "SpaceshipCharSkillTable",
        "SpaceshipSkillTable",
        "SpaceshipRoomTypeTable",
        "I18nTextTable_CN",
    )
    growth_tbl = source.table("CharGrowthTable")
    prof_tbl = source.table("CharProfessionTable")
    scst = source.table("SpaceshipCharSkillTable")
    sst = source.table("SpaceshipSkillTable")
    room_tbl = source.table("SpaceshipRoomTypeTable")
    tr = source.tr_zh

    profession_names = {int(row["profession"]): tr(row.get("name")) for row in prof_tbl.values()}
    room_names = {int(row["type"]): tr(row.get("name")) for row in room_tbl.values()}

    solver_ops = []
    ui_ops = []

    for cid, ident in source.identities.items():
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
                effect = _decode_spaceship_effect(
                    source, sid, effect_type, srow.get("parameters", [])
                )

                if effect is not None:
                    solver_skills.append(
                        {
                            "skillId": sid,
                            "unlock": unlock,
                            "roomType": room_type,
                            "effect": effect,
                        }
                    )
                clean_desc = re.sub(r"<[^>]*>", "", tr(srow.get("desc", {}))).strip()
                ui_skill: dict[str, Any] = {
                    "skillId": sid,
                    "slot": slot,
                    "level": lv,
                    "unlock": unlock,
                    "roomType": room_type,
                    "roomName": room_names.get(room_type, "舱室"),
                    "name": tr(srow.get("name", {})),
                    "icon": (srow.get("icon") or "").strip(),
                    "desc": clean_desc,
                }
                if effect is not None:
                    ui_skill["effect"] = effect
                ui_skills.append(ui_skill)

        if solver_skills:
            solver_ops.append({"id": cid, "skills": solver_skills})

        ui_op: dict[str, Any] = {
            "charId": cid,
            "slug": ident["slug"],
            "name": ident["name"],
            "enName": ident["enName"],
            "portrait": ident["portrait"],
            "rarity": ident["rarity"],
            "profession": ident["profession"],
            "professionName": profession_names.get(ident["profession"], ""),
            "obtainSource": ident["obtainSource"],
            "shipSkills": ui_skills,
        }
        if ident["aliases"]:
            ui_op["aliases"] = ident["aliases"]
        ui_ops.append(ui_op)

    write_json_clean(DIJIANG_SOLVER_JSON, {"version": source.version, "operators": solver_ops})
    write_json_clean(SHIP_JSON, {"version": source.version, "operators": ui_ops})
    print(
        f"Synced dijiang data: "
        f"dijiang-solver.json ({DIJIANG_SOLVER_JSON.stat().st_size / 1024:.1f} KB, {len(solver_ops)} schedulable ops), "
        f"ship-data.json ({SHIP_JSON.stat().st_size / 1024:.1f} KB, {len(ui_ops)} ops)"
    )
