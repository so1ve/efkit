"""Export weapon essence catalog (essence-catalog.json) from AkeDataSource."""
from __future__ import annotations

from .akedata import (
    ESSENCE_JSON,
    ITEMS_IMG_DIR,
    WEAPONS_IMG_DIR,
    AkeDataSource,
    sanitize_no_middot,
    write_json_clean,
)

ESSENCE_ICON_ID = "icon_wpngem_00"
UNRELEASED_TERM_PREFIX = "unreleased:"
UNRELEASED_TERM_FALLBACK_NAME = "未实装词条"


def export_essence(source: AkeDataSource) -> None:
    source.prefetch(
        "DomainDataTable",
        "GemTable",
        "GemTagIdTable",
        "GemTagKeyToWeaponTable",
        "WorldEnergyPointTable",
        "WorldEnergyPointGroupTable",
        "WeaponBasicTable",
        "ItemTable",
        "SkillPatchTable",
        "I18nTextTable_CN",
    )
    zh = source.table("I18nTextTable_CN")
    dom_tbl = source.table("DomainDataTable")
    wb = source.table("WeaponBasicTable")
    gt = source.table("GemTable")
    tag2term = source.table("GemTagIdTable")
    g2w = source.table("GemTagKeyToWeaponTable")
    wep = source.table("WorldEnergyPointTable")
    wepg = source.table("WorldEnergyPointGroupTable")
    it = source.table("ItemTable")
    sp = source.table("SkillPatchTable")
    tr = source.tr_zh
    weapons_meta = source.weapons_meta["weapons"]

    level_to_domain = {
        lv_id: tr(drow.get("domainName", {}))
        for drow in dom_tbl.values()
        for lv_id in drow.get("levelGroup") or []
    }

    # 1. All 31 GemTable terms
    terms = {
        term_id: {
            "id": term_id,
            "tagId": row["tagId"],
            "name": tr(row["tagName"]),
            "termType": int(row["termType"]),  # 0=基础, 1=附加, 2=技能
            "sortOrder": int(row["sortOrder"]),
        }
        for term_id, row in sorted(gt.items(), key=lambda kv: (kv[1]["termType"], kv[1]["sortOrder"]))
    }

    # 2. Map live weapons -> { terms, specialtySkill }
    weapons = {}
    for tag_key, obj in g2w.items():
        tag_parts = tag_key.split("+")
        if len(tag_parts) != 3:
            continue
        term_ids = [tag2term[t] for t in tag_parts if t in tag2term]
        if len(term_ids) != 3:
            continue
        for wid in obj.get("list", []):
            if wid not in weapons_meta or wid not in wb:
                continue
            sk_list = wb[wid].get("weaponSkillList", [])
            spec_name = ""
            if len(sk_list) >= 3 and sk_list[2] in sp:
                bundle = sp[sk_list[2]].get("SkillPatchDataBundle", [])
                if bundle:
                    spec_name = tr(bundle[0].get("skillName", {}))
            weapons[wid] = {"terms": term_ids, "specialtySkill": spec_name}

    weapons = {wid: weapons[wid] for wid in sorted(weapons.keys())}

    # 3. Queue base essence icon (region ticket icons are queued dynamically from spots below)
    source.queue_sprite("itemicon", ESSENCE_ICON_ID, ITEMS_IMG_DIR / f"{ESSENCE_ICON_ID}.png")

    # 4. All Severe Energy Alluvium spots (region resolved via DomainDataTable.levelGroup)
    spots = []
    for gid, g in sorted(wepg.items()):
        mids = sorted(
            [v for v in wep.values() if v.get("gameGroupId") == gid],
            key=lambda x: int(x.get("worldLevel", 0)),
        )
        m_last = mids[-1] if mids else {}
        raw_game_name = zh.get(str((m_last.get("gameName") or {}).get("id", ""))) or ""
        short_name = (
            raw_game_name.split("\u00b7")[-1].strip()
            if "\u00b7" in raw_game_name
            else tr(m_last.get("gameName", {}))
        )
        cust_id = g.get("gemCustomItemId", "")
        cust_item = it.get(cust_id, {})
        ticket_name = tr(cust_item.get("name", {}))
        if cust_id:
            source.queue_sprite("itemicon", cust_item.get("iconId") or cust_id, ITEMS_IMG_DIR / f"{cust_id}.png")
        level_id = m_last.get("levelId", "")
        region = level_to_domain.get(level_id)
        if not region:
            raise KeyError(f"Cannot resolve domain for energy spot {gid} (levelId={level_id!r})")
        spots.append(
            {
                "id": gid,
                "shortName": short_name,
                "fullName": f"重度能量淤积点 {short_name}",
                "region": region,
                "stamina": int(m_last.get("costStamina", 80) or 80),
                "ticketName": ticket_name,
                "ticketIcon": f"/images/items/{cust_id}.png",
                "primTerms": g.get("primAttrTermIds", []),
                "secTerms": g.get("secAttrTermIds", []),
                "skillTerms": g.get("skillTermIds", []),
            }
        )

    # Flag any gemTag overrides that are now registered in official GemTagIdTable/GemTable
    for tag_str in source.override_keys("gemTags"):
        tid = tag2term.get(tag_str)
        if tid and tid in terms:
            source.resolve_foresight_fallback("gemTags", tag_str, resolved_in_table=True)

    # 5. Shared unreleased foresight weapons (synthesize unreleased terms uniformly into `terms`)
    unreleased_count = 0
    foresight_weapons = {}
    for wid, fw in source.foresight.weapons.items():
        resolved_terms: list[str] = []
        for idx, tag in enumerate(fw["gemTagIds"]):
            tag_str = str(tag)
            tid = tag2term.get(tag_str)
            in_table = bool(tid and tid in terms and not terms[tid].get("unreleased"))
            ov = source.resolve_foresight_fallback("gemTags", tag_str, resolved_in_table=in_table)
            if in_table:
                assert tid is not None
                resolved_terms.append(tid)
            else:
                unreleased_id = f"{UNRELEASED_TERM_PREFIX}{tag_str}"
                if unreleased_id not in terms:
                    inferred_type = idx if idx in (0, 1, 2) else 2
                    term_type = int((ov or {}).get("termType", inferred_type))
                    term_label = (
                        sanitize_no_middot((ov or {}).get("name") or "")
                        or UNRELEASED_TERM_FALLBACK_NAME
                    )
                    unreleased_count += 1
                    terms[unreleased_id] = {
                        "id": unreleased_id,
                        "tagId": tag_str,
                        "name": term_label,
                        "termType": term_type,
                        "sortOrder": 900 + unreleased_count,
                        "unreleased": True,
                    }
                resolved_terms.append(unreleased_id)

        has_unreleased = any(terms[tid].get("unreleased") for tid in resolved_terms)
        farmable = False
        if len(resolved_terms) == 3 and not has_unreleased:
            p_id, s_id, k_id = resolved_terms
            farmable = any(
                p_id in sp_row["primTerms"]
                and s_id in sp_row["secTerms"]
                and k_id in sp_row["skillTerms"]
                for sp_row in spots
            )

        sk_names = fw["gemRow"].get("skNames") or []
        spec_name = source.resolve_text(sk_names[2]) if len(sk_names) >= 3 else ""
        if not spec_name:
            spec_name = fw.get("specialtySkillFallback") or ""

        source.queue_sprite("itemicon", fw["iconId"], WEAPONS_IMG_DIR / f"{wid}.png")
        foresight_weapons[wid] = {
            "id": wid,
            "name": fw["name"],
            "enName": fw["enName"],
            "rarity": fw["rarity"],
            "weaponType": fw["weaponType"],
            "icon": fw["icon"],
            **({"obtainSource": fw["obtainSource"]} if fw.get("obtainSource") else {}),
            "terms": resolved_terms,
            "specialtySkill": spec_name,
            "farmable": farmable,
            "owners": fw["owners"],
        }

    out = {
        "version": source.version,
        "essenceIcon": "/images/items/icon_wpngem_00.png",
        "terms": terms,
        "weapons": weapons,
        "foresightWeapons": foresight_weapons,
        "spots": spots,
    }
    write_json_clean(ESSENCE_JSON, out)
    farmable_fs = sum(1 for w in foresight_weapons.values() if w["farmable"])
    live_terms = len(terms) - unreleased_count
    terms_label = (
        f"{live_terms} terms (+{unreleased_count} unreleased)"
        if unreleased_count
        else f"{live_terms} terms"
    )
    print(
        f"Wrote {ESSENCE_JSON.name} ({ESSENCE_JSON.stat().st_size / 1024:.1f} KB) | "
        f"{terms_label}, {len(weapons)} weapons "
        f"(+{len(foresight_weapons)} foresight, {farmable_fs} farmable), {len(spots)} spots"
    )
