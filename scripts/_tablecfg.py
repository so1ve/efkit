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
DATA_DIR = ROOT / "src" / "lib" / "data"
ASSETS_IMAGES_DIR = ROOT / "src" / "lib" / "assets" / "images"
SHIP_JSON = DATA_DIR / "ship-data.json"
PLANNER_JSON = DATA_DIR / "planner-catalog.json"
ESSENCE_JSON = DATA_DIR / "essence-catalog.json"
COMBAT_JSON = DATA_DIR / "combat-catalog.json"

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


def make_translator(zh_table: dict[str, str]):
    def tr(obj: Any) -> str:
        if isinstance(obj, dict):
            key = str(obj.get("id", ""))
            raw = zh_table.get(key) or obj.get("text") or ""
        else:
            raw = zh_table.get(str(obj), "")
        return sanitize_no_middot(raw)

    return tr


def canonical_char_id(char_id: str) -> str:
    if char_id in ENDMIN_ALIASES:
        return ENDMIN_CANONICAL_ID
    return char_id


def build_operator_identities(
    char_table: dict[str, Any] | None = None,
    zh_table: dict[str, str] | None = None,
) -> dict[str, dict[str, Any]]:
    """
    Build the canonical 36 playable operator identity map keyed by official charId.
    Preserves official sort order (chr_9000_endmin first, then ascending numeric charId).
    """
    ship = json.loads(SHIP_JSON.read_text("utf-8"))
    tr = make_translator(zh_table) if zh_table is not None else None

    raw_by_id: dict[str, dict[str, Any]] = {}
    for op in ship.get("operators", []):
        cid = canonical_char_id(op["charId"])
        if cid in raw_by_id:
            continue
        crow = (char_table or {}).get(cid, {})
        zh_name = (tr(crow.get("name")) if tr and crow else "") or op.get("name", "")
        en_name = (tr(crow.get("engName")) if tr and crow else "") or op.get("enName", "")
        zh_name = sanitize_no_middot(zh_name)
        en_name = sanitize_no_middot(en_name)
        slug = eng_name_to_slug(en_name)
        aliases = list(ENDMIN_ALIASES) if cid == ENDMIN_CANONICAL_ID else []
        raw_by_id[cid] = {
            "id": cid,
            "slug": slug,
            "name": zh_name,
            "enName": en_name,
            "portrait": resolve_portrait_path(cid),
            "rarity": int(crow.get("rarity") or op.get("rarity") or 5),
            "element": str(crow.get("charTypeId") or op.get("charType") or "Physical"),
            "profession": int(crow.get("profession") if "profession" in crow else op.get("profession", 0)),
            "weaponType": int(crow.get("weaponType") or op.get("weaponType") or 1),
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
