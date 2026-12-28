#!/usr/bin/env python3
"""
Shared TableCfg loader, I18n translator, middle-dot (U+00B7) sanitizer,
and canonical 36-operator identity metadata helpers for efkit data sync scripts.
"""
from __future__ import annotations

import gzip
import json
import os
import pathlib
import re
import urllib.request
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parent.parent
SCRIPTS_DIR = ROOT / "scripts"
DATA_DIR = ROOT / "src" / "lib" / "data"
SOLVER_DATA_DIR = ROOT / "crates" / "combat-solver" / "data"
DIJIANG_DATA_DIR = ROOT / "crates" / "dijiang-solver" / "data"
ASSETS_IMAGES_DIR = ROOT / "src" / "lib" / "assets" / "images"

OPERATOR_IDENTITY_JSON = SCRIPTS_DIR / "operator-identity.json"
WEAPONS_META_JSON = DATA_DIR / "weapons-meta.json"
SHIP_JSON = DATA_DIR / "ship-data.json"
PLANNER_JSON = DATA_DIR / "planner-catalog.json"
ESSENCE_JSON = DATA_DIR / "essence-catalog.json"
COMBAT_UI_JSON = DATA_DIR / "combat-ui.json"
ATLAS_DETAILS_JSON = DATA_DIR / "atlas-details.json"

COMBAT_SOLVER_JSON = SOLVER_DATA_DIR / "combat-solver.json"
DIJIANG_SOLVER_JSON = DIJIANG_DATA_DIR / "dijiang-solver.json"

ITEM_ICON_BASE = "https://raw.githubusercontent.com/555me/EndfieldAssets/main/assets/beyond/dynamicassets/gameplay/ui/sprites/itemicon"

CACHE_DIR = pathlib.Path(os.environ.get("EFKIT_TABLECFG_CACHE", "/tmp/efkit_tablecfg"))
TABLE_VERSION = os.environ.get("EFKIT_TABLE_VERSION", "1.7.2@12641590-7")
_TV_VER, _TV_REV = TABLE_VERSION.split("@", 1)
TABLE_BASE = f"https://data.akedata.wiki/public/{_TV_VER}/{_TV_REV}/TableCfg"

ENDMIN_CANONICAL_ID = "chr_9000_endmin"
ENDMIN_ALIASES = ["chr_0002_endminm", "chr_0003_endminf"]
ENDMIN_PORTRAIT = "/images/operators/portrait_chr_0002_endminm.png"


def sanitize_no_middot(value: Any) -> Any:
    """Recursively replace middle dots (U+00B7) with spaces across all strings and keys."""
    if isinstance(value, str):
        return re.sub(r" *\u00b7 *", " ", value).strip() if "\u00b7" in value else value
    if isinstance(value, list):
        return [sanitize_no_middot(item) for item in value]
    if isinstance(value, dict):
        return {
            sanitize_no_middot(k): sanitize_no_middot(v)
            for k, v in value.items()
        }
    return value


def eng_name_to_slug(eng_name: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "_", eng_name.strip().lower()).strip("_")
    if not slug:
        raise ValueError(f"Cannot derive operator slug from empty engName: {eng_name!r}")
    return slug


def resolve_portrait_path(char_id: str) -> str:
    if char_id in (ENDMIN_CANONICAL_ID, *ENDMIN_ALIASES):
        return ENDMIN_PORTRAIT
    return f"/images/operators/portrait_{char_id}.png"


def load_table(name: str, *, use_cache: bool = True) -> Any:
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    cached = CACHE_DIR / f"{name}.json"
    if use_cache and cached.exists() and cached.stat().st_size > 20:
        return json.loads(cached.read_text("utf-8"))
    url = f"{TABLE_BASE}/{name}.json"
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "efkit-data-sync", "Accept-Encoding": "gzip"},
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        raw = resp.read()
        if resp.headers.get("Content-Encoding") == "gzip" or raw[:2] == b"\x1f\x8b":
            raw = gzip.decompress(raw)
    cached.write_bytes(raw)
    return json.loads(raw.decode("utf-8"))


def make_translator(i18n_table: dict[str, str]):
    def tr(obj: Any) -> str:
        if isinstance(obj, dict):
            key = str(obj.get("id", ""))
            raw = i18n_table.get(key) or obj.get("text") or ""
        elif isinstance(obj, str):
            raw = i18n_table.get(obj, obj)
        else:
            raw = i18n_table.get(str(obj), "")
        return sanitize_no_middot(raw)

    return tr


def canonical_char_id(char_id: str) -> str:
    if char_id in ENDMIN_ALIASES:
        return ENDMIN_CANONICAL_ID
    return char_id


def load_operator_manifest() -> list[dict[str, Any]]:
    raw = json.loads(OPERATOR_IDENTITY_JSON.read_text("utf-8"))
    ops = raw.get("operators")
    if not isinstance(ops, list) or not ops:
        raise ValueError(f"Invalid operator manifest: {OPERATOR_IDENTITY_JSON}")
    return ops


def build_operator_identities(
    char_table: dict[str, Any] | None = None,
    zh_table: dict[str, str] | None = None,
) -> dict[str, dict[str, Any]]:
    """
    Build the canonical 36 playable operator identity map keyed by official charId
    solely from scripts/operator-identity.json + TableCfg (NEVER from generated outputs).
    Preserves canonical sort order (chr_9000_endmin first, then ascending numeric charId).
    """
    manifest = load_operator_manifest()
    ct = char_table if char_table is not None else load_table("CharacterTable")
    zh = zh_table if zh_table is not None else load_table("I18nTextTable_CN")
    tr = make_translator(zh)

    raw_by_id: dict[str, dict[str, Any]] = {}
    for entry in manifest:
        cid = canonical_char_id(entry["charId"])
        if cid in raw_by_id:
            raise ValueError(f"Duplicate charId in operator-identity.json: {cid}")
        crow = ct.get(cid)
        if not crow:
            raise KeyError(f"Operator {cid} from operator-identity.json missing in CharacterTable")
        zh_name = sanitize_no_middot(tr(crow.get("name")))
        raw_en = crow.get("engName")
        en_name = sanitize_no_middot(
            raw_en if isinstance(raw_en, str) and raw_en.strip() else entry.get("enName", "")
        )
        slug = entry["slug"]
        derived_slug = eng_name_to_slug(en_name)
        if slug != derived_slug:
            raise ValueError(
                f"Slug mismatch for {cid}: manifest={slug!r} vs engName={en_name!r} ({derived_slug!r})"
            )
        aliases = list(entry.get("aliases", []))
        raw_by_id[cid] = {
            "id": cid,
            "slug": slug,
            "name": zh_name,
            "enName": en_name,
            "portrait": resolve_portrait_path(cid),
            "rarity": int(crow["rarity"]),
            "element": str(crow["charTypeId"]),
            "profession": int(crow["profession"]),
            "weaponType": int(crow["weaponType"]),
            "aliases": aliases,
        }

    def sort_key(cid: str) -> tuple[int, str]:
        if cid == ENDMIN_CANONICAL_ID:
            return (0, cid)
        m = re.match(r"chr_(\d+)_", cid)
        return (1, f"{int(m.group(1)):04d}_{cid}" if m else cid)

    ordered = {cid: raw_by_id[cid] for cid in sorted(raw_by_id.keys(), key=sort_key)}
    slugs = [meta["slug"] for meta in ordered.values()]
    if len(slugs) != len(set(slugs)):
        raise ValueError(f"Duplicate operator slugs detected: {slugs}")
    return ordered


def load_weapons_meta() -> dict[str, Any]:
    return json.loads(WEAPONS_META_JSON.read_text("utf-8"))


def download_png(
    icon_id: str,
    dest: pathlib.Path,
    bases: tuple[str, ...] = (ITEM_ICON_BASE,),
    *,
    user_agent: str = "efkit-data-sync",
) -> bool:
    if not icon_id:
        return False
    if dest.exists() and dest.stat().st_size > 100:
        return True
    for base in bases:
        url = f"{base}/{icon_id}.png"
        req = urllib.request.Request(url, headers={"User-Agent": user_agent})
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


def write_json_clean(path: pathlib.Path, data: Any, *, pretty: bool = False) -> None:
    cleaned = sanitize_no_middot(data)
    path.parent.mkdir(parents=True, exist_ok=True)
    if pretty:
        serialized = json.dumps(cleaned, ensure_ascii=False, indent=2) + "\n"
    else:
        serialized = json.dumps(cleaned, ensure_ascii=False, separators=(",", ":"))
    if "\u00b7" in serialized:
        raise AssertionError(f"Refusing to write U+00B7 into {path}")
    path.write_text(serialized, "utf-8")
