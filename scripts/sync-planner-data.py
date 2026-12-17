#!/usr/bin/env python3
"""
Sync exact Arknights: Endfield operator, skill, talent, weapon, material,
growth-cabin, and protocol-space dungeon data from official TableCfg into
src/data/planner-catalog.json, and download missing item/weapon PNG icons.
"""
import concurrent.futures
import json
import os
import pathlib
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT_JSON = ROOT / "src" / "data" / "planner-catalog.json"
ITEMS_DIR = ROOT / "public" / "images" / "items"
WEAPONS_DIR = ROOT / "public" / "images" / "weapons"

TABLE_BASE = "https://data.akedata.wiki/public/1.7.2/12641590-7/TableCfg"
ASSET_BASE = "https://raw.githubusercontent.com/555me/EndfieldAssets/main/assets/beyond/dynamicassets/gameplay/ui/sprites/itemicon"


def fetch_json(name: str):
    url = f"{TABLE_BASE}/{name}.json"
    req = urllib.request.Request(url, headers={"User-Agent": "efkit-planner-sync"})
    with urllib.request.urlopen(req, timeout=45) as resp:
        return json.loads(resp.read().decode("utf-8"))


def download_png(icon_id: str, dest: pathlib.Path) -> bool:
    if dest.exists() and dest.stat().st_size > 100:
        return True
    url = f"{ASSET_BASE}/{icon_id}.png"
    req = urllib.request.Request(url, headers={"User-Agent": "efkit-planner-sync"})
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            data = resp.read()
            if data[:8] == b"\x89PNG\r\n\x1a\n":
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
                return True
    except Exception as exc:
        print(f"WARN: failed icon {icon_id}: {exc}")
    return False


def main():
    print("Fetching TableCfg tables...")
    tables_to_fetch = [
        "CharacterTable",
        "CharGrowthTable",
        "CharLevelUpTable",
        "CharWpnRecommendTable",
        "WeaponBasicTable",
        "WeaponUpgradeTemplateTable",
        "WeaponBreakThroughTemplateTable",
        "SpaceshipGrowCabinFormulaTable",
        "ItemTable",
        "I18nTextTable_CN",
    ]
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        futs = {name: pool.submit(fetch_json, name) for name in tables_to_fetch}
        tables = {name: fut.result() for name, fut in futs.items()}

    chars = tables["CharacterTable"]
    cg_all = tables["CharGrowthTable"]
    clu = tables["CharLevelUpTable"]
    wpn_rec = tables["CharWpnRecommendTable"]
    wpn_basic = tables["WeaponBasicTable"]
    wpn_lv_tpl = tables["WeaponUpgradeTemplateTable"]
    wpn_brk_tpl = tables["WeaponBreakThroughTemplateTable"]
    grow_tbl = tables["SpaceshipGrowCabinFormulaTable"]
    item_tbl = tables["ItemTable"]
    zh = tables["I18nTextTable_CN"]

    def tr(obj) -> str:
        if isinstance(obj, dict):
            k = str(obj.get("id", ""))
            return zh.get(k) or obj.get("text") or ""
        return zh.get(str(obj), "")

    # 1. CharLevelUpTable: index 1..89 gives exp & gold to advance from lv -> lv+1
    char_level_up = []
    for lv in range(1, 90):
        row = clu[str(lv)]
        char_level_up.append([int(row["exp"]), int(row["gold"])])

    # 2. Grow cabin formulas indexed by outcomeItemId
    grow_by_item = {}
    for f in grow_tbl.values():
        oid = f.get("outcomeItemId")
        if not oid:
            continue
        kind = (
            "crystal"
            if "crylplant" in oid
            else "fungus"
            if "mushroom" in oid
            else "mineral"
        )
        grow_by_item[oid] = {
            "kind": kind,
            "cabinLevel": int(f.get("level", 1)),
            "outputCount": int(f.get("outcomeItemCount", 1)),
            "totalProgress": int(f.get("totalProgress", 45_000_000)),
        }

    # 3. Official Protocol Space Stage V (80 sanity) & Boss Rush Deep Dive (120 sanity) / High-Tier Cultivation (80 sanity)
    DUNGEON_YIELDS = {
        "item_char_break_stage_1_2": {
            "dungeon": "协议空间 干员进阶（心照乱海）",
            "stamina": 80,
            "yield": 34,
        },
        "item_char_break_stage_3_4": {
            "dungeon": "协议空间 干员进阶（心照乱海）",
            "stamina": 80,
            "yield": 14,
        },
        "item_weapon_break_low": {
            "dungeon": "协议空间 武器进阶（锤锻检定Lv5）",
            "stamina": 80,
            "yield": 34,
        },
        "item_weapon_break_high": {
            "dungeon": "协议空间 武器进阶（锤锻检定Lv5）",
            "stamina": 80,
            "yield": 14,
        },
        "item_char_skill_level_1_6": {
            "dungeon": "协议空间 技能提升（高塔幻景）",
            "stamina": 80,
            "yield": 85,
        },
        "item_char_skill_level_7_12": {
            "dungeon": "协议空间 技能提升（高塔幻景）",
            "stamina": 80,
            "yield": 17,
        },
    }
    BOSS_DUNGEONS = {
        "item_char_skill_specialize_1": {
            "bossStage": "危境再现 罗丹 / 阿莱克琉斯",
            "bossSubStage": "危境狂影 罗丹 / 危境祸影 阿莱克琉斯",
            "stamina": 120,
            "yield": 9,
            "altStage": "协议空间 高危材料填埋场",
            "altStamina": 80,
            "altYield": 6,
        },
        "item_char_skill_specialize_2": {
            "bossStage": "危境再现 三位一体",
            "bossSubStage": "危境祸影 三位一体",
            "stamina": 120,
            "yield": 9,
            "altStage": "协议空间 高危材料收集处",
            "altStamina": 80,
            "altYield": 6,
        },
        "item_char_skill_specialize_3": {
            "bossStage": "危境再现 白垩界卫",
            "bossSubStage": "危境祸影 白垩界卫",
            "stamina": 120,
            "yield": 9,
            "altStage": "协议空间 高危材料管理室",
            "altStamina": 80,
            "altYield": 6,
        },
        "item_char_skill_specialize_4": {
            "bossStage": "危境再现 阮一",
            "bossSubStage": "危境祸影 阮一",
            "stamina": 120,
            "yield": 9,
            "altStage": "协议空间 高危材料研究所",
            "altStamina": 80,
            "altYield": 6,
        },
        "item_char_skill_specialize_5": {
            "bossStage": "危境再现 聂菲斯",
            "bossSubStage": "危境祸影 聂菲斯",
            "stamina": 120,
            "yield": 9,
            "altStage": "协议空间 高危材料封存库",
            "altStamina": 80,
            "altYield": 6,
        },
        "item_char_skill_specialize_6": {
            "bossStage": "危境再现 祀",
            "bossSubStage": "危境祸影 祀",
            "stamina": 120,
            "yield": 9,
            "altStage": "协议空间 高危材料溶解池",
            "altStamina": 80,
            "altYield": 6,
        },
    }
    BOSS_SOURCES = {
        "item_char_skill_specialize_1": "危境再现 罗丹 / 阿莱克琉斯，或 高危材料填埋场",
        "item_char_skill_specialize_2": "危境再现 三位一体，或 高危材料收集处",
        "item_char_skill_specialize_3": "危境再现 白垩界卫，或 高危材料管理室",
        "item_char_skill_specialize_4": "危境再现 阮一，或 高危材料研究所",
        "item_char_skill_specialize_5": "危境再现 聂菲斯，或 高危材料封存库",
        "item_char_skill_specialize_6": "危境再现 祀，或 高危材料溶解池",
        "item_char_skill_crown": "活动 / 探索解谜 / 协议通行证",
    }

    used_items = {
        "item_gold",
        "item_expcard_stage1_high",
        "item_expcard_stage2_high",
        "item_weapon_expcard_high",
    }

    # Load ship-data.json to align operator list with efkit (all schedulable + Endministrator if desired)
    ship_data = json.loads((ROOT / "src" / "data" / "ship-data.json").read_text("utf-8"))
    known_char_ids = []
    seen_names = set()
    for op in ship_data["operators"]:
        cid = op["charId"]
        nm = op["name"]
        # Deduplicate Endministrator variants down to one playable entry if needed, keep all 35 unique named operators + 管理员
        if nm in seen_names:
            continue
        if cid in cg_all:
            seen_names.add(nm)
            known_char_ids.append(cid)

    # 4. Operators exact growth data
    SKILL_ORDER = [0, 1, 3, 2]  # 0=普攻, 1=战技, 3=连携技, 2=终结技
    SKILL_TYPE_LABELS = {0: "普攻", 1: "战技", 3: "连携", 2: "终结"}

    operators_out = {}
    used_weapons = set()

    for cid in known_char_ids:
        cg = cg_all[cid]
        c_info = chars.get(cid, {})
        op_name = tr(c_info.get("name")) or tr(cg.get("name"))

        # Breaks E1..E4
        breaks = {}
        equip_breaks = {}
        talents = []
        attributes = []
        base_skills = []

        for nid, node in sorted(cg.get("talentNodeMap", {}).items()):
            ntype = node.get("nodeType")
            reqs = []
            gold = 0
            for r in node.get("requiredItem", []):
                if r["count"] <= 0:
                    continue
                if r["id"] == "item_gold":
                    gold += int(r["count"])
                else:
                    used_items.add(r["id"])
                    reqs.append([r["id"], int(r["count"])])

            if ntype == 1:
                bs = int(cg["charBreakCostMap"][nid]["breakStage"])
                breaks[str(bs)] = {"gold": gold, "items": reqs}
            elif ntype == 2:
                bs = int(cg["charBreakCostMap"][nid]["breakStage"])
                equip_breaks[str(bs)] = {"gold": gold, "items": reqs}
            elif ntype == 3:
                info = node.get("attributeNodeInfo", {})
                bs = int(info.get("breakStage", 1))
                if gold > 0 or reqs:
                    attributes.append(
                        {
                            "id": nid,
                            "name": tr(info.get("title")) or f"属性强化 E{bs}",
                            "breakStage": bs,
                            "gold": gold,
                            "items": reqs,
                        }
                    )
            elif ntype == 4:
                info = node.get("passiveSkillNodeInfo", {})
                bs = int(info.get("breakStage", 0))
                if gold > 0 or reqs:
                    talents.append(
                        {
                            "id": nid,
                            "name": tr(info.get("name")) or f"天赋强化 E{bs}",
                            "index": int(info.get("index", 0)),
                            "level": int(info.get("level", 1)),
                            "breakStage": bs,
                            "gold": gold,
                            "items": reqs,
                        }
                    )
            elif ntype == 5:
                info = node.get("factorySkillNodeInfo", {})
                bs = int(info.get("breakStage", 1))
                if gold > 0 or reqs:
                    base_skills.append(
                        {
                            "id": nid,
                            "slot": int(info.get("index", 0)) + 1,
                            "level": int(info.get("level", 1)),
                            "breakStage": bs,
                            "gold": gold,
                            "items": reqs,
                        }
                    )

        attributes.sort(key=lambda x: (x["breakStage"], x["id"]))
        talents.sort(key=lambda x: (x["index"], x["level"], x["breakStage"]))
        base_skills.sort(key=lambda x: (x["slot"], x["level"]))

        # 4 Battle Skills (levels 2..12)
        sg_map = cg.get("skillGroupMap", {})
        by_type = {}
        for sg_id, sg in sg_map.items():
            st = int(sg.get("skillGroupType", -1))
            by_type[st] = (sg_id, tr(sg.get("name")) or SKILL_TYPE_LABELS.get(st, "技能"))

        lv_rows_by_group = {}
        for row in cg.get("skillLevelUp", []):
            gid = row["skillGroupId"]
            lv = int(row["level"])
            gold = int(row.get("goldCost", 0))
            reqs = []
            for r in row.get("itemBundle", []):
                if r["count"] <= 0:
                    continue
                if r["id"] == "item_gold":
                    gold += int(r["count"])
                else:
                    used_items.add(r["id"])
                    reqs.append([r["id"], int(r["count"])])
            lv_rows_by_group.setdefault(gid, {})[str(lv)] = {"gold": gold, "items": reqs}

        skills_out = []
        for st in SKILL_ORDER:
            if st not in by_type:
                continue
            gid, sname = by_type[st]
            skills_out.append(
                {
                    "type": SKILL_TYPE_LABELS[st],
                    "name": sname,
                    "levels": lv_rows_by_group.get(gid, {}),
                }
            )

        rec_entry = wpn_rec.get(cid, {})
        rec_ids = []
        for k in ("weaponIds1", "weaponIds2", "weaponIds3"):
            for wid in rec_entry.get(k, []) or []:
                if wid in wpn_basic and wid not in rec_ids:
                    rec_ids.append(wid)
                    used_weapons.add(wid)
        def_wpn = cg.get("defaultWeaponId", "")
        if def_wpn in wpn_basic:
            used_weapons.add(def_wpn)

        operators_out[op_name] = {
            "id": cid,
            "name": op_name,
            "rarity": int(c_info.get("rarity") or cg.get("rarity") or 5),
            "weaponType": int(c_info.get("weaponType") or cg.get("weaponType") or 1),
            "recommendedWeapons": rec_ids,
            "defaultWeaponId": def_wpn,
            "breaks": breaks,
            "equipBreaks": equip_breaks,
            "skills": skills_out,
            "talents": talents,
            "attributes": attributes,
            "baseSkills": base_skills,
        }

    # 5. Weapons (all non-story 4★/5★/6★ + any recommended/default weapon)
    used_lv_tpls = set()
    used_brk_tpls = set()
    weapons_out = {}
    weapon_icons_to_dl = {}

    for wid, w in sorted(wpn_basic.items()):
        rarity = int(w.get("rarity", 3))
        if w.get("isStoryWeapon") and wid not in used_weapons:
            continue
        if rarity < 4 and wid not in used_weapons:
            continue
        it = item_tbl.get(wid, {})
        wname = tr(it.get("name")) or tr(w.get("engName")) or wid
        if not wname or wname == wid:
            continue
        icon_id = it.get("iconId") or wid
        weapon_icons_to_dl[wid] = icon_id
        lt = w["levelTemplateId"]
        bt = w["breakthroughTemplateId"]
        used_lv_tpls.add(lt)
        used_brk_tpls.add(bt)
        weapons_out[wid] = {
            "id": wid,
            "name": wname,
            "rarity": rarity,
            "weaponType": int(w.get("weaponType", 1)),
            "icon": f"/images/weapons/{wid}.png",
            "levelTemplate": lt,
            "breakTemplate": bt,
        }

    weapon_level_curves = {}
    for lt in sorted(used_lv_tpls):
        rows = sorted(wpn_lv_tpl[lt]["list"], key=lambda r: int(r["weaponLv"]))
        # lv 1..89 cost to go lv -> lv+1
        curve = []
        for r in rows:
            lv = int(r["weaponLv"])
            if 1 <= lv <= 89:
                curve.append([int(r["lvUpExp"]), int(r["lvUpGold"])])
        weapon_level_curves[lt] = curve

    weapon_break_templates = {}
    for bt in sorted(used_brk_tpls):
        rows = sorted(wpn_brk_tpl[bt]["list"], key=lambda r: int(r["breakthroughShowLv"]))
        stages = {}
        for r in rows:
            slv = int(r["breakthroughShowLv"])
            if slv <= 0:
                continue
            gold = int(r.get("breakthroughGold", 0))
            reqs = []
            for b in r.get("breakItemList", []):
                if b["count"] <= 0:
                    continue
                if b["id"] == "item_gold":
                    gold += int(b["count"])
                else:
                    used_items.add(b["id"])
                    reqs.append([b["id"], int(b["count"])])
            stages[str(slv)] = {"gold": gold, "items": reqs}
        weapon_break_templates[bt] = stages

    # 6. Items dictionary + download icons
    items_out = {}
    item_icons_to_dl = {}
    for iid in sorted(used_items):
        it = item_tbl.get(iid, {})
        name = tr(it.get("name")) or iid
        rarity = int(it.get("rarity", 3))
        icon_id = it.get("iconId") or iid
        item_icons_to_dl[iid] = icon_id

        if iid in ("item_gold", "item_expcard_stage1_high", "item_expcard_stage2_high", "item_weapon_expcard_high"):
            cat = "currency_exp"
        elif iid in grow_by_item:
            cat = "grow_cabin"
        elif iid in DUNGEON_YIELDS:
            cat = "dungeon"
        else:
            cat = "rare"

        entry = {
            "id": iid,
            "name": name,
            "rarity": rarity,
            "category": cat,
            "icon": f"/images/items/{iid}.png",
        }
        if iid in grow_by_item:
            entry["grow"] = grow_by_item[iid]
        if iid in DUNGEON_YIELDS:
            entry["dungeon"] = DUNGEON_YIELDS[iid]
        if iid in BOSS_DUNGEONS:
            entry["boss"] = BOSS_DUNGEONS[iid]
        if iid in BOSS_SOURCES:
            entry["sourceHint"] = BOSS_SOURCES[iid]
        items_out[iid] = entry

    print(f"Downloading {len(item_icons_to_dl)} item icons & {len(weapon_icons_to_dl)} weapon icons...")
    dl_tasks = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=10) as pool:
        for iid, icon_id in item_icons_to_dl.items():
            dl_tasks.append(pool.submit(download_png, icon_id, ITEMS_DIR / f"{iid}.png"))
        for wid, icon_id in weapon_icons_to_dl.items():
            dl_tasks.append(pool.submit(download_png, icon_id, WEAPONS_DIR / f"{wid}.png"))
        results = [t.result() for t in dl_tasks]
    print(f"Icons ready: {sum(results)} / {len(results)}")

    catalog = {
        "version": "1.7.2@12641590-7",
        "charLevelUp": char_level_up,
        "items": items_out,
        "weapons": weapons_out,
        "weaponLevelCurves": weapon_level_curves,
        "weaponBreakTemplates": weapon_break_templates,
        "operators": operators_out,
    }
    OUT_JSON.parent.mkdir(parents=True, exist_ok=True)
    OUT_JSON.write_text(json.dumps(catalog, ensure_ascii=False, separators=(",", ":")), "utf-8")
    print(
        f"Wrote {OUT_JSON} ({OUT_JSON.stat().st_size / 1024:.1f} KB) | "
        f"{len(operators_out)} operators, {len(weapons_out)} weapons, {len(items_out)} items"
    )


if __name__ == "__main__":
    main()
