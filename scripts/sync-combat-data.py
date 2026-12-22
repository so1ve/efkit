#!/usr/bin/env python3
"""
Sync official Arknights: Endfield (TableCfg 1.7.2@12641590-7) combat parameters,
operator Lv.1..90 stat curves, 4 combat skill groups (Lv.1..12 blackboards & #ba tags),
talents, weapon Lv.1..90 baseAtk & Rank 1..9 passive curves, 24 equipment 3-piece suits,
T4 gold equipment (+0..+3 forging values), and Boss/Elite Lv.1..90 HP & resistance profiles
into src/lib/data/combat-catalog.json.
"""
import concurrent.futures
import json
import re
import urllib.request

from _tablecfg import (
    COMBAT_JSON as OUT_JSON,
    PLANNER_JSON,
    ROOT,
    TABLE_VERSION,
    build_operator_identities,
    load_table,
    make_translator,
    write_json_clean,
)

SKILLS_IMG_DIR = ROOT / "src" / "lib" / "assets" / "images" / "skills"
EQUIPS_IMG_DIR = ROOT / "src" / "lib" / "assets" / "images" / "equips"
SKILL_ICON_BASE = "https://data.akedata.wiki/public/images/assets/beyond/dynamicassets/gameplay/ui/sprites/skillicon"
EQUIP_ICON_BASES = (
    "https://data.akedata.wiki/public/images/assets/beyond/dynamicassets/gameplay/ui/sprites/itemicon",
    "https://raw.githubusercontent.com/555me/EndfieldAssets/main/assets/beyond/dynamicassets/gameplay/ui/sprites/itemicon",
)
EQUIP_PART_ICON_BASES = (
    "https://data.akedata.wiki/public/images/assets/beyond/dynamicassets/gameplay/ui/sprites/equip",
    "https://raw.githubusercontent.com/555me/EndfieldAssets/main/assets/beyond/dynamicassets/gameplay/ui/sprites/equip",
)


def download_png_from_bases(icon_id: str, dest_dir, bases: tuple[str, ...]) -> bool:
    if not icon_id:
        return False
    dest = dest_dir / f"{icon_id}.png"
    if dest.exists() and dest.stat().st_size > 100:
        return True
    for base in bases:
        url = f"{base}/{icon_id}.png"
        req = urllib.request.Request(url, headers={"User-Agent": "efkit-combat-sync"})
        try:
            with urllib.request.urlopen(req, timeout=30) as resp:
                data = resp.read()
                if data[:8] == b"\x89PNG\r\n\x1a\n":
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(data)
                    return True
        except Exception:
            continue
    print(f"WARN: failed icon {icon_id}")
    return False


def download_skill_png(icon_id: str) -> bool:
    return download_png_from_bases(icon_id, SKILLS_IMG_DIR, (SKILL_ICON_BASE,))


def download_equip_png(icon_id: str) -> bool:
    return download_png_from_bases(icon_id, EQUIPS_IMG_DIR, EQUIP_ICON_BASES)


def download_equip_part_png(icon_id: str) -> bool:
    return download_png_from_bases(icon_id, EQUIPS_IMG_DIR, EQUIP_PART_ICON_BASES)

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


def eval_bb_expr(expr: str, bb: dict[str, float]) -> float | None:
    s = expr.strip()
    if not s:
        return None
    bb_ci = {k.lower(): v for k, v in bb.items()}

    def atom(tok: str) -> float | None:
        t = tok.strip()
        if not t:
            return None
        try:
            return float(t)
        except ValueError:
            pass
        if t.startswith("-") and len(t) > 1:
            inner = atom(t[1:])
            return -inner if inner is not None else None
        if t in bb:
            return bb[t]
        return bb_ci.get(t.lower())

    if "*" in s:
        factors = s.split("*")
        acc = 1.0
        for f in factors:
            v = atom(f)
            if v is None:
                return None
            acc *= v
        return acc
    if "+" in s:
        terms = s.split("+")
        acc = 0.0
        for t in terms:
            v = atom(t)
            if v is None:
                return None
            acc += v
        return acc
    if "-" in s and not s.startswith("-"):
        left, right = s.split("-", 1)
        lv = atom(left)
        rv = atom(right)
        if lv is not None and rv is not None:
            return lv - rv
    return atom(s)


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


def main():
    planner = json.loads(PLANNER_JSON.read_text("utf-8"))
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
    enemy_disp = load_table("EnemyTemplateDisplayInfoTable")
    enemy_attr = load_table("EnemyAttributeTemplateTable")

    tr = make_translator(zh)
    identities = build_operator_identities(char_tbl, zh)

    # 1. Operators (all 36 playable operators in planner-catalog.json)
    operators = {}
    skill_icon_ids: set[str] = {"icon_attackskillbig_down"}
    for op_key, op_meta in planner["operators"].items():
        cid = op_meta["id"]
        op_name = op_meta["name"]
        ident = identities[cid]
        crow = char_tbl[cid]
        grow = growth_tbl[cid]
        skill_slot_by_id: dict[str, str] = {}
        for gv in grow.get("skillGroupMap", {}).values():
            gtype = int(gv.get("skillGroupType", -1))
            slot_key = {
                0: "attack",
                1: "battle",
                2: "ultimate",
                3: "combo",
            }.get(gtype)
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

        # Attribute nodes (+MainStat by breakStage 1..4)
        attr_bonuses = [0, 0, 0, 0]
        talents_by_slot: dict[int, list[dict]] = {}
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
                talents_by_slot.setdefault(t_idx, []).append(
                    {
                        "name": tr(pinfo.get("name", {})),
                        "level": t_lv,
                        "breakStage": t_bs,
                        "desc": interpolate_desc(t_desc_raw, t_bb),
                        "tags": extract_tags(t_desc_raw),
                        "bb": t_bb,
                    }
                )

        talents = []
        for idx in sorted(talents_by_slot.keys()):
            tiers = sorted(talents_by_slot[idx], key=lambda x: x["level"])
            talents.append(tiers)

        # 4 Combat Skill Groups
        skills_out = {}
        for gk, gv in grow.get("skillGroupMap", {}).items():
            gtype = int(gv.get("skillGroupType", -1))
            slot_key = (
                "attack"
                if gtype == 0
                else "battle"
                if gtype == 1
                else "ultimate"
                if gtype == 2
                else "combo"
                if gtype == 3
                else None
            )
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
            # For Endministrator, deduplicate male/female identical sub-skills by keeping chr_0002_endminm_*
            if cid == "chr_9000_endmin":
                sids = [s for s in sids if not s.startswith("chr_0003_endminf_")]

            sub_skills = []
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
                sub_name = clean_rich_text(
                    tr(b_last.get("skillName") or b_first.get("skillName"))
                )
                sub_descs = []
                for sd_lbl in sub_desc_order:
                    sd_vals = sub_desc_by_lbl[sd_lbl]
                    if all(v == sd_vals[0] for v in sd_vals):
                        sub_descs.append({"label": sd_lbl, "values": [sd_vals[0]]})
                    else:
                        sub_descs.append({"label": sd_lbl, "values": sd_vals})
                sub_entry = {
                    "id": short_sid,
                    **({"name": sub_name} if sub_name else {}),
                    "costType": ctype,
                    "costValue": round(cval, 1),
                    "cds": lv_cds if any(x != lv_cds[0] for x in lv_cds) else [lv_cds[0]],
                    "levels": lv_bbs,
                    **({"subDescs": sub_descs} if sub_descs else {}),
                }
                if sub_icon_id and sub_icon_id != group_icon_id:
                    sub_entry["icon"] = f"/images/skills/{sub_icon_id}.png"
                sub_skills.append(sub_entry)

            dual_forms = None
            if dual_forms_raw:
                dual_forms = [
                    {
                        "name": c_nm,
                        "desc": interpolate_desc(c_d, merged_bb_max),
                        "rawDesc": clean_rich_text(c_d),
                        "tags": extract_tags(c_d),
                    }
                    for c_nm, c_d in dual_forms_raw
                ]

            first_line = clean_rich_text(raw_desc).split("\n")[0] if raw_desc else ""
            skills_out[slot_key] = {
                "name": tr(gv.get("name")),
                "icon": f"/images/skills/{group_icon_id}.png" if group_icon_id else "",
                "desc": interpolate_desc(raw_desc, merged_bb_max),
                "rawDesc": clean_rich_text(raw_desc),
                "triggerHint": first_line if slot_key == "combo" else "",
                "tags": extract_tags(raw_desc),
                "dealsPhys": "<@ba.pd>" in raw_desc,
                "spCost": primary_sp_cost,
                "ultCost": primary_ult_cost,
                "cd": primary_cd,
                "subSkills": sub_skills,
                **({"dualForms": dual_forms} if dual_forms else {}),
            }

        # Potentials P1..P5 (CharacterPotentialTable + PotentialTalentEffectTable)
        potentials = []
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
                p_interp_bb.update(
                    bb_to_dict(dl.get("attachBuff", {}).get("blackboard"))
                )
                p_interp_bb.update(
                    bb_to_dict(dl.get("attachSkill", {}).get("blackboard"))
                )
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
                    if slot_target is None and cid in (
                        "chr_0002_endminm",
                        "chr_0003_endminf",
                    ):
                        variant_prefixes = (
                            "chr_0002_endminm_",
                            "chr_0003_endminf_",
                        )
                        suffix = next(
                            (
                                sk_id[len(prefix) :]
                                for prefix in variant_prefixes
                                if sk_id.startswith(prefix)
                            ),
                            "",
                        )
                        if suffix:
                            slot_target = next(
                                (
                                    mapped
                                    for mapped_id, mapped in skill_slot_by_id.items()
                                    if any(
                                        mapped_id == f"{prefix}{suffix}"
                                        for prefix in variant_prefixes
                                    )
                                ),
                                None,
                            )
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

            potentials.append(
                {
                    "level": p_lv,
                    "name": tr(p_bundle.get("name", {})),
                    "desc": interpolate_desc(p_desc_raw, p_interp_bb),
                    "attrMods": attr_mods,
                    **(
                        {"ultCostMult": ult_cost_mult}
                        if abs(ult_cost_mult - 1.0) > 1e-4
                        else {}
                    ),
                    **(
                        {"comboCdDelta": combo_cd_delta}
                        if abs(combo_cd_delta) > 1e-4
                        else {}
                    ),
                    **({"bbMods": bb_mods} if bb_mods else {}),
                }
            )

        operators[cid] = {
            "id": cid,
            "slug": ident["slug"],
            "name": op_name,
            "enName": ident["enName"],
            "portrait": ident["portrait"],
            "rarity": op_meta["rarity"],
            "element": crow.get("charTypeId", "Physical"),
            "profession": int(crow.get("profession", 0)),
            "weaponType": int(crow.get("weaponType", 1)),
            "mainAttr": ATTR_TYPE_KEY.get(int(crow.get("mainAttrType", 39)), "str"),
            "subAttr": ATTR_TYPE_KEY.get(int(crow.get("subAttrType", 40)), "agi"),
            "recommendedWeapons": op_meta.get("recommendedWeapons", []),
            "defaultWeaponId": op_meta.get("defaultWeaponId", ""),
            "attrNodeBonuses": attr_bonuses,
            "baseCurves": {
                "atk": atk_arr,
                "hp": hp_arr,
                "str": str_arr,
                "agi": agi_arr,
                "wisd": wisd_arr,
                "will": will_arr,
            },
            "skills": skills_out,
            "talents": talents,
            "potentials": potentials,
        }

    # 2. Weapons (all weapons present in planner-catalog.json)
    weapons = {}
    for wid, w_meta in planner["weapons"].items():
        wb = wpn_basic.get(wid)
        if not wb:
            continue
        curve_rows = wpn_curve.get(wb["levelTemplateId"], {}).get("list", [])
        atk_by_lv = [int(r["baseAtk"]) for r in curve_rows[:90]]
        while len(atk_by_lv) < 90:
            atk_by_lv.append(atk_by_lv[-1] if atk_by_lv else 40)

        w_skills = []
        for sk_id in wb.get("weaponSkillList", []):
            bundles = spt.get(sk_id, {}).get("SkillPatchDataBundle", [])
            if not bundles:
                continue
            b0 = bundles[0]
            b_max = bundles[-1]
            ranks = [bb_to_dict(b.get("blackboard")) for b in bundles]
            raw_d = tr(b_max.get("description") or b0.get("description"))
            w_skills.append(
                {
                    "id": sk_id,
                    "name": tr(b_max.get("skillName") or b0.get("skillName")),
                    "desc": interpolate_desc(raw_d, ranks[-1] if ranks else {}),
                    "rawDesc": clean_rich_text(raw_d),
                    "tags": extract_tags(raw_d),
                    "ranks": ranks,
                }
            )

        weapons[wid] = {
            "id": wid,
            "name": w_meta["name"],
            "rarity": w_meta["rarity"],
            "weaponType": w_meta["weaponType"],
            "icon": w_meta["icon"],
            "baseAtk": atk_by_lv,
            "skills": w_skills,
        }

    # 3. Equipment 3-Piece Suits & T4 Gold Equipment Items
    suits = {}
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
        suits[sid] = {
            "id": sid,
            "name": tr(e0.get("suitName")),
            "equipCount": int(e0.get("equipCnt", 3)),
            "skillId": sk_id,
            "desc": interpolate_desc(raw_d, bb),
            "tags": extract_tags(raw_d),
            "bb": bb,
        }

    t4_equips = []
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
        min_wear_lv = int(erow.get("minWearLv", 70))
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
            t4_equips.append(
                {
                    "id": eid,
                    "name": nm,
                    "icon": icon_path,
                    "part": part,
                    "suitId": suit_id,
                    "minWearLv": min_wear_lv,
                    "baseDef": base_def,
                    "mods": mods,
                }
            )

    for sid, sdata in suits.items():
        if sid in suit_repr_icon:
            sdata["icon"] = suit_repr_icon[sid][1]
        else:
            # T2/T3 suits without T4 pieces: pick first equipList item icon if available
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

    # 4. Benchmark Targets & Official Bosses/Elites (Lv.1..90 HP + exact resistances)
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

    # Reference standard boss HP curve from Rodin for training dummy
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

    enemies = [
        {
            "id": "dummy_standard",
            "name": "全0抗标准测伤靶（D级抗性）",
            "tier": "dummy",
            "def": 100,
            "poise": int(round(read_li_attr(enemy_attr["eny_0051_rodin"], 20, 280.0))),
            "breakAtb": 100,
            "res": {
                "Physical": 0,
                "Fire": 0,
                "Pulse": 0,
                "Cryst": 0,
                "Natural": 0,
            },
            "hpByLevel": dummy_hp,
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
        enemies.append(
            {
                "id": tid,
                "name": label,
                "tier": tier,
                "def": def_val,
                "poise": int(round(read_li_attr(arow, 20, 280.0))),
                "breakAtb": int(round(float(arow.get("breakingAttackedAtbObtain", 50.0)))),
                "res": {
                    "Physical": int(round(float(arow.get("physicalResistance", 0.0)))),
                    "Fire": int(round(float(arow.get("fireResistance", 0.0)))),
                    "Pulse": int(round(float(arow.get("pulseResistance", 0.0)))),
                    "Cryst": int(round(float(arow.get("crystResistance", 0.0)))),
                    "Natural": int(round(float(arow.get("naturalResistance", 0.0)))),
                },
                "hpByLevel": hp_curve,
            }
        )

    out = {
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
        "operators": operators,
        "weapons": weapons,
        "suits": suits,
        "t4Equips": t4_equips,
        "enemies": enemies,
    }

    part_icon_ids = ["icon_equip_part_1", "icon_equip_part_2", "icon_equip_part_3"]
    with concurrent.futures.ThreadPoolExecutor(max_workers=16) as pool:
        results = list(pool.map(download_skill_png, sorted(skill_icon_ids)))
        eq_results = list(pool.map(download_equip_png, sorted(equip_icon_ids)))
        part_results = list(pool.map(download_equip_part_png, part_icon_ids))
    ok_icons = sum(1 for r in results if r)
    ok_eq_icons = sum(1 for r in eq_results if r)
    ok_part_icons = sum(1 for r in part_results if r)

    write_json_clean(OUT_JSON, out)
    size_kb = OUT_JSON.stat().st_size / 1024
    print(
        f"Synced combat-catalog.json ({size_kb:.1f} KB): "
        f"{len(operators)} operators, {len(weapons)} weapons, "
        f"{len(suits)} suits, {len(t4_equips)} T4 equips, {len(enemies)} enemy targets, "
        f"{ok_icons}/{len(skill_icon_ids)} skill icons, "
        f"{ok_eq_icons}/{len(equip_icon_ids)} equip icons, "
        f"{ok_part_icons}/{len(part_icon_ids)} part icons."
    )


if __name__ == "__main__":
    main()
