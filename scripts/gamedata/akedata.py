"""
AKEData TableCfg & sprite source for efkit game-data export.

Follows NagiYume/AKEDatabase `DATA_API.md`:
  - Resolves version & `tableCfgPath` via `manifest.json` (`versions[].id`, never array order)
  - Syncs `asset-sync-index.json` with ETag (`If-None-Match` -> 304) into a slim local index
  - Verifies TableCfg cache & downloads against index `size` + `md5` when `root` matches
  - Resolves sprites via `datasets.images` (`root` + relative path) with per-segment URL encoding
  - Uses a project-identifying User-Agent, bounded retry/backoff, and strict 404/403 failure handling
  - Memoizes tables, canonical identities, weapons_meta, and foresight datasets once per run
"""
from __future__ import annotations

import concurrent.futures
import gzip
import hashlib
import json
import os
import pathlib
import re
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from functools import cached_property
from typing import Any, Callable

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
SCRIPTS_DIR = ROOT / "scripts"
DATA_DIR = ROOT / "src" / "lib" / "data"
SOLVER_DATA_DIR = ROOT / "crates" / "combat-solver" / "data"
DIJIANG_DATA_DIR = ROOT / "crates" / "dijiang-solver" / "data"

ASSETS_IMAGES_DIR = ROOT / "src" / "lib" / "assets" / "images"
ITEMS_IMG_DIR = ASSETS_IMAGES_DIR / "items"
WEAPONS_IMG_DIR = ASSETS_IMAGES_DIR / "weapons"
OPERATORS_IMG_DIR = ASSETS_IMAGES_DIR / "operators"
SKILLS_IMG_DIR = ASSETS_IMAGES_DIR / "skills"
EQUIPS_IMG_DIR = ASSETS_IMAGES_DIR / "equips"

OPERATOR_IDENTITY_JSON = SCRIPTS_DIR / "operator-identity.json"
FORESIGHT_OVERRIDES_JSON = SCRIPTS_DIR / "foresight-overrides.json"
TABLECFG_VERSION_TXT = SCRIPTS_DIR / "tablecfg-version.txt"
WEAPONS_META_JSON = DATA_DIR / "weapons-meta.json"
SHIP_JSON = DATA_DIR / "ship-data.json"
PLANNER_JSON = DATA_DIR / "planner-catalog.json"
ESSENCE_JSON = DATA_DIR / "essence-catalog.json"
COMBAT_UI_JSON = DATA_DIR / "combat-ui.json"
ATLAS_DETAILS_JSON = DATA_DIR / "atlas-details.json"
COMBAT_SOLVER_JSON = SOLVER_DATA_DIR / "combat-solver.json"
DIJIANG_SOLVER_JSON = DIJIANG_DATA_DIR / "dijiang-solver.json"

AKEDATA_ORIGIN = "https://data.akedata.wiki"
MANIFEST_PATH = "manifest.json"
ASSET_INDEX_PATH = "asset-sync-index.json"
DEFAULT_IMAGES_ROOT = "public/images"
SPRITE_SUBPATH = "assets/beyond/dynamicassets/gameplay/ui/sprites"
FALLBACK_TABLE_VERSION = "1.7.2@13078852-8"


def read_pinned_table_version() -> str:
    if TABLECFG_VERSION_TXT.exists():
        pinned = TABLECFG_VERSION_TXT.read_text("utf-8").strip()
        if pinned:
            return pinned
    return FALLBACK_TABLE_VERSION


def write_pinned_table_version(version: str) -> None:
    TABLECFG_VERSION_TXT.write_text(f"{version.strip()}\n", "utf-8")


DEFAULT_TABLE_VERSION = read_pinned_table_version()
DEFAULT_CACHE_ROOT = pathlib.Path("/tmp/efkit_tablecfg")
USER_AGENT = "efkit-data-sync/1.0 (+https://github.com/so1ve/efkit)"
RETRYABLE_HTTP_CODES = frozenset({429, 500, 502, 503, 504})
MAX_HTTP_ATTEMPTS = 3

ENDMIN_CANONICAL_ID = "chr_9000_endmin"
ENDMIN_ALIASES = ("chr_0002_endminm", "chr_0003_endminf")
ENDMIN_PORTRAIT = "/images/operators/portrait_chr_0002_endminm.png"
PLACEHOLDER_TEXTS = frozenset({"", "未知", "Unknown"})


def is_placeholder_text(text: str | None) -> bool:
    return not text or text.strip() in PLACEHOLDER_TEXTS


def _load_foresight_overrides() -> dict[str, dict[str, dict[str, Any]]]:
    if not FORESIGHT_OVERRIDES_JSON.exists():
        return {}
    raw = json.loads(FORESIGHT_OVERRIDES_JSON.read_text("utf-8"))
    if not isinstance(raw, dict):
        raise ValueError(f"Invalid foresight overrides JSON: {FORESIGHT_OVERRIDES_JSON}")
    out: dict[str, dict[str, dict[str, Any]]] = {}
    for category, mapping in raw.items():
        if category.startswith("$"):
            continue
        if not isinstance(mapping, dict):
            raise ValueError(f"foresight-overrides.json[{category!r}] must be an object")
        out[category] = {
            str(k): v
            for k, v in mapping.items()
            if isinstance(v, dict)
        }
    return out


def sanitize_no_middot(value: Any) -> Any:
    """Recursively replace middle dots (U+00B7) with spaces across all strings and keys."""
    if isinstance(value, str):
        return re.sub(r" *\u00b7 *", " ", value).strip() if "\u00b7" in value else value
    if isinstance(value, list):
        return [sanitize_no_middot(item) for item in value]
    if isinstance(value, dict):
        return {sanitize_no_middot(k): sanitize_no_middot(v) for k, v in value.items()}
    return value


def eng_name_to_slug(eng_name: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "_", eng_name.strip().lower()).strip("_")
    if not slug:
        raise ValueError(f"Cannot derive operator slug from empty engName: {eng_name!r}")
    return slug


def canonical_char_id(char_id: str) -> str:
    return ENDMIN_CANONICAL_ID if char_id in ENDMIN_ALIASES else char_id


def resolve_portrait_path(char_id: str) -> str:
    if char_id == ENDMIN_CANONICAL_ID or char_id in ENDMIN_ALIASES:
        return ENDMIN_PORTRAIT
    return f"/images/operators/portrait_{char_id}.png"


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


def _build_url(*parts: str) -> str:
    """Join origin + relative path parts, preserving case and URL-encoding each segment."""
    segments: list[str] = []
    for part in parts:
        for seg in part.strip("/").split("/"):
            if seg:
                segments.append(urllib.parse.quote(seg, safe=""))
    return f"{AKEDATA_ORIGIN}/{'/'.join(segments)}"


def _md5_bytes(data: bytes) -> str:
    return hashlib.md5(data).hexdigest()


def _fetch_resource(
    url: str,
    *,
    timeout: int = 60,
    accept_gzip: bool = True,
    etag: str | None = None,
) -> tuple[int, bytes | None, str | None]:
    """HTTP GET with User-Agent, optional ETag (304), gzip decoding, and bounded backoff retries."""
    headers = {"User-Agent": USER_AGENT}
    if accept_gzip:
        headers["Accept-Encoding"] = "gzip"
    if etag:
        headers["If-None-Match"] = etag

    for attempt in range(1, MAX_HTTP_ATTEMPTS + 1):
        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                raw = resp.read()
                if accept_gzip and (
                    resp.headers.get("Content-Encoding") == "gzip" or raw[:2] == b"\x1f\x8b"
                ):
                    raw = gzip.decompress(raw)
                return resp.status, raw, resp.headers.get("ETag")
        except urllib.error.HTTPError as err:
            if err.code == 304:
                return 304, None, etag
            if err.code in RETRYABLE_HTTP_CODES and attempt < MAX_HTTP_ATTEMPTS:
                time.sleep(0.5 * (2 ** (attempt - 1)))
                continue
            raise
        except (urllib.error.URLError, TimeoutError):
            if attempt < MAX_HTTP_ATTEMPTS:
                time.sleep(0.5 * (2 ** (attempt - 1)))
                continue
            raise
    raise RuntimeError(f"Exhausted retries fetching {url}")


def _load_cached_manifest(meta_dir: pathlib.Path, *, use_cache: bool) -> dict[str, Any]:
    cache_path = meta_dir / "manifest.json"
    cached_doc: dict[str, Any] | None = None
    cached_etag: str | None = None
    if use_cache and cache_path.exists():
        try:
            wrapper = json.loads(cache_path.read_text("utf-8"))
            if isinstance(wrapper, dict) and isinstance(wrapper.get("data"), dict):
                cached_doc = wrapper["data"]
                cached_etag = wrapper.get("etag")
        except Exception:
            cached_doc = None

    status, raw, new_etag = _fetch_resource(
        _build_url(MANIFEST_PATH),
        timeout=30,
        etag=cached_etag if cached_doc is not None else None,
    )
    if status == 304 and cached_doc is not None:
        return cached_doc
    assert raw is not None
    data = json.loads(raw.decode("utf-8"))
    meta_dir.mkdir(parents=True, exist_ok=True)
    cache_path.write_text(
        json.dumps({"etag": new_etag, "data": data}, ensure_ascii=False, separators=(",", ":")),
        "utf-8",
    )
    return data


def _load_slim_asset_index(meta_dir: pathlib.Path, *, use_cache: bool) -> dict[str, Any]:
    """
    Fetch `asset-sync-index.json` using ETag conditional GET and cache only the slim subset
    needed by efkit (TableCfg version metadata + UI sprite image metadata).
    """
    cache_path = meta_dir / "asset-sync-index.slim.json"
    cached_slim: dict[str, Any] | None = None
    cached_etag: str | None = None
    if use_cache and cache_path.exists():
        try:
            loaded = json.loads(cache_path.read_text("utf-8"))
            if isinstance(loaded, dict) and loaded.get("schemaVersion") == 2:
                cached_slim = loaded
                cached_etag = loaded.get("etag")
        except Exception:
            cached_slim = None

    status, raw, new_etag = _fetch_resource(
        _build_url(ASSET_INDEX_PATH),
        timeout=60,
        etag=cached_etag if cached_slim is not None else None,
    )
    if status == 304 and cached_slim is not None:
        return cached_slim
    assert raw is not None
    full = json.loads(raw.decode("utf-8"))

    tcd_versions = {}
    for ver_id, ver_obj in (full.get("tableCfgData", {}).get("versions") or {}).items():
        if not isinstance(ver_obj, dict):
            continue
        tcd_versions[ver_id] = {
            "root": str(ver_obj.get("root") or "").strip("/"),
            "files": {
                fname: {"size": int(fmeta.get("size", 0)), "md5": str(fmeta.get("md5") or "")}
                for fname, fmeta in (ver_obj.get("files") or {}).items()
                if isinstance(fmeta, dict)
            },
        }

    images_ds = full.get("datasets", {}).get("images") or {}
    images_root = str(images_ds.get("root") or DEFAULT_IMAGES_ROOT).strip("/")
    sprite_prefix = f"{SPRITE_SUBPATH}/"
    sprite_files = {
        rel_path: {"size": int(fmeta.get("size", 0)), "md5": str(fmeta.get("md5") or "")}
        for rel_path, fmeta in (images_ds.get("files") or {}).items()
        if rel_path.startswith(sprite_prefix) and isinstance(fmeta, dict)
    }

    slim = {
        "schemaVersion": int(full.get("schemaVersion", 2)),
        "etag": new_etag,
        "revision": full.get("revision"),
        "updatedAt": full.get("updatedAt"),
        "tableCfgVersions": tcd_versions,
        "imagesRoot": images_root,
        "spriteFiles": sprite_files,
    }
    meta_dir.mkdir(parents=True, exist_ok=True)
    cache_path.write_text(json.dumps(slim, ensure_ascii=False, separators=(",", ":")), "utf-8")
    return slim


def _resolve_manifest_version(
    manifest: dict[str, Any],
    requested_version: str | None = None,
) -> tuple[str, str]:
    target = (
        requested_version or os.environ.get("EFKIT_TABLE_VERSION") or DEFAULT_TABLE_VERSION
    ).strip()
    if target == "latest":
        target = str(manifest["latest"]).strip()

    for row in manifest.get("versions") or []:
        if isinstance(row, dict) and str(row.get("id", "")).strip() == target:
            rel_path = str(row.get("tableCfgPath") or "").strip("/")
            if not rel_path:
                raise ValueError(f"Manifest entry for {target!r} has empty tableCfgPath")
            return target, rel_path

    raise KeyError(
        f"Version {target!r} not found in manifest.json (latest={manifest.get('latest')!r})"
    )


def _make_translator(i18n_table: dict[str, str]) -> Callable[[Any], str]:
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


@dataclass(frozen=True)
class ForesightDataset:
    """Unreleased foresight operators & weapons shared by planner and essence."""

    operators: dict[str, dict[str, Any]]
    weapons: dict[str, dict[str, Any]]


class AkeDataSource:
    """Single per-run source of truth for AKEData TableCfg tables, derived metadata, and sprites."""

    def __init__(
        self,
        *,
        version: str | None = None,
        cache_dir: pathlib.Path | None = None,
        use_cache: bool = True,
        strict: bool = False,
    ) -> None:
        env_cache = os.environ.get("EFKIT_TABLECFG_CACHE")
        meta_dir = (
            (cache_dir or pathlib.Path(env_cache)) / "_meta"
            if (cache_dir is not None or env_cache)
            else DEFAULT_CACHE_ROOT / "_meta"
        )
        manifest = _load_cached_manifest(meta_dir, use_cache=use_cache)
        self.version, self.table_cfg_path = _resolve_manifest_version(manifest, version)
        self.table_base = _build_url(self.table_cfg_path)

        asset_index = _load_slim_asset_index(meta_dir, use_cache=use_cache)
        ver_index = asset_index.get("tableCfgVersions", {}).get(self.version)
        if isinstance(ver_index, dict) and ver_index.get("root") == self.table_cfg_path:
            self._table_files: dict[str, dict[str, Any]] = ver_index.get("files") or {}
            self.index_matched = True
        else:
            self._table_files = {}
            self.index_matched = False

        self.images_root: str = str(asset_index.get("imagesRoot") or DEFAULT_IMAGES_ROOT).strip("/")
        self._sprite_files: dict[str, dict[str, Any]] = asset_index.get("spriteFiles") or {}

        if cache_dir is not None:
            self.cache_dir = cache_dir
        elif env_cache:
            self.cache_dir = pathlib.Path(env_cache)
        else:
            self.cache_dir = DEFAULT_CACHE_ROOT / self.version.replace("@", "_")
        self.use_cache = use_cache
        self.strict = strict
        self._table_lock = threading.Lock()
        self._tables: dict[str, Any] = {}
        self._sprite_queue: dict[pathlib.Path, tuple[str, str]] = {}
        self._foresight_overrides = _load_foresight_overrides()
        self._stale_overrides: set[str] = set()
        self._unresolved_foresight: set[str] = set()
        self._warnings: list[str] = []

    def record_warning(self, message: str) -> None:
        self._warnings.append(message)
        print(f"WARN: {message}")

    @property
    def warnings(self) -> tuple[str, ...]:
        return tuple(self._warnings)

    @property
    def stale_overrides(self) -> tuple[str, ...]:
        return tuple(sorted(self._stale_overrides))

    def table(self, name: str) -> Any:
        cached_mem = self._tables.get(name)
        if cached_mem is not None:
            return cached_mem

        fname = f"{name}.json"
        expected = self._table_files.get(fname)
        disk_path = self.cache_dir / fname

        data = None
        if self.use_cache and disk_path.exists():
            raw_disk = disk_path.read_bytes()
            if expected is not None:
                if (
                    len(raw_disk) == expected["size"]
                    and (not expected["md5"] or _md5_bytes(raw_disk) == expected["md5"])
                ):
                    data = json.loads(raw_disk.decode("utf-8"))
            elif len(raw_disk) > 20:
                data = json.loads(raw_disk.decode("utf-8"))

        if data is None:
            _, raw, _ = _fetch_resource(_build_url(self.table_cfg_path, fname))
            assert raw is not None
            if expected is not None and expected["md5"]:
                actual_md5 = _md5_bytes(raw)
                if actual_md5 != expected["md5"]:
                    raise ValueError(
                        f"MD5 mismatch for {fname}: expected {expected['md5']}, got {actual_md5}"
                    )
            self.cache_dir.mkdir(parents=True, exist_ok=True)
            disk_path.write_bytes(raw)
            data = json.loads(raw.decode("utf-8"))

        with self._table_lock:
            self._tables.setdefault(name, data)
            return self._tables[name]

    def prefetch(self, *names: str) -> None:
        missing = [n for n in dict.fromkeys(names) if n not in self._tables]
        if not missing:
            return
        with concurrent.futures.ThreadPoolExecutor(max_workers=min(8, len(missing))) as pool:
            list(pool.map(self.table, missing))

    @cached_property
    def tr_zh(self) -> Callable[[Any], str]:
        return _make_translator(self.table("I18nTextTable_CN"))

    @cached_property
    def tr_en(self) -> Callable[[Any], str]:
        return _make_translator(self.table("I18nTextTable_EN"))

    def resolve_text(self, obj: Any, *, lang: str = "zh") -> str:
        """Translate a TableCfg i18n ref, returning '' for missing or placeholder strings ('未知', 'Unknown')."""
        tr = self.tr_zh if lang == "zh" else self.tr_en
        text = tr(obj).strip()
        return "" if is_placeholder_text(text) else text

    def override_keys(self, category: str) -> tuple[str, ...]:
        return tuple(self._foresight_overrides.get(category, {}).keys())

    def resolve_foresight_fallback(
        self,
        category: str,
        key: str,
        *,
        resolved_in_table: bool,
        report_missing: bool = True,
    ) -> dict[str, Any] | None:
        """
        Look up a temporary foresight fallback from `scripts/foresight-overrides.json`.
        Official TableCfg always wins: when `resolved_in_table` is True and an override still
        exists, it is recorded as stale so `report_foresight_status()` flags it for removal.
        """
        ov = self._foresight_overrides.get(category, {}).get(key)
        if resolved_in_table:
            if ov is not None:
                self._stale_overrides.add(f"{category}.{key}")
            return None
        if ov is not None:
            return ov
        if report_missing:
            self._unresolved_foresight.add(f"{category}.{key}")
        return None

    def report_foresight_status(self) -> None:
        if self._stale_overrides:
            items = ", ".join(sorted(self._stale_overrides))
            print(
                "NOTE: Stale foresight overrides now resolved by official TableCfg "
                f"(safe to remove from {FORESIGHT_OVERRIDES_JSON.name}): {items}"
            )
        if self._unresolved_foresight:
            items = ", ".join(sorted(self._unresolved_foresight))
            print(
                "NOTE: Unresolved foresight entries using generic placeholders "
                f"(add to {FORESIGHT_OVERRIDES_JSON.name} if announced): {items}"
            )

    @cached_property
    def identities(self) -> dict[str, dict[str, Any]]:
        """Canonical live playable operators built from operator-identity.json + CharacterTable."""
        raw = json.loads(OPERATOR_IDENTITY_JSON.read_text("utf-8"))
        manifest = raw.get("operators")
        if not isinstance(manifest, list) or not manifest:
            raise ValueError(f"Invalid operator manifest: {OPERATOR_IDENTITY_JSON}")

        self.prefetch(
            "CharacterTable",
            "GachaCharPoolTable",
            "GachaCharPoolContentTable",
            "I18nTextTable_CN",
        )
        char_tbl = self.table("CharacterTable")
        char_pools = self.table("GachaCharPoolTable")
        char_pool_contents = self.table("GachaCharPoolContentTable")
        tr = self.tr_zh

        standard_chars: set[str] = set()
        limited_up_chars: set[str] = set()
        for pool_id, pool in char_pools.items():
            ptype = pool.get("type")
            if ptype == 2:
                for row in (char_pool_contents.get(pool_id) or {}).get("list") or []:
                    cid_row = row.get("charId")
                    if cid_row:
                        standard_chars.add(canonical_char_id(str(cid_row)))
            elif ptype in (0, 3, 4):
                for cid_up in pool.get("upCharIds") or []:
                    limited_up_chars.add(canonical_char_id(str(cid_up)))

        raw_by_id: dict[str, dict[str, Any]] = {}

        for entry in manifest:
            cid = canonical_char_id(entry["charId"])
            if cid in raw_by_id:
                raise ValueError(f"Duplicate charId in operator-identity.json: {cid}")
            crow = char_tbl.get(cid)
            if not crow:
                raise KeyError(f"Operator {cid} from operator-identity.json missing in CharacterTable")
            zh_name = sanitize_no_middot(tr(crow.get("name")))
            raw_en = crow.get("engName")
            if not isinstance(raw_en, str) or not raw_en.strip():
                raise ValueError(f"Operator {cid} missing engName in CharacterTable")
            en_name = sanitize_no_middot(raw_en)
            slug = entry["slug"]
            derived_slug = eng_name_to_slug(en_name)
            if slug != derived_slug:
                raise ValueError(
                    f"Slug mismatch for {cid}: manifest={slug!r} vs engName={en_name!r} ({derived_slug!r})"
                )
            if cid == ENDMIN_CANONICAL_ID:
                op_obtain_source = "starter"
            elif cid in standard_chars:
                op_obtain_source = "standard"
            elif cid in limited_up_chars:
                op_obtain_source = "limited"
            else:
                op_obtain_source = "activity"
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
                "obtainSource": op_obtain_source,
                "aliases": list(entry.get("aliases", [])),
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

    @cached_property
    def weapons_meta(self) -> dict[str, Any]:
        """Single source of truth for live weapons and per-operator weapon recommendations."""
        self.prefetch(
            "CharacterTable",
            "CharGrowthTable",
            "CharWpnRecommendTable",
            "GachaWeaponPoolTable",
            "WeaponBasicTable",
            "ItemTable",
            "I18nTextTable_CN",
            "I18nTextTable_EN",
        )
        growth_tbl = self.table("CharGrowthTable")
        wpn_rec = self.table("CharWpnRecommendTable")
        wpn_pools = self.table("GachaWeaponPoolTable")
        wpn_basic = self.table("WeaponBasicTable")
        item_tbl = self.table("ItemTable")
        tr_zh = self.tr_zh
        tr_en = self.tr_en

        limited_up_weapons: set[str] = set()
        constant_up_weapons: set[str] = set()
        for pool_id, pool in wpn_pools.items():
            target_set = (
                constant_up_weapons
                if str(pool_id).startswith("weaponbox_constant")
                else limited_up_weapons
            )
            for wid in pool.get("upWeaponIds") or []:
                target_set.add(wid)

        used_weapons: set[str] = set()
        operator_weapons: dict[str, dict[str, Any]] = {}
        sig_ops_by_wpn: dict[str, list[str]] = {}
        rec_ops_by_wpn: dict[str, list[str]] = {}

        for cid in self.identities.keys():
            cg = growth_tbl.get(cid, {})
            rec_entry = wpn_rec.get(cid, {})
            rec_ids: list[str] = []
            for key in ("weaponIds1", "weaponIds2", "weaponIds3"):
                for wid in rec_entry.get(key, []) or []:
                    if wid in wpn_basic and wid not in rec_ids:
                        rec_ids.append(wid)
                        used_weapons.add(wid)
            def_wpn = cg.get("defaultWeaponId", "")
            if def_wpn in wpn_basic:
                used_weapons.add(def_wpn)
            else:
                def_wpn = ""

            operator_weapons[cid] = {"recommended": rec_ids, "default": def_wpn}
            for idx, wid in enumerate(rec_ids):
                rec_ops_by_wpn.setdefault(wid, []).append(cid)
                if idx == 0:
                    sig_ops_by_wpn.setdefault(wid, []).append(cid)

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
            obtain_ways = set(it.get("obtainWayIds") or [])
            if wid in limited_up_weapons:
                obtain_source = "limited_signature"
            elif wid in constant_up_weapons:
                obtain_source = "standard_signature"
            elif "item_obtain_bp" in obtain_ways:
                obtain_source = "battle_pass"
            elif "item_obtain_activity" in obtain_ways:
                obtain_source = "activity"
            elif "item_obtain_explore" in obtain_ways:
                obtain_source = "explore"
            elif "item_obtain_payshop_weapon" in obtain_ways:
                obtain_source = "standard"
            else:
                msg = (
                    f"Cannot classify obtainSource for weapon {wid} ({wname}): "
                    f"obtainWayIds={sorted(obtain_ways)}"
                )
                if self.strict:
                    raise ValueError(msg)
                self.record_warning(f"{msg}; defaulting to 'standard'")
                obtain_source = "standard"
            weapons_out[wid] = {
                "id": wid,
                "name": wname,
                "enName": wen_name,
                "rarity": rarity,
                "weaponType": int(w.get("weaponType", 1)),
                "icon": f"/images/weapons/{wid}.png",
                "obtainSource": obtain_source,
                "signatureFor": sig_ops_by_wpn.get(wid, []),
                "recommendedFor": rec_ops_by_wpn.get(wid, []),
            }

        return {
            "version": self.version,
            "weapons": weapons_out,
            "operatorWeapons": operator_weapons,
        }

    @cached_property
    def foresight(self) -> ForesightDataset:
        """Unreleased foresight operators & weapons decoded once for planner and essence."""
        self.prefetch(
            "CharacterTable",
            "WeaponBasicTable",
            "ForesightCharGrowthTable",
            "ForesightWeaponTable",
            "ForesightWeaponGemwishlistTable",
            "I18nTextTable_CN",
            "I18nTextTable_EN",
        )
        chars = self.table("CharacterTable")
        wb = self.table("WeaponBasicTable")
        fs_chars = self.table("ForesightCharGrowthTable")
        fs_wpns = self.table("ForesightWeaponTable")
        fs_gem = self.table("ForesightWeaponGemwishlistTable")

        for cid in self.override_keys("operators"):
            if cid in chars:
                self.resolve_foresight_fallback("operators", cid, resolved_in_table=True)
        for wid in self.override_keys("weapons"):
            if wid in wb:
                self.resolve_foresight_fallback("weapons", wid, resolved_in_table=True)

        owners_by_weapon: dict[str, list[dict[str, str]]] = {}
        inferred_source_by_weapon: dict[str, str] = {}
        operators: dict[str, dict[str, Any]] = {}
        for cid, fc in sorted(fs_chars.items()):
            if cid in chars:
                continue
            table_zh = self.resolve_text(fc.get("name"))
            ov = self.resolve_foresight_fallback("operators", cid, resolved_in_table=bool(table_zh))
            cname = table_zh or sanitize_no_middot((ov or {}).get("name") or "") or cid
            table_en = self.resolve_text(fc.get("name"), lang="en")
            cen_name = table_en or sanitize_no_middot((ov or {}).get("enName") or "") or cname
            portrait = resolve_portrait_path(cid)
            owner_ref = {"id": cid, "name": cname, "portrait": portrait}
            op_rarity = int(fc.get("rarity", 6))
            raw_wpn_ids = list(fc.get("weaponIds") or [])
            for wid in raw_wpn_ids:
                owners_by_weapon.setdefault(wid, []).append(owner_ref)
            if op_rarity == 6:
                unreleased_6_wpns = [
                    wid
                    for wid in raw_wpn_ids
                    if wid in fs_wpns
                    and wid not in wb
                    and int(fs_wpns[wid].get("rarity", 6)) == 6
                ]
                if len(unreleased_6_wpns) >= 1:
                    inferred_source_by_weapon.setdefault(
                        unreleased_6_wpns[0], "limited_signature"
                    )
                if len(unreleased_6_wpns) >= 2:
                    inferred_source_by_weapon.setdefault(
                        unreleased_6_wpns[1], "battle_pass"
                    )
            operators[cid] = {
                "id": cid,
                "name": cname,
                "enName": cen_name,
                "portrait": portrait,
                "rarity": op_rarity,
                "element": str(fc.get("charTypeId") or ""),
                "profession": int(fc.get("profession", 0)),
                "weaponIds": raw_wpn_ids,
                "stageMaterials": fc.get("stageMaterials") or {},
            }

        weapons: dict[str, dict[str, Any]] = {}
        for wid, fw in sorted(fs_wpns.items()):
            if wid in wb:
                continue
            gem_row = fs_gem.get(wid, {})
            table_zh = self.resolve_text(fw.get("name")) or self.resolve_text(gem_row.get("name"))
            ov = self.resolve_foresight_fallback("weapons", wid, resolved_in_table=bool(table_zh))
            wname = table_zh or sanitize_no_middot((ov or {}).get("name") or "") or wid
            table_en = self.resolve_text(fw.get("name"), lang="en") or self.resolve_text(
                gem_row.get("name"), lang="en"
            )
            wen_name = table_en or sanitize_no_middot((ov or {}).get("enName") or "") or wname
            icon_id = fw.get("iconId") or gem_row.get("iconId") or wid
            merged_tags = list(
                dict.fromkeys(
                    [
                        *(gem_row.get("gemTagIds") or []),
                        *(fw.get("gemTagIds") or []),
                    ]
                )
            )
            obtain_source = (
                (ov or {}).get("obtainSource")
                or inferred_source_by_weapon.get(wid)
            )
            weapons[wid] = {
                "id": wid,
                "name": wname,
                "enName": wen_name,
                "rarity": int(fw.get("rarity", gem_row.get("rarity", 6))),
                "weaponType": int(fw.get("wpnType", gem_row.get("wpnType", 1))),
                "icon": f"/images/weapons/{wid}.png",
                "iconId": icon_id,
                **({"obtainSource": obtain_source} if obtain_source else {}),
                "stageMaterials": fw.get("stageMaterials") or {},
                "gemTagIds": merged_tags,
                "gemRow": gem_row,
                "specialtySkillFallback": sanitize_no_middot((ov or {}).get("specialtySkill") or ""),
                "owners": owners_by_weapon.get(wid, []),
            }

        return ForesightDataset(operators=operators, weapons=weapons)

    def queue_sprite(self, sprite_dir: str, icon_id: str, dest: pathlib.Path) -> None:
        clean_id = (icon_id or "").strip()
        if clean_id and dest not in self._sprite_queue:
            self._sprite_queue[dest] = (sprite_dir, clean_id)

    def flush_sprites(self) -> tuple[int, int]:
        if not self._sprite_queue:
            return (0, 0)
        pending: list[tuple[str, str, pathlib.Path]] = []
        existing = 0
        for dest, (sprite_dir, icon_id) in self._sprite_queue.items():
            if dest.exists() and dest.stat().st_size > 100:
                existing += 1
            else:
                pending.append((sprite_dir, icon_id, dest))

        total = len(self._sprite_queue)
        self._sprite_queue.clear()
        if not pending:
            return (existing, total)

        def fetch_one(task: tuple[str, str, pathlib.Path]) -> bool:
            sprite_dir, icon_id, dest = task
            rel_path = f"{SPRITE_SUBPATH}/{sprite_dir}/{icon_id}.png"
            expected = self._sprite_files.get(rel_path)
            if expected is None and self.index_matched:
                print(f"WARN: sprite missing from asset-sync-index.json: {sprite_dir}/{icon_id}")
                return False
            url = _build_url(self.images_root, rel_path)
            try:
                _, data, _ = _fetch_resource(url, timeout=30, accept_gzip=False)
                if data is None or data[:8] != b"\x89PNG\r\n\x1a\n":
                    print(f"WARN: invalid PNG response for {sprite_dir}/{icon_id}")
                    return False
                if expected is not None and expected["md5"] and _md5_bytes(data) != expected["md5"]:
                    print(f"WARN: MD5 mismatch for sprite {sprite_dir}/{icon_id}")
                    return False
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
                return True
            except Exception as err:
                print(f"WARN: failed sprite {sprite_dir}/{icon_id}: {err}")
                return False

        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            fetched = sum(pool.map(fetch_one, pending))
        return (existing + fetched, total)
