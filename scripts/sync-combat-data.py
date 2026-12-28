#!/usr/bin/env python3
"""
Sync official Arknights: Endfield (TableCfg) combat & atlas data into three
non-overlapping consumer artifacts:
  1. crates/combat-solver/data/combat-solver.json  (pure numeric/rule tables embedded in Rust)
  2. src/lib/data/combat-ui.json            (lightweight /combat UI metadata)
  3. src/lib/data/atlas-details.json        (lightweight /operators/[[slug]] Atlas metadata)
"""
import concurrent.futures
import math
import re

from _tablecfg import (
    ATLAS_DETAILS_JSON,
    COMBAT_SOLVER_JSON,
    COMBAT_UI_JSON,
    ITEM_ICON_BASE,
    ROOT,
    TABLE_VERSION,
    build_operator_identities,
    download_png,
    load_table,
    load_weapons_meta,
    make_translator,
    write_json_clean,
)

SKILLS_IMG_DIR = ROOT / "src" / "lib" / "assets" / "images" / "skills"
EQUIPS_IMG_DIR = ROOT / "src" / "lib" / "assets" / "images" / "equips"
ITEMS_IMG_DIR = ROOT / "src" / "lib" / "assets" / "images" / "items"
SKILL_ICON_BASE = "https://data.akedata.wiki/public/images/assets/beyond/dynamicassets/gameplay/ui/sprites/skillicon"
EQUIP_ICON_BASES = (
    "https://data.akedata.wiki/public/images/assets/beyond/dynamicassets/gameplay/ui/sprites/itemicon",
    ITEM_ICON_BASE,
)
EQUIP_PART_ICON_BASES = (
    "https://data.akedata.wiki/public/images/assets/beyond/dynamicassets/gameplay/ui/sprites/equip",
    "https://raw.githubusercontent.com/555me/EndfieldAssets/main/assets/beyond/dynamicassets/gameplay/ui/sprites/equip",
)


def download_skill_png(icon_id: str) -> bool:
    return download_png(
        icon_id, SKILLS_IMG_DIR / f"{icon_id}.png", (SKILL_ICON_BASE,), user_agent="efkit-combat-sync"
    )


def download_equip_png(icon_id: str) -> bool:
    return download_png(
        icon_id, EQUIPS_IMG_DIR / f"{icon_id}.png", EQUIP_ICON_BASES, user_agent="efkit-combat-sync"
    )


def download_equip_part_png(icon_id: str) -> bool:
    return download_png(
        icon_id,
        EQUIPS_IMG_DIR / f"{icon_id}.png",
        EQUIP_PART_ICON_BASES,
        user_agent="efkit-combat-sync",
    )


def download_item_png(icon_id: str) -> bool:
    return download_png(
        icon_id, ITEMS_IMG_DIR / f"{icon_id}.png", EQUIP_ICON_BASES, user_agent="efkit-combat-sync"
    )


POTION_OFFENSIVE_BUFFS = {
    "buff_common_atk_buff_potion_1": "atkPct",
    "buff_common_atk_buff_potion_2": "flatAtk",
    "buff_common_dmg_up_potion_1": "allDmgBonus",
    "buff_common_phydmg_up_potion_1": "physDmgBonus",
    "buff_common_ctr_buff_potion_1": "critRate",
    "buff_common_usprt_buff_potion_1": "ultChargeEff",
    "buff_common_cdr_buff_potion_1": "comboCdMult",
    "buff_common_mainattri_up_potion_1": "allAttrs",
}
POTION_CATEGORY_ORDER = ("atk", "dmg", "crit", "charge", "cdr", "attrs")


def potion_category(stats: dict[str, float]) -> str:
    if stats["comboCdMult"] < 1.0:
        return "cdr"
    if stats["ultChargeEff"] > 0:
        return "charge"
    if stats["allAttrs"] > 0:
        return "attrs"
    if stats["allDmgBonus"] > 0 or stats["physDmgBonus"] > 0:
        if stats["atkPct"] > 0 and stats["allDmgBonus"] == stats["atkPct"]:
            return "atk"
        return "dmg"
    if stats["atkPct"] > 0 or stats["flatAtk"] > 0:
        return "atk"
    return "crit"


def compile_consumables(equip_items, use_items, items, tr):
    def buff_value(buff):
        return next(float(bb["value"]) for bb in buff["blackboard"] if bb["key"] == "value")

    def item_ui(item_id):
        item = items[item_id]
        return {
            "id": item_id,
            "name": tr(item["name"]),
            "rarity": int(item["rarity"]),
            "icon": f"/images/items/{item['iconId']}.png",
        }

    tactical = []
    for er in equip_items.values():
        if er.get("condType") != 1:
            continue
        item_id = er["itemId"]
        ur = use_items[item_id]
        act = ur["useActions"][0]
        mechanics = {
            "id": item_id,
            "thresholdRatio": float(er["condParams"][0]),
            "energyRatio": round(buff_value(act["buffBBData"]), 6),
            "isTeam": ur.get("targetNumType") == 1 or act.get("useType") == 3,
            "charges": int(er.get("levelUpChargeCount") or er.get("chargeCount") or 3),
            "castTimeMs": int(round(float(er.get("castTime", 2.0)) * 1000)),
            "cooldownMs": int(round(float(er.get("cooldown", 3.0)) * 1000)),
            "recoverTimeMs": int(round(float(er.get("recoverTime", 60.0)) * 1000)),
            "recoverUpperCount": int(
                er.get("levelUpRecoverUpperCount") or er.get("recoverUpperCount") or 1
            ),
        }
        ui = {
            **item_ui(item_id),
            "thresholdRatio": mechanics["thresholdRatio"],
            "energyRatio": mechanics["energyRatio"],
            "isTeam": mechanics["isTeam"],
            "charges": mechanics["charges"],
            "castTimeSec": mechanics["castTimeMs"] / 1000,
            "cooldownSec": mechanics["cooldownMs"] / 1000,
            "recoverTimeSec": mechanics["recoverTimeMs"] / 1000,
        }
        tactical.append((mechanics, ui))
    tactical.sort(key=lambda pair: (
        pair[1]["isTeam"], -pair[1]["energyRatio"], -pair[1]["rarity"], pair[1]["id"]
    ))

    potions = []
    for ur in use_items.values():
        if not ur.get("isPersistentBuff"):
            continue
        stats = dict.fromkeys(POTION_OFFENSIVE_BUFFS.values(), 0.0)
        stats.update(comboCdMult=1.0, defPct=0.0)
        for act in ur["useActions"]:
            buff = act["buffBBData"]
            buff_id = buff["buffId"]
            field = POTION_OFFENSIVE_BUFFS.get(buff_id)
            if buff_id == "buff_common_def_buff_potion_3":
                field = "defPct"
            if field is None:
                continue
            value = buff_value(buff)
            if field == "comboCdMult":
                stats[field] *= value
            else:
                stats[field] += value
        if not any(
            stats[field] != (1.0 if field == "comboCdMult" else 0.0)
            for field in POTION_OFFENSIVE_BUFFS.values()
        ):
            continue
        item_id = ur["itemId"]
        stats = {field: round(value, 6) for field, value in stats.items()}
        potions.append((
            {"id": item_id, **stats},
            {
                **item_ui(item_id),
                "category": potion_category(stats),
                "durationSec": float(ur["duration"]),
                **stats,
            },
        ))
    potions.sort(key=lambda pair: (
        POTION_CATEGORY_ORDER.index(pair[1]["category"]), -pair[1]["rarity"], pair[1]["id"]
    ))
    return tactical, potions


ATTR_TYPE_KEY = {
    39: "str",
    40: "agi",
    41: "wisd",
    42: "will",
}

POTENTIAL_ATTR_KEY = {
    1: "MaxHp",
    3: "Def",
    9: "CriticalRate",
    17: "NormalAttackDamageIncrease",
    29: "HealOutputIncrease",
    32: "NormalSkillDamageIncrease",
    39: "Str",
    40: "Agi",
    41: "Wisd",
    42: "Will",
    50: "PhysicalDamageIncrease",
    51: "FireDamageIncrease",
    52: "PulseDamageIncrease",
    53: "CrystDamageIncrease",
    54: "NaturalDamageIncrease",
    87: "PhysicalAndSpellInflictionEnhance",
}


def clean_rich_text(text: str) -> str:
    if not text:
        return ""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"<image=[^>]+>", "", text)
    text = re.sub(r"<action=[^>]+>", "", text)
    text = re.sub(r"<[^>]+>", "", text)
    return re.sub(r"\n{3,}", "\n\n", text).strip()


def extract_tags(text: str) -> list[str]:
    if not text:
        return []
    seen = []
    for tag in re.findall(r"<#ba\.([a-zA-Z0-9_]+)>", text):
        if tag not in seen:
            seen.append(tag)
    return seen


def bb_to_dict(bb_list) -> dict[str, float]:
    out = {}
    for item in bb_list or []:
        key = (item.get("key") or "").strip()
        if not key:
            continue
        val = item.get("value")
        if isinstance(val, (int, float)):
            out[key] = round(float(val), 5)
    return out


_BB_TOKEN_RE = re.compile(r"\s*(?:(\d+(?:\.\d+)?)|([A-Za-z_][A-Za-z0-9_]*)|([+\-*/()]))")


def eval_bb_expr(expr: str, bb: dict[str, float]) -> float | None:
    s = expr.strip()
    if not s:
        return None
    tokens: list[tuple[str, str]] = []
    pos = 0
    while pos < len(s):
        m = _BB_TOKEN_RE.match(s, pos)
        if not m:
            return None
        if m.group(1) is not None:
            tokens.append(("NUM", m.group(1)))
        elif m.group(2) is not None:
            tokens.append(("ID", m.group(2)))
        else:
            tokens.append(("OP", m.group(3)))
        pos = m.end()

    bb_ci = {k.lower(): v for k, v in bb.items()}
    idx = 0

    def parse_add() -> float | None:
        nonlocal idx
        val = parse_mul()
        if val is None:
            return None
        while idx < len(tokens) and tokens[idx][0] == "OP" and tokens[idx][1] in ("+", "-"):
            op = tokens[idx][1]
            idx += 1
            rhs = parse_mul()
            if rhs is None:
                return None
            val = val + rhs if op == "+" else val - rhs
        return val

    def parse_mul() -> float | None:
        nonlocal idx
        val = parse_unary()
        if val is None:
            return None
        while idx < len(tokens) and tokens[idx][0] == "OP" and tokens[idx][1] in ("*", "/"):
            op = tokens[idx][1]
            idx += 1
            rhs = parse_unary()
            if rhs is None:
                return None
            if op == "*":
                val *= rhs
            else:
                if abs(rhs) < 1e-12:
                    return None
                val /= rhs
        return val

    def parse_unary() -> float | None:
        nonlocal idx
        if idx < len(tokens) and tokens[idx] == ("OP", "-"):
            idx += 1
            inner = parse_unary()
            return -inner if inner is not None else None
        if idx < len(tokens) and tokens[idx] == ("OP", "+"):
            idx += 1
            return parse_unary()
        return parse_primary()

    def parse_primary() -> float | None:
        nonlocal idx
        if idx >= len(tokens):
            return None
        kind, tok = tokens[idx]
        if kind == "NUM":
            idx += 1
            return float(tok)
        if kind == "ID":
            idx += 1
            if tok in bb:
                return bb[tok]
            return bb_ci.get(tok.lower())
        if kind == "OP" and tok == "(":
            idx += 1
            inner = parse_add()
            if inner is None or idx >= len(tokens) or tokens[idx] != ("OP", ")"):
                return None
            idx += 1
            return inner
        return None

    res = parse_add()
    return res if idx == len(tokens) else None


def interpolate_desc(raw_desc: str, bb: dict[str, float]) -> str:
    txt = clean_rich_text(raw_desc)
    if not txt or not bb:
        return txt

    def repl(match: re.Match) -> str:
        expr = match.group(1)
        parts = expr.split(":")
        key_expr = parts[0].strip()
        fmt = parts[1].strip() if len(parts) > 1 else ""
        val = eval_bb_expr(key_expr, bb)
        if val is None:
            return match.group(0)
        if "%" in fmt:
            digits = 2 if ".00%" in fmt else 1 if ".0%" in fmt else 0
            return f"{val * 100:.{digits}f}%"
        if ".0" in fmt:
            return f"{val:.1f}"
        if abs(val - round(val)) < 1e-4:
            return str(int(round(val)))
        return f"{val:.2f}"

    return re.sub(r"\{([^{}]+)\}", repl, txt)


def rust_round_nonneg(val: float) -> int:
    """Match Rust f64::round() (half away from zero) for non-negative base stats."""
    return int(math.floor(val + 0.5))


def compute_milestone_stats(
    curves: dict[str, list[float]],
    attr_bonuses: list[int],
    main_attr: str,
    level: int,
    elite: int,
) -> dict[str, int]:
    """Match Rust crates/combat-solver/src/build/panel/stats.rs SlotPreGearBase::from_slot."""
    idx = max(0, min(89, level - 1))
    main_bonus = sum(attr_bonuses[: max(0, min(4, elite))])
    attrs = {
        "str": curves["str"][idx],
        "agi": curves["agi"][idx],
        "wisd": curves["wisd"][idx],
        "will": curves["will"][idx],
    }
    attrs[main_attr] += main_bonus
    return {
        "hp": rust_round_nonneg(curves["hp"][idx]),
        "atk": rust_round_nonneg(curves["atk"][idx]),
        "str": math.floor(attrs["str"]),
        "agi": math.floor(attrs["agi"]),
        "wisd": math.floor(attrs["wisd"]),
        "will": math.floor(attrs["will"]),
    }


def main():
    zh = load_table("I18nTextTable_CN")
    battle_const = load_table("BattleConst")
    global_const = load_table("GlobalConst")
    char_tbl = load_table("CharacterTable")
    growth_tbl = load_table("CharGrowthTable")
    cpt_tbl = load_table("CharacterPotentialTable")
    spt = load_table("SkillPatchTable")
    pte = load_table("PotentialTalentEffectTable")
    wpn_basic = load_table("WeaponBasicTable")
    wpn_curve = load_table("WeaponUpgradeTemplateTable")
    equip_tbl = load_table("EquipTable")
    suit_tbl = load_table("EquipSuitTable")
    item_tbl = load_table("ItemTable")
    equip_item_tbl = load_table("EquipItemTable")
    use_item_tbl = load_table("UseItemTable")
    enemy_attr = load_table("EnemyAttributeTemplateTable")

    weapons_meta = load_weapons_meta()
    weapons_meta_map = weapons_meta["weapons"]
    op_weapons_meta = weapons_meta["operatorWeapons"]

    tr = make_translator(zh)
    identities = build_operator_identities(char_tbl, zh)
    tactical_items, prebattle_potions = compile_consumables(
        equip_item_tbl, use_item_tbl, item_tbl, tr
    )
    item_icon_ids = {
        item_tbl[ui["id"]]["iconId"]
        for _, ui in tactical_items + prebattle_potions
    }

    # 1. Operators (all 36 canonical operators)
    solver_operators = {}
    ui_operators = {}
    atlas_operators = {}
    skill_icon_ids: set[str] = {"icon_attackskillbig_down"}

    for cid, ident in identities.items():
        crow = char_tbl[cid]
        grow = growth_tbl[cid]
        wpn_prefs = op_weapons_meta.get(cid, {})
        rec_weapons = wpn_prefs.get("recommended", [])
        def_weapon = wpn_prefs.get("default", "")

        skill_slot_by_id: dict[str, str] = {}
        for gv in grow.get("skillGroupMap", {}).values():
            gtype = int(gv.get("skillGroupType", -1))
            slot_key = {0: "attack", 1: "battle", 2: "ultimate", 3: "combo"}.get(gtype)
            if slot_key:
                for sid in gv.get("skillIdList", []):
                    skill_slot_by_id[sid.lower()] = slot_key

        # Build Lv.1..90 stat arrays
        by_lv = {}
        for entry in crow.get("attributes", []):
            amap = {
                a["attrType"]: float(a["attrValue"])
                for a in entry.get("Attribute", {}).get("attrs", [])
            }
            lv = int(round(amap.get(0, 0)))
            if 1 <= lv <= 90 and lv not in by_lv:
                by_lv[lv] = amap

        atk_arr, hp_arr, str_arr, agi_arr, wisd_arr, will_arr = [], [], [], [], [], []
        last_map = by_lv.get(1, {})
        for lv in range(1, 91):
            m = by_lv.get(lv, last_map)
            last_map = m
            hp_arr.append(int(round(m.get(1, 500))))
            atk_arr.append(round(m.get(2, 30), 2))
            str_arr.append(round(m.get(39, 10), 2))
            agi_arr.append(round(m.get(40, 10), 2))
            wisd_arr.append(round(m.get(41, 10), 2))
            will_arr.append(round(m.get(42, 10), 2))

        base_curves = {
            "atk": atk_arr,
            "hp": hp_arr,
            "str": str_arr,
            "agi": agi_arr,
            "wisd": wisd_arr,
            "will": will_arr,
        }

        # Attribute nodes (+MainStat by breakStage 1..4) & Talents
        attr_bonuses = [0, 0, 0, 0]
        solver_talents_by_slot: dict[int, list[dict]] = {}
        atlas_talents_by_slot: dict[int, list[dict]] = {}
        for node in grow.get("talentNodeMap", {}).values():
            nt = node.get("nodeType")
            if nt == 3:
                ainfo = node.get("attributeNodeInfo", {})
                bs = int(ainfo.get("breakStage", 0))
                if 1 <= bs <= 4:
                    for mod in ainfo.get("attributeModifiers", []):
                        attr_bonuses[bs - 1] += int(round(mod.get("attrValue", 0)))
            elif nt == 4:
                pinfo = node.get("passiveSkillNodeInfo", {})
                t_idx = int(pinfo.get("index", 0))
                t_lv = int(pinfo.get("level", 1))
                t_bs = int(pinfo.get("breakStage", 0))
                te_id = pinfo.get("talentEffectId", "")
                te_row = pte.get(te_id, {})
                t_desc_raw = tr(te_row.get("desc", {}))
                t_bb = {}
                for dl in te_row.get("dataList", []):
                    t_bb.update(bb_to_dict(dl.get("attachBuff", {}).get("blackboard")))
                    t_bb.update(bb_to_dict(dl.get("attachSkill", {}).get("blackboard")))
                    smod = dl.get("skillBbModifier") or {}
                    if smod.get("bbKey") and isinstance(smod.get("floatValue"), (int, float)):
                        t_bb[smod["bbKey"]] = round(float(smod["floatValue"]), 5)
                    pmod = dl.get("skillParamModifier") or {}
                    if pmod.get("paramType") and isinstance(pmod.get("paramValue"), (int, float)):
                        t_bb[f"param_{pmod['paramType']}"] = round(float(pmod["paramValue"]), 5)
                solver_talents_by_slot.setdefault(t_idx, []).append(
                    {
                        "level": t_lv,
                        "breakStage": t_bs,
                        "bb": t_bb,
                    }
                )
                atlas_talents_by_slot.setdefault(t_idx, []).append(
                    {
                        "name": tr(pinfo.get("name", {})),
                        "level": t_lv,
                        "breakStage": t_bs,
                        "desc": interpolate_desc(t_desc_raw, t_bb),
                    }
                )

        solver_talents = [
            sorted(solver_talents_by_slot[idx], key=lambda x: x["level"])
            for idx in sorted(solver_talents_by_slot.keys())
        ]
        atlas_talents = [
            sorted(atlas_talents_by_slot[idx], key=lambda x: x["level"])
            for idx in sorted(atlas_talents_by_slot.keys())
        ]

        # 4 Combat Skill Groups
        solver_skills = {}
        ui_skills = {}
        atlas_skills = {}

        for gk, gv in grow.get("skillGroupMap", {}).items():
            gtype = int(gv.get("skillGroupType", -1))
            slot_key = {0: "attack", 1: "battle", 2: "ultimate", 3: "combo"}.get(gtype)
            if not slot_key:
                continue

            raw_desc = tr(gv.get("desc"))
            dual_forms_raw = None
            if not raw_desc and tr(gv.get("conditionPostDesc1")):
                c1_name = tr(gv.get("conditionName1"))
                c1_desc = tr(gv.get("conditionPostDesc1"))
                c2_name = tr(gv.get("conditionName2"))
                c2_desc = tr(gv.get("conditionPostDesc2"))
                raw_desc = f"【{c1_name}】{c1_desc}\n【{c2_name}】{c2_desc}"
                dual_forms_raw = (
                    (c1_name, c1_desc),
                    (c2_name, c2_desc),
                )

            sids = gv.get("skillIdList", [])
            if cid == "chr_9000_endmin":
                sids = [s for s in sids if not s.startswith("chr_0003_endminf_")]

            solver_subs = []
            atlas_subs = []
            ui_sub_icons = []
            primary_sp_cost = 0
            primary_ult_cost = 0
            primary_cd = 0.0
            merged_bb_max = {}
            group_icon_id = (gv.get("icon") or "").strip()
            if group_icon_id:
                skill_icon_ids.add(group_icon_id)

            for s_idx, sid in enumerate(sids):
                bundles = spt.get(sid, {}).get("SkillPatchDataBundle", [])
                if not bundles:
                    continue
                b_first = bundles[0]
                b_last = bundles[-1]
                sub_icon_id = (b_first.get("iconId") or "").strip()
                if len(sub_icon_id) <= 3:
                    sub_icon_id = ""
                if sub_icon_id:
                    skill_icon_ids.add(sub_icon_id)
                    if not group_icon_id:
                        group_icon_id = sub_icon_id
                ctype = int(b_first.get("costType", 0))
                cval = float(b_first.get("costValue", 0.0))
                cd_first = float(b_first.get("coolDown", 0.0))
                cd_last = float(b_last.get("coolDown", 0.0))
                if s_idx == 0:
                    if ctype == 1 and cval > 0:
                        primary_sp_cost = int(round(cval))
                    elif ctype == 0 and cval > 0:
                        primary_ult_cost = int(round(cval))
                    primary_cd = round(cd_last or cd_first, 2)

                lv_bbs = []
                lv_cds = []
                sub_desc_by_lbl: dict[str, list[str]] = {}
                sub_desc_order: list[str] = []
                for lv_i in range(12):
                    b_lv = bundles[min(lv_i, len(bundles) - 1)]
                    d_lv = bb_to_dict(b_lv.get("blackboard"))
                    lv_bbs.append(d_lv)
                    lv_cds.append(round(float(b_lv.get("coolDown", 0.0)), 2))
                    for sd_item in b_lv.get("subDescDataList") or []:
                        sd_lbl = clean_rich_text(tr(sd_item.get("name", {})))
                        if not sd_lbl:
                            continue
                        if sd_lbl not in sub_desc_by_lbl:
                            sub_desc_by_lbl[sd_lbl] = [""] * 12
                            sub_desc_order.append(sd_lbl)
                        sub_desc_by_lbl[sd_lbl][lv_i] = clean_rich_text(
                            str(sd_item.get("desc") or "")
                        )
                merged_bb_max.update(lv_bbs[-1])
                short_sid = sid.replace(f"{cid}_", "").replace("chr_0002_endminm_", "")
                sub_descs = []
                for sd_lbl in sub_desc_order:
                    sd_vals = sub_desc_by_lbl[sd_lbl]
                    if all(v == sd_vals[0] for v in sd_vals):
                        sub_descs.append({"label": sd_lbl, "values": [sd_vals[0]]})
                    else:
                        sub_descs.append({"label": sd_lbl, "values": sd_vals})

                solver_subs.append(
                    {
                        "id": short_sid,
                        "cds": lv_cds if any(x != lv_cds[0] for x in lv_cds) else [lv_cds[0]],
                        "levels": lv_bbs,
                    }
                )
                if sub_descs:
                    atlas_subs.append({"id": short_sid, "subDescs": sub_descs})
                if sub_icon_id and sub_icon_id != group_icon_id and slot_key in ("battle", "ultimate"):
                    ui_sub_icons.append(
                        {
                            "index": len(solver_subs) - 1,
                            "id": short_sid,
                            "icon": f"/images/skills/{sub_icon_id}.png",
                        }
                    )

            interp_full_desc = interpolate_desc(raw_desc, merged_bb_max)
            combo_trigger_hint = (
                interp_full_desc.split("\n")[0].strip()
                if slot_key == "combo" and interp_full_desc
                else ""
            )

            ui_dual_forms = None
            atlas_dual_forms = None
            if dual_forms_raw:
                ui_dual_forms = []
                atlas_dual_forms = []
                for c_nm, c_d in dual_forms_raw:
                    c_interp = interpolate_desc(c_d, merged_bb_max)
                    c_first = c_interp.split("\n")[0].strip() if c_interp else ""
                    ui_df: dict = {"name": c_nm}
                    if slot_key == "combo" and "发动" in c_first:
                        ui_df["triggerHint"] = c_first
                    ui_dual_forms.append(ui_df)
                    atlas_dual_forms.append({"name": c_nm, "desc": c_interp})

            sk_name = tr(gv.get("name"))
            sk_icon = f"/images/skills/{group_icon_id}.png" if group_icon_id else ""
            sk_tags = extract_tags(raw_desc)

            solver_skills[slot_key] = {
                "name": sk_name,
                "dealsPhys": "<@ba.pd>" in raw_desc,
                "spCost": primary_sp_cost,
                "ultCost": primary_ult_cost,
                "cd": primary_cd,
                "subSkills": solver_subs,
            }

            ui_sk: dict = {
                "name": sk_name,
                "icon": sk_icon,
            }
            if slot_key == "battle" and sk_tags:
                ui_sk["tags"] = sk_tags
            if slot_key == "battle" and primary_sp_cost > 0:
                ui_sk["spCost"] = primary_sp_cost
            if combo_trigger_hint:
                ui_sk["triggerHint"] = combo_trigger_hint
            if ui_dual_forms:
                ui_sk["dualForms"] = ui_dual_forms
            if ui_sub_icons:
                ui_sk["subIcons"] = ui_sub_icons
            ui_skills[slot_key] = ui_sk

            atlas_sk: dict = {
                "name": sk_name,
                "icon": sk_icon,
                "desc": interp_full_desc,
                "spCost": primary_sp_cost,
                "ultCost": primary_ult_cost,
                "cd": primary_cd,
                "subSkills": atlas_subs,
            }
            if combo_trigger_hint:
                atlas_sk["triggerHint"] = combo_trigger_hint
            if atlas_dual_forms:
                atlas_sk["dualForms"] = atlas_dual_forms
            atlas_skills[slot_key] = atlas_sk

        # Potentials P1..P5
        solver_potentials = []
        atlas_potentials = []
        cpt_row = cpt_tbl.get(cid, {})
        for p_bundle in sorted(
            cpt_row.get("potentialUnlockBundle", []),
            key=lambda x: int(x.get("level", 0)),
        ):
            p_lv = int(p_bundle.get("level", 0))
            if not (1 <= p_lv <= 5):
                continue
            pe_id = p_bundle.get("potentialEffectId", "")
            pe_row = pte.get(pe_id, {})
            p_desc_raw = tr(pe_row.get("desc", {}))
            p_interp_bb = {}
            attr_mods = []
            bb_mods = []
            ult_cost_mult = 1.0
            combo_cd_delta = 0.0

            for dl in pe_row.get("dataList", []):
                p_interp_bb.update(bb_to_dict(dl.get("attachBuff", {}).get("blackboard")))
                p_interp_bb.update(bb_to_dict(dl.get("attachSkill", {}).get("blackboard")))
                am = dl.get("attrModifier") or {}
                at = int(am.get("attrType", 0))
                av = float(am.get("attrValue", 0.0))
                if at and abs(av) > 1e-6:
                    akey = POTENTIAL_ATTR_KEY.get(at)
                    if akey:
                        attr_mods.append({"attr": akey, "value": round(av, 5)})
                        p_interp_bb[akey] = round(av, 5)

                pm = dl.get("skillParamModifier") or {}
                pt = int(pm.get("paramType", 0))
                pm_type = int(pm.get("modifyType", 0))
                pv = float(pm.get("paramValue", 0.0))
                if pt == 1 and pm_type == 2 and pv > 0:
                    ult_cost_mult = round(pv, 4)
                    p_interp_bb["costvalue"] = round(pv, 4)
                    p_interp_bb["costValue"] = round(pv, 4)
                elif pt == 2 and pm_type == 1 and abs(pv) > 1e-6:
                    combo_cd_delta = round(pv, 2)
                    p_interp_bb["coolDown"] = round(pv, 2)

                sm = dl.get("skillBbModifier") or {}
                bkey = (sm.get("bbKey") or "").strip()
                mtype = int(sm.get("modifyType", 0))
                fval = float(sm.get("floatValue", 0.0))
                sk_id = (sm.get("skillId") or "").lower()
                if bkey and mtype in (1, 2, 3):
                    p_interp_bb[bkey] = round(fval, 5)
                    slot_target = skill_slot_by_id.get(sk_id)
                    if slot_target is not None:
                        op_kind = "add" if mtype == 1 else "mul" if mtype == 2 else "set"
                        mod_item = {
                            "slot": slot_target,
                            "key": bkey,
                            "op": op_kind,
                            "value": round(fval, 5),
                        }
                        if mod_item not in bb_mods:
                            bb_mods.append(mod_item)

            p_name = tr(p_bundle.get("name", {}))
            extra_flags = {
                **({"ultCostMult": ult_cost_mult} if abs(ult_cost_mult - 1.0) > 1e-4 else {}),
                **({"comboCdDelta": combo_cd_delta} if abs(combo_cd_delta) > 1e-4 else {}),
            }
            solver_potentials.append(
                {
                    "level": p_lv,
                    "name": p_name,
                    "attrMods": attr_mods,
                    **extra_flags,
                    **({"bbMods": bb_mods} if bb_mods else {}),
                }
            )
            atlas_potentials.append(
                {
                    "level": p_lv,
                    "name": p_name,
                    "desc": interpolate_desc(p_desc_raw, p_interp_bb),
                    **extra_flags,
                }
            )

        main_attr = ATTR_TYPE_KEY.get(int(crow.get("mainAttrType", 39)), "str")
        sub_attr = ATTR_TYPE_KEY.get(int(crow.get("subAttrType", 40)), "agi")

        solver_operators[cid] = {
            "id": cid,
            "slug": ident["slug"],
            "name": ident["name"],
            "rarity": ident["rarity"],
            "element": ident["element"],
            "profession": ident["profession"],
            "weaponType": ident["weaponType"],
            "mainAttr": main_attr,
            "subAttr": sub_attr,
            "recommendedWeapons": rec_weapons,
            "defaultWeaponId": def_weapon,
            "attrNodeBonuses": attr_bonuses,
            "baseCurves": base_curves,
            "skills": solver_skills,
            "talents": solver_talents,
            "potentials": solver_potentials,
        }

        ui_operators[cid] = {
            "element": ident["element"],
            "mainAttr": main_attr,
            "subAttr": sub_attr,
            "weaponType": ident["weaponType"],
            "rarity": ident["rarity"],
            "recommendedWeapons": rec_weapons,
            "defaultWeaponId": def_weapon,
            "skills": ui_skills,
        }

        atlas_operators[cid] = {
            "mainAttr": main_attr,
            "subAttr": sub_attr,
            "milestones": {
                "lv1E0": compute_milestone_stats(base_curves, attr_bonuses, main_attr, 1, 0),
                "lv80E3": compute_milestone_stats(base_curves, attr_bonuses, main_attr, 80, 3),
                "lv90E4": compute_milestone_stats(base_curves, attr_bonuses, main_attr, 90, 4),
            },
            "skills": atlas_skills,
            "talents": atlas_talents,
            "potentials": atlas_potentials,
        }

    # 2. Weapons (all 87 weapons in weapons-meta.json)
    solver_weapons = {}
    ui_weapons = {}
    atlas_weapons = {}

    for wid in sorted(weapons_meta_map.keys()):
        w_meta = weapons_meta_map[wid]
        wb = wpn_basic.get(wid)
        if not wb:
            continue
        curve_rows = wpn_curve.get(wb["levelTemplateId"], {}).get("list", [])
        atk_by_lv = [int(r["baseAtk"]) for r in curve_rows[:90]]
        while len(atk_by_lv) < 90:
            atk_by_lv.append(atk_by_lv[-1] if atk_by_lv else 40)

        solver_w_skills = []
        ui_w_skills = []
        atlas_w_skills_at_base = []
        for sk_id in wb.get("weaponSkillList", []):
            bundles = spt.get(sk_id, {}).get("SkillPatchDataBundle", [])
            if not bundles:
                continue
            b0 = bundles[0]
            b_max = bundles[-1]
            ranks = [bb_to_dict(b.get("blackboard")) for b in bundles]
            sk_name = tr(b_max.get("skillName") or b0.get("skillName"))
            raw_d = tr(b_max.get("description") or b0.get("description"))
            clean_raw_d = clean_rich_text(raw_d)

            solver_w_skills.append(
                {
                    "id": sk_id,
                    "name": sk_name,
                    "ranks": ranks,
                }
            )
            ui_w_skills.append(
                {
                    "id": sk_id,
                    "name": sk_name,
                    "rawDesc": clean_raw_d,
                    "ranks": ranks,
                }
            )
            atlas_w_skills_at_base.append(
                {
                    "name": sk_name,
                    "desc": interpolate_desc(raw_d, ranks[0] if ranks else {}),
                }
            )

        solver_weapons[wid] = {
            "id": wid,
            "name": w_meta["name"],
            "rarity": w_meta["rarity"],
            "weaponType": w_meta["weaponType"],
            "baseAtk": atk_by_lv,
            "skills": solver_w_skills,
        }
        ui_weapons[wid] = {
            "skills": ui_w_skills,
        }
        atlas_weapons[wid] = {
            "atkAt90": atk_by_lv[89],
            "skillsAtBase": atlas_w_skills_at_base,
        }

    # 3. Equipment 3-Piece Suits & T4 Gold Equipment Items
    solver_suits = {}
    ui_suits = {}
    for sid, srow in suit_tbl.items():
        lst = srow.get("list", [])
        if not lst:
            continue
        e0 = lst[0]
        sk_id = e0["skillID"]
        bundles = spt.get(sk_id, {}).get("SkillPatchDataBundle", [])
        b0 = bundles[0] if bundles else {}
        bb = bb_to_dict(b0.get("blackboard"))
        raw_d = tr(b0.get("description"))
        sname = tr(e0.get("suitName"))
        ecount = int(e0.get("equipCnt", 3))
        solver_suits[sid] = {
            "id": sid,
            "name": sname,
            "equipCount": ecount,
            "bb": bb,
        }
        ui_suits[sid] = {
            "id": sid,
            "name": sname,
            "equipCount": ecount,
            "desc": interpolate_desc(raw_d, bb),
        }

    solver_t4_equips = []
    ui_t4_equips = []
    equip_icon_ids: set[str] = set()
    suit_repr_icon: dict[str, tuple[int, str]] = {}
    for eid, erow in sorted(equip_tbl.items()):
        if "_t4_" not in eid:
            continue
        irow = item_tbl.get(eid, {})
        nm = tr(irow.get("name", {}))
        if not nm:
            continue
        part = int(erow.get("partType", 0))  # 0=护甲, 1=护手, 2=配件
        suit_id = erow.get("suitID", "")
        base_mod = erow.get("displayBaseAttrModifier") or {}
        base_def = (
            int(round(float(base_mod.get("attrValue", 0.0))))
            if int(base_mod.get("attrType", 0)) == 3
            else 0
        )
        icon_id = (irow.get("iconId") or eid).strip()
        icon_path = f"/images/equips/{icon_id}.png" if icon_id else ""
        if icon_id:
            equip_icon_ids.add(icon_id)
        mods = []
        for m in erow.get("displayAttrModifiers", []):
            p_attr = m.get("packAttrType", "")
            base_v = round(float(m.get("attrValue", 0.0)), 4)
            enh = [round(float(x), 4) for x in m.get("enhancedAttrValues", [])]
            vals = [base_v] + (enh[:3] if len(enh) >= 3 else [base_v, base_v, base_v])
            if p_attr and base_v != 0:
                mods.append({"attr": p_attr, "values": vals})
        if mods:
            if suit_id and icon_path:
                prev = suit_repr_icon.get(suit_id)
                if prev is None or part < prev[0]:
                    suit_repr_icon[suit_id] = (part, icon_path)
            solver_t4_equips.append(
                {
                    "id": eid,
                    "name": nm,
                    "part": part,
                    "suitId": suit_id,
                    "baseDef": base_def,
                    "mods": mods,
                }
            )
            ui_t4_equips.append(
                {
                    "id": eid,
                    "name": nm,
                    "icon": icon_path,
                    "part": part,
                    "suitId": suit_id,
                    "baseDef": base_def,
                    "mods": mods,
                }
            )

    for sid, sdata in ui_suits.items():
        if sid in suit_repr_icon:
            sdata["icon"] = suit_repr_icon[sid][1]
        else:
            first_eq = next(
                (
                    (item_tbl.get(x, {}).get("iconId") or "").strip()
                    for x in suit_tbl.get(sid, {}).get("equipList", [])
                    if (item_tbl.get(x, {}).get("iconId") or "").strip()
                ),
                "",
            )
            sdata["icon"] = f"/images/equips/{first_eq}.png" if first_eq else ""
            if first_eq:
                equip_icon_ids.add(first_eq)

    # 4. Benchmark Targets & Official Bosses/Elites
    target_specs = [
        ("eny_0051_rodin", "“碾骨之拳”罗丹", "boss"),
        ("eny_0125_fdcentur", "阿莱克琉斯，千夫长", "boss"),
        ("eny_0045_agtrinit", "三位一体", "boss"),
        ("eny_0052_palesent", "白垩界卫", "boss"),
        ("eny_0081_ruanyi", "阮一", "boss"),
        ("eny_0079_nefarp2", "聂菲斯，“征服者”", "boss"),
        ("eny_0134_jsspsi", "祀", "boss"),
        ("eny_0124_kltdcap", "蚀影应龙队长（电磁35抗）", "elite"),
        ("eny_0160_mushro", "碾菇破城者（灼热-20弱点 / 自然35抗）", "elite"),
        ("eny_0104_hsrogue2", "断云叟（物理60高抗）", "elite"),
    ]

    rodin_lda = enemy_attr["eny_0051_rodin"]["levelDependentAttributes"]
    dummy_hp = [
        int(round(next((x["attrValue"] for x in rodin_lda[i]["attrs"] if x["attrType"] == 1), 10000)))
        for i in range(90)
    ]

    def read_li_attr(arow: dict, attr_type: int, default: float) -> float:
        for x in arow.get("levelIndependentAttributes", {}).get("attrs", []):
            if x.get("attrType") == attr_type:
                return float(x.get("attrValue", default))
        return default

    dummy_poise = int(round(read_li_attr(enemy_attr["eny_0051_rodin"], 20, 280.0)))
    dummy_res = {
        "Physical": 0,
        "Fire": 0,
        "Pulse": 0,
        "Cryst": 0,
        "Natural": 0,
    }
    solver_enemies = [
        {
            "id": "dummy_standard",
            "name": "全0抗标准测伤靶（D级抗性）",
            "def": 100,
            "poise": dummy_poise,
            "breakAtb": 100,
            "res": dummy_res,
            "hpByLevel": dummy_hp,
        }
    ]
    ui_enemies = [
        {
            "id": "dummy_standard",
            "name": "全0抗标准测伤靶（D级抗性）",
            "tier": "dummy",
            "def": 100,
            "poise": dummy_poise,
            "breakAtb": 100,
            "res": dummy_res,
        }
    ]

    for tid, label, tier in target_specs:
        arow = enemy_attr.get(tid)
        if not arow:
            continue
        lda = arow.get("levelDependentAttributes", [])
        hp_curve = []
        def_val = 100
        for i in range(90):
            attrs = lda[min(i, len(lda) - 1)]["attrs"] if lda else []
            amap = {x["attrType"]: float(x["attrValue"]) for x in attrs}
            hp_curve.append(int(round(amap.get(1, 10000))))
            if i == 89 and 3 in amap:
                def_val = int(round(amap[3]))
        poise_val = int(round(read_li_attr(arow, 20, 280.0)))
        break_atb = int(round(float(arow.get("breakingAttackedAtbObtain", 50.0))))
        res_map = {
            "Physical": int(round(float(arow.get("physicalResistance", 0.0)))),
            "Fire": int(round(float(arow.get("fireResistance", 0.0)))),
            "Pulse": int(round(float(arow.get("pulseResistance", 0.0)))),
            "Cryst": int(round(float(arow.get("crystResistance", 0.0)))),
            "Natural": int(round(float(arow.get("naturalResistance", 0.0)))),
        }
        solver_enemies.append(
            {
                "id": tid,
                "name": label,
                "def": def_val,
                "poise": poise_val,
                "breakAtb": break_atb,
                "poiseKnots": [round(p, 6) for p in arow["poiseKnotPctList"]],
                "staggerSeconds": read_li_attr(arow, 21, 8.0),
                "finisherScale": read_li_attr(arow, 27, 1.0),
                "res": res_map,
                "hpByLevel": hp_curve,
            }
        )
        ui_enemies.append(
            {
                "id": tid,
                "name": label,
                "tier": tier,
                "def": def_val,
                "poise": poise_val,
                "breakAtb": break_atb,
                "res": res_map,
            }
        )

    part_icon_ids = ["icon_equip_part_1", "icon_equip_part_2", "icon_equip_part_3"]
    with concurrent.futures.ThreadPoolExecutor(max_workers=16) as pool:
        list(pool.map(download_skill_png, sorted(skill_icon_ids)))
        list(pool.map(download_equip_png, sorted(equip_icon_ids)))
        list(pool.map(download_equip_part_png, part_icon_ids))
        list(pool.map(download_item_png, sorted(item_icon_ids)))

    solver_out = {
        "version": TABLE_VERSION,
        "battleConst": {
            "atkRateOfMain": round(float(battle_const["atkRateOfMain"]), 6),
            "atkRateOfSub": round(float(battle_const["atkRateOfSub"]), 6),
            "efficiencyOfDEF": round(float(battle_const["efficiencyOfDEF"]), 6),
            "maxResistance": round(float(battle_const["commonResistanceMaxValue"]), 1),
            "equipEnhanceRatios": [
                round(float(x), 4) for x in global_const.get("equipEnhanceRatios", [1.05, 1.15, 1.25])
            ],
        },
        "operators": solver_operators,
        "weapons": solver_weapons,
        "suits": solver_suits,
        "t4Equips": solver_t4_equips,
        "enemies": solver_enemies,
        "tacticalItems": [mechanics for mechanics, _ in tactical_items],
        "prebattlePotions": [mechanics for mechanics, _ in prebattle_potions],
    }
    ui_out = {
        "version": TABLE_VERSION,
        "operators": ui_operators,
        "weapons": ui_weapons,
        "suits": ui_suits,
        "t4Equips": ui_t4_equips,
        "enemies": ui_enemies,
        "tacticalItems": [ui for _, ui in tactical_items],
        "prebattlePotions": [ui for _, ui in prebattle_potions],
    }
    atlas_out = {
        "version": TABLE_VERSION,
        "operators": atlas_operators,
        "weapons": atlas_weapons,
    }

    write_json_clean(COMBAT_SOLVER_JSON, solver_out)
    write_json_clean(COMBAT_UI_JSON, ui_out)
    write_json_clean(ATLAS_DETAILS_JSON, atlas_out)

    print(
        f"Synced combat split: "
        f"combat-solver.json ({COMBAT_SOLVER_JSON.stat().st_size / 1024:.1f} KB), "
        f"combat-ui.json ({COMBAT_UI_JSON.stat().st_size / 1024:.1f} KB), "
        f"atlas-details.json ({ATLAS_DETAILS_JSON.stat().st_size / 1024:.1f} KB) | "
        f"{len(solver_operators)} ops, {len(solver_weapons)} wpns, "
        f"{len(solver_suits)} suits, {len(solver_t4_equips)} T4 equips, {len(solver_enemies)} enemies."
    )


if __name__ == "__main__":
    main()
