#!/usr/bin/env python3
"""
Sync exact Arknights: Endfield Weapon Essence (武器基质) terms, 3-tag weapon signatures,
and all 14 Severe Energy Alluvium (重度能量淤积点) drop pools from official TableCfg into
src/data/essence-catalog.json.
"""
import concurrent.futures
import gzip
import json
import pathlib
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT_JSON = ROOT / "src" / "data" / "essence-catalog.json"
PLANNER_JSON = ROOT / "src" / "data" / "planner-catalog.json"
ITEMS_DIR = ROOT / "public" / "images" / "items"
CACHE_DIR = pathlib.Path("/tmp/efkit_tablecfg")

TABLE_BASE = "https://data.akedata.wiki/public/1.7.2/12641590-7/TableCfg"
ASSET_BASE = "https://raw.githubusercontent.com/555me/EndfieldAssets/main/assets/beyond/dynamicassets/gameplay/ui/sprites/itemicon"


def fetch_json(name: str):
    cached = CACHE_DIR / f"{name}.json"
    if cached.exists() and cached.stat().st_size > 10:
        return json.loads(cached.read_text(encoding="utf-8"))
    req = urllib.request.Request(
        f"{TABLE_BASE}/{name}.json",
        headers={"User-Agent": "efkit-essence-sync", "Accept-Encoding": "gzip"},
    )
    with urllib.request.urlopen(req, timeout=45) as resp:
        raw = resp.read()
        if resp.headers.get("Content-Encoding") == "gzip" or raw[:2] == b"\x1f\x8b":
            raw = gzip.decompress(raw)
        return json.loads(raw.decode("utf-8"))


def download_png(icon_id: str, dest: pathlib.Path) -> bool:
    if dest.exists() and dest.stat().st_size > 100:
        return True
    url = f"{ASSET_BASE}/{icon_id}.png"
    req = urllib.request.Request(url, headers={"User-Agent": "efkit-essence-sync"})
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
    tables_needed = [
        "I18nTextTable_CN",
        "WeaponBasicTable",
        "GemTable",
        "GemTagIdTable",
        "GemTagKeyToWeaponTable",
        "WorldEnergyPointTable",
        "WorldEnergyPointGroupTable",
        "ItemTable",
        "SkillPatchTable",
    ]
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        futs = {n: pool.submit(fetch_json, n) for n in tables_needed}
        tbls = {n: f.result() for n, f in futs.items()}

    zh = tbls["I18nTextTable_CN"]
    wb = tbls["WeaponBasicTable"]
    gt = tbls["GemTable"]
    tag2term = tbls["GemTagIdTable"]
    g2w = tbls["GemTagKeyToWeaponTable"]
    wep = tbls["WorldEnergyPointTable"]
    wepg = tbls["WorldEnergyPointGroupTable"]
    it = tbls["ItemTable"]
    sp = tbls["SkillPatchTable"]

    planner = json.loads(PLANNER_JSON.read_text(encoding="utf-8"))

    def tr(obj) -> str:
        if isinstance(obj, dict):
            k = str(obj.get("id", ""))
            return zh.get(k) or obj.get("text") or ""
        return zh.get(str(obj), "")

    # Reverse operator recommendations per weaponId
    rec_ops_by_wpn: dict[str, list[str]] = {}
    sig_ops_by_wpn: dict[str, list[str]] = {}
    for op_name, op in planner["operators"].items():
        recs = op.get("recommendedWeapons", [])
        for idx, wid in enumerate(recs):
            rec_ops_by_wpn.setdefault(wid, []).append(op_name)
            if idx == 0:
                sig_ops_by_wpn.setdefault(wid, []).append(op_name)

    # 1. All 31 GemTable terms
    terms = {}
    for term_id, row in sorted(gt.items(), key=lambda kv: (kv[1]["termType"], kv[1]["sortOrder"])):
        terms[term_id] = {
            "id": term_id,
            "tagId": row["tagId"],
            "name": tr(row["tagName"]),
            "termType": int(row["termType"]),  # 0=基础, 1=附加, 2=技能
            "sortOrder": int(row["sortOrder"]),
        }

    # 2. Map weapon -> [primTermId, secTermId, skillTermId]
    weapons = {}
    for tag_key, obj in g2w.items():
        tag_parts = tag_key.split("+")
        if len(tag_parts) != 3:
            continue
        term_ids = [tag2term[t] for t in tag_parts if t in tag2term]
        if len(term_ids) != 3:
            continue
        for wid in obj.get("list", []):
            if wid not in planner["weapons"] or wid not in wb:
                continue
            pw = planner["weapons"][wid]
            raw_w = wb[wid]
            sk_list = raw_w.get("weaponSkillList", [])
            spec_name = ""
            if len(sk_list) >= 3 and sk_list[2] in sp:
                bundle = sp[sk_list[2]].get("SkillPatchDataBundle", [])
                if bundle:
                    spec_name = tr(bundle[0].get("skillName", {}))
            weapons[wid] = {
                "id": wid,
                "name": pw["name"],
                "rarity": pw["rarity"],
                "weaponType": pw["weaponType"],
                "icon": pw["icon"],
                "terms": term_ids,
                "specialtySkill": spec_name,
                "signatureFor": sig_ops_by_wpn.get(wid, []),
                "recommendedFor": rec_ops_by_wpn.get(wid, []),
            }

    # 3. Download ticket & essence icons
    extra_icons = {
        "item_gem_stable_energy_point_tundra": "item_gem_stable_energy_point_tundra",
        "item_gem_stable_energy_point_wuling": "item_gem_stable_energy_point_wuling",
        "icon_wpngem_00": "icon_wpngem_00",
    }
    for fname, icon_id in extra_icons.items():
        ok = download_png(icon_id, ITEMS_DIR / f"{fname}.png")
        print(f"Icon {fname}.png: {'OK' if ok else 'SKIP'}")

    # 4. All 14 Severe Energy Alluvium spots
    spots = []
    for gid, g in sorted(wepg.items()):
        mids = sorted(
            [v for v in wep.values() if v.get("gameGroupId") == gid],
            key=lambda x: int(x.get("worldLevel", 0)),
        )
        m_last = mids[-1] if mids else {}
        raw_game_name = tr(m_last.get("gameName", {}))
        # Split "重度能量淤积点·枢纽区" cleanly without middle dot
        short_name = raw_game_name.split("·")[-1] if "·" in raw_game_name else raw_game_name
        cust_id = g.get("gemCustomItemId", "")
        cust_item = it.get(cust_id, {})
        ticket_name = tr(cust_item.get("name", {}))
        region = "四号谷地" if "tundra" in cust_id else "武陵"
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

    out = {
        "version": planner.get("version", "1.7.2"),
        "essenceIcon": "/images/items/icon_wpngem_00.png",
        "terms": terms,
        "weapons": weapons,
        "spots": spots,
    }
    OUT_JSON.write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"Wrote {OUT_JSON} ({len(terms)} terms, {len(weapons)} weapons, {len(spots)} spots)")


if __name__ == "__main__":
    main()
