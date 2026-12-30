"""Export planner catalog (planner-catalog.json) from AkeDataSource."""
from __future__ import annotations

from .akedata import (
    ITEMS_IMG_DIR,
    OPERATORS_IMG_DIR,
    PLANNER_JSON,
    WEAPONS_IMG_DIR,
    AkeDataSource,
    sanitize_no_middot,
    write_json_clean,
)

# Char EXP cards have no standalone EXP-value table in TableCfg; weapon EXP cards come from WeaponExpItemTable.
CHAR_EXP_CARD_VALUE = {
    "item_expcard_stage1_low": ("combatExp", 200),
    "item_expcard_stage1_mid": ("combatExp", 1_000),
    "item_expcard_stage1_high": ("combatExp", 10_000),
    "item_expcard_stage2_low": ("cognitiveExp", 1_000),
    "item_expcard_stage2_high": ("cognitiveExp", 10_000),
}

# RewardTable stores count=0 for randomized-range guaranteed drops on cat=3 (Boss Rush) and cat=6 (High-Tier Cultivation).
BOSS_RUSH_GUARANTEED_YIELD = 9
HIGH_TIER_CULTIVATION_YIELD = 6
CROWN_SOURCE_HINT = "活动 / 探索解谜 / 协议通行证"

SKILL_ORDER = (0, 1, 3, 2)  # 0=普攻, 1=战技, 3=连携技, 2=终结技
SKILL_TYPE_LABELS = {0: "普攻", 1: "战技", 3: "连携", 2: "终结"}


def _build_exp_card_values(wpn_exp_tbl: dict) -> dict[str, tuple[str, int]]:
    values = dict(CHAR_EXP_CARD_VALUE)
    for row in wpn_exp_tbl.values():
        iid = (row.get("expItemId") or "").strip()
        exp = int(row.get("itemExp", 0) or 0)
        if iid and exp > 0:
            values[iid] = ("weaponExp", exp)
    return values


def _derive_dungeon_metadata(
    dungeon_series: dict,
    dungeons: dict,
    rewards: dict,
    tr,
) -> tuple[dict[str, dict], dict[str, dict], dict[str, str]]:
    """Derive Protocol Space yields, Boss Rush mappings, and High-Tier Cultivation alternatives from TableCfg."""
    dungeon_yields: dict[str, dict] = {}
    boss_groups: dict[str, list[tuple[int, str, str, int]]] = {}
    alt_by_item: dict[str, tuple[str, int]] = {}

    for sid, srow in sorted(
        dungeon_series.items(),
        key=lambda kv: (int(kv[1].get("sortId", 0)), kv[0]),
    ):
        cat = int(srow.get("dungeonCategory", -1))
        dids = [did for did in srow.get("includeDungeonIds") or [] if did in dungeons]
        if not dids:
            continue
        top = dungeons[dids[-1]]
        series_name = tr(srow.get("name", {}))
        stage_name = tr(top.get("dungeonName", {}))

        if cat in (1, 2):
            stamina = int(top.get("costStamina", 0) or 0)
            label = f"{series_name}（{stage_name}）"
            for rid_key in ("rewardId", "customRewardId"):
                rid = top.get(rid_key) or ""
                for b in rewards.get(rid, {}).get("itemBundles") or []:
                    iid = b.get("id", "")
                    cnt = int(b.get("count", 0) or 0)
                    if (
                        not iid
                        or cnt <= 0
                        or iid in ("item_adventureexp", "item_gold")
                        or iid.startswith(("item_expcard_", "item_weapon_expcard_"))
                    ):
                        continue
                    dungeon_yields[iid] = {"dungeon": label, "stamina": stamina, "yield": cnt}
        elif cat == 3:
            stamina = int(top.get("hunterModeCostStamina", 0) or 0)
            rid = top.get("hunterModeRewardId") or ""
            for b in rewards.get(rid, {}).get("itemBundles") or []:
                iid = b.get("id", "")
                if iid and iid != "item_adventureexp":
                    boss_groups.setdefault(iid, []).append((int(srow.get("sortId", 0)), series_name, stage_name, stamina))
        elif cat == 6:
            alt_stamina = int(top.get("hunterModeCostStamina", 0) or 0)
            rid = top.get("hunterModeRewardId") or ""
            for b in rewards.get(rid, {}).get("itemBundles") or []:
                iid = b.get("id", "")
                if iid and iid != "item_adventureexp":
                    alt_by_item[iid] = (stage_name, alt_stamina)

    boss_dungeons: dict[str, dict] = {}
    source_hints: dict[str, str] = {"item_char_skill_crown": CROWN_SOURCE_HINT}

    for iid, entries in sorted(boss_groups.items()):
        # Preserve canonical ordering: series prefix shared (e.g. "危境再现 罗丹 / 阿莱克琉斯")
        entries.sort(key=lambda x: x[0])
        first_series = entries[0][1]
        prefix = first_series.split(" ", 1)[0] if " " in first_series else ""
        if len(entries) > 1 and prefix and all(e[1].startswith(f"{prefix} ") for e in entries):
            boss_stage = f"{prefix} " + " / ".join(e[1].split(" ", 1)[1] for e in entries)
        else:
            boss_stage = " / ".join(e[1] for e in entries)
        boss_sub_stage = " / ".join(e[2] for e in entries)
        stamina = entries[0][3]
        alt_name, alt_stamina = alt_by_item.get(iid, ("", 80))
        alt_stage = f"协议空间 {alt_name}" if alt_name else ""
        boss_dungeons[iid] = {
            "bossStage": boss_stage,
            "bossSubStage": boss_sub_stage,
            "stamina": stamina,
            "yield": BOSS_RUSH_GUARANTEED_YIELD,
            "altStage": alt_stage,
            "altStamina": alt_stamina,
            "altYield": HIGH_TIER_CULTIVATION_YIELD,
        }
        source_hints[iid] = f"{boss_stage}，或 {alt_name}" if alt_name else boss_stage

    return dungeon_yields, boss_dungeons, source_hints


def _sum_pairs(ids: list[str], counts: list[int], out: dict[str, int]) -> None:
    for iid, cnt in zip(ids or [], counts or []):
        c = int(cnt)
        if iid and c > 0:
            out[iid] = out.get(iid, 0) + c


def _sum_gold(ids: list[str], counts: list[int]) -> int:
    return sum(int(cnt) for iid, cnt in zip(ids or [], counts or []) if iid == "item_gold" and int(cnt) > 0)


def _sum_exp(
    ids: list[str],
    counts: list[int],
    exp_card_values: dict[str, tuple[str, int]],
) -> dict[str, int]:
    totals = {"combatExp": 0, "cognitiveExp": 0, "weaponExp": 0}
    for iid, cnt in zip(ids or [], counts or []):
        c = int(cnt)
        if not iid or c <= 0:
            continue
        spec = exp_card_values.get(iid)
        if spec is None:
            raise ValueError(f"Unknown foresight EXP card item ID: {iid!r}")
        field, per_card = spec
        totals[field] += c * per_card
    return totals


def export_planner(source: AkeDataSource) -> None:
    source.prefetch(
        "CharLevelUpTable",
        "WeaponUpgradeTemplateTable",
        "WeaponBreakThroughTemplateTable",
        "WeaponExpItemTable",
        "SpaceshipGrowCabinFormulaTable",
        "CharGrowthTable",
        "WeaponBasicTable",
        "DungeonSeriesTable",
        "DungeonTable",
        "RewardTable",
        "ItemTable",
        "I18nTextTable_CN",
    )
    cg_all = source.table("CharGrowthTable")
    clu = source.table("CharLevelUpTable")
    wpn_basic = source.table("WeaponBasicTable")
    wpn_lv_tpl = source.table("WeaponUpgradeTemplateTable")
    wpn_brk_tpl = source.table("WeaponBreakThroughTemplateTable")
    wpn_exp_tbl = source.table("WeaponExpItemTable")
    grow_tbl = source.table("SpaceshipGrowCabinFormulaTable")
    dungeon_series = source.table("DungeonSeriesTable")
    dungeons = source.table("DungeonTable")
    rewards = source.table("RewardTable")
    item_tbl = source.table("ItemTable")
    tr = source.tr_zh

    exp_card_values = _build_exp_card_values(wpn_exp_tbl)
    dungeon_yields, boss_dungeons, source_hints = _derive_dungeon_metadata(
        dungeon_series, dungeons, rewards, tr
    )

    weapons_meta = source.weapons_meta
    op_weapons_meta = weapons_meta["operatorWeapons"]

    # 1. CharLevelUpTable: index 1..89 gives exp & gold to advance from lv -> lv+1
    char_level_up = [[int(clu[str(lv)]["exp"]), int(clu[str(lv)]["gold"])] for lv in range(1, 90)]

    # 2. Grow cabin formulas indexed by outcomeItemId
    grow_by_item = {}
    for f in grow_tbl.values():
        oid = f.get("outcomeItemId")
        if not oid:
            continue
        kind = "crystal" if "crylplant" in oid else "fungus" if "mushroom" in oid else "mineral"
        grow_by_item[oid] = {
            "kind": kind,
            "cabinLevel": int(f.get("level", 1)),
            "outputCount": int(f.get("outcomeItemCount", 1)),
            "totalProgress": int(f.get("totalProgress", 45_000_000)),
        }

    used_items = {
        "item_gold",
        "item_expcard_stage1_high",
        "item_expcard_stage2_high",
        "item_weapon_expcard_high",
    }

    # 3. Live operators growth data
    operators_out = {}
    for cid, ident in source.identities.items():
        cg = cg_all.get(cid)
        if not cg:
            continue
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

        by_type = {}
        for sg_id, sg in cg.get("skillGroupMap", {}).items():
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

        skills_out = [
            {
                "type": SKILL_TYPE_LABELS[st],
                "name": by_type[st][1],
                "levels": lv_rows_by_group.get(by_type[st][0], {}),
            }
            for st in SKILL_ORDER
            if st in by_type
        ]

        wpn_prefs = op_weapons_meta.get(cid, {})
        operators_out[cid] = {
            "id": cid,
            "slug": ident["slug"],
            "name": ident["name"],
            "enName": ident["enName"],
            "portrait": ident["portrait"],
            "rarity": ident["rarity"],
            "weaponType": ident["weaponType"],
            "recommendedWeapons": wpn_prefs.get("recommended", []),
            "defaultWeaponId": wpn_prefs.get("default", ""),
            "breaks": breaks,
            "equipBreaks": equip_breaks,
            "skills": skills_out,
            "talents": talents,
            "attributes": attributes,
            "baseSkills": base_skills,
        }

    # 4. Live weapon templates + curves
    used_lv_tpls = set()
    used_brk_tpls = set()
    weapons_out = {}
    for wid in sorted(weapons_meta["weapons"].keys()):
        w = wpn_basic[wid]
        icon_id = item_tbl.get(wid, {}).get("iconId") or wid
        source.queue_sprite("itemicon", icon_id, WEAPONS_IMG_DIR / f"{wid}.png")
        lt = w["levelTemplateId"]
        bt = w["breakthroughTemplateId"]
        used_lv_tpls.add(lt)
        used_brk_tpls.add(bt)
        weapons_out[wid] = {"levelTemplate": lt, "breakTemplate": bt}

    weapon_level_curves = {}
    for lt in sorted(used_lv_tpls):
        rows = sorted(wpn_lv_tpl[lt]["list"], key=lambda r: int(r["weaponLv"]))
        weapon_level_curves[lt] = [
            [int(r["lvUpExp"]), int(r["lvUpGold"])]
            for r in rows
            if 1 <= int(r["weaponLv"]) <= 89
        ]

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

    # 5. Shared unreleased foresight operators & weapons
    foresight_weapons_out = {}
    for wid, fw in source.foresight.weapons.items():
        stage_mats = fw["stageMaterials"]
        if not stage_mats:
            continue
        stages_out = {}
        for st_key, sm in sorted(stage_mats.items(), key=lambda kv: int(kv[0])):
            exp_totals = _sum_exp(sm.get("upExpIds", []), sm.get("upExpCnt", []), exp_card_values)
            gold = _sum_gold(sm.get("upGoldIds", []), sm.get("upGoldCnt", []))
            mat_counts: dict[str, int] = {}
            _sum_pairs(sm.get("upBrkIds", []), sm.get("upBrkCnt", []), mat_counts)
            _sum_pairs(sm.get("upColIds", []), sm.get("upColCnt", []), mat_counts)
            _sum_pairs(sm.get("upPreIds", []), sm.get("upPreCnt", []), mat_counts)
            mat_counts.pop("item_gold", None)
            used_items.update(mat_counts)
            stages_out[str(st_key)] = {
                "weaponExp": exp_totals["weaponExp"],
                "gold": gold,
                "items": [[iid, mat_counts[iid]] for iid in sorted(mat_counts.keys())],
            }
        source.queue_sprite("itemicon", fw["iconId"], WEAPONS_IMG_DIR / f"{wid}.png")
        foresight_weapons_out[wid] = {
            "id": wid,
            "name": fw["name"],
            "enName": fw["enName"],
            "rarity": fw["rarity"],
            "weaponType": fw["weaponType"],
            "icon": fw["icon"],
            **({"obtainSource": fw["obtainSource"]} if fw.get("obtainSource") else {}),
            "stages": stages_out,
        }

    foresight_operators_out = {}
    for cid, fc in source.foresight.operators.items():
        stage_mats = fc["stageMaterials"]
        if not stage_mats:
            continue
        stages_out = {}
        for st_key, sm in sorted(stage_mats.items(), key=lambda kv: int(kv[0])):
            exp_totals = _sum_exp(sm.get("upExpIds", []), sm.get("upExpCnt", []), exp_card_values)
            up_gold = _sum_gold(sm.get("upGoldIds", []), sm.get("upGoldCnt", []))
            sk_gold = _sum_gold(sm.get("skGoldIds", []), sm.get("skGoldCnt", []))
            mat_counts: dict[str, int] = {}
            _sum_pairs(sm.get("upAdvIds", []), sm.get("upAdvCnt", []), mat_counts)
            _sum_pairs(sm.get("upColIds", []), sm.get("upColCnt", []), mat_counts)
            _sum_pairs(sm.get("upPreIds", []), sm.get("upPreCnt", []), mat_counts)
            _sum_pairs(sm.get("skNurIds", []), sm.get("skNurCnt", []), mat_counts)
            _sum_pairs(sm.get("skColIds", []), sm.get("skColCnt", []), mat_counts)
            _sum_pairs(sm.get("skPreMatIds", []), sm.get("skPreMatCnt", []), mat_counts)
            _sum_pairs(sm.get("skPreItmIds", []), sm.get("skPreItmCnt", []), mat_counts)
            mat_counts.pop("item_gold", None)
            used_items.update(mat_counts)
            stages_out[str(st_key)] = {
                "combatExp": exp_totals["combatExp"],
                "cognitiveExp": exp_totals["cognitiveExp"],
                "upGold": up_gold,
                "skillGold": sk_gold,
                "gold": up_gold + sk_gold,
                "items": [[iid, mat_counts[iid]] for iid in sorted(mat_counts.keys())],
            }
        source.queue_sprite("charicon", f"icon_{cid}", OPERATORS_IMG_DIR / f"portrait_{cid}.png")
        foresight_operators_out[cid] = {
            "id": cid,
            "name": fc["name"],
            "enName": fc["enName"],
            "portrait": fc["portrait"],
            "rarity": fc["rarity"],
            "element": fc["element"],
            "profession": fc["profession"],
            "weaponIds": [
                wid for wid in fc["weaponIds"] if wid in foresight_weapons_out or wid in weapons_out
            ],
            "stages": stages_out,
        }

    # Flag any item overrides that are now defined in official ItemTable
    for iid in source.override_keys("items"):
        if iid in item_tbl and source.resolve_text(item_tbl[iid].get("name")):
            source.resolve_foresight_fallback("items", iid, resolved_in_table=True)

    # 6. Items dictionary + queue item icons
    items_out = {}
    for iid in sorted(used_items):
        it = item_tbl.get(iid) or {}
        table_name = source.resolve_text(it.get("name"))
        in_table = bool(it and table_name)
        ov = source.resolve_foresight_fallback("items", iid, resolved_in_table=in_table)
        icon_id = it.get("iconId") or (ov or {}).get("iconId") or iid
        source.queue_sprite("itemicon", icon_id, ITEMS_IMG_DIR / f"{iid}.png")
        if iid in (
            "item_gold",
            "item_expcard_stage1_high",
            "item_expcard_stage2_high",
            "item_weapon_expcard_high",
        ):
            cat = "currency_exp"
        elif iid in grow_by_item:
            cat = "grow_cabin"
        elif iid in dungeon_yields:
            cat = "dungeon"
        else:
            cat = "rare"

        item_name = table_name or sanitize_no_middot((ov or {}).get("name") or "") or iid
        rarity = int(it["rarity"]) if "rarity" in it else int((ov or {}).get("rarity", 3))
        entry: dict = {
            "id": iid,
            "name": item_name,
            "rarity": rarity,
            "category": cat,
            "icon": f"/images/items/{iid}.png",
        }
        if not in_table:
            entry["unreleased"] = True
        if iid in grow_by_item:
            entry["grow"] = grow_by_item[iid]
        if iid in dungeon_yields:
            entry["dungeon"] = dungeon_yields[iid]
        if iid in boss_dungeons:
            entry["boss"] = boss_dungeons[iid]
        if iid in source_hints:
            entry["sourceHint"] = source_hints[iid]
        elif not in_table:
            entry["sourceHint"] = (
                sanitize_no_middot((ov or {}).get("sourceHint") or "") or "前瞻未实装材料"
            )
        items_out[iid] = entry

    catalog = {
        "version": source.version,
        "charLevelUp": char_level_up,
        "items": items_out,
        "weapons": weapons_out,
        "weaponLevelCurves": weapon_level_curves,
        "weaponBreakTemplates": weapon_break_templates,
        "operators": operators_out,
        "foresight": {
            "operators": foresight_operators_out,
            "weapons": foresight_weapons_out,
        },
    }
    write_json_clean(PLANNER_JSON, catalog)
    print(
        f"Wrote {PLANNER_JSON.name} ({PLANNER_JSON.stat().st_size / 1024:.1f} KB) | "
        f"{len(operators_out)} operators (+{len(foresight_operators_out)} foresight), "
        f"{len(weapons_out)} weapons (+{len(foresight_weapons_out)} foresight), "
        f"{len(items_out)} items"
    )
