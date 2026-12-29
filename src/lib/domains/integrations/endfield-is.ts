/**
 * Bidirectional adapter for Endfield-IS (Socialist-Sister/Endfield-IS) `#config=<base64url>`
 * share links and configuration payloads.
 */

import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
import type {
  DijiangConfig,
  GrowAllocation,
  MfgKind,
  RosterSolverEntry,
} from "#lib/domains/dijiang/types";
import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { profileRosterToSolverEntries, type ProfileRosterMap } from "#lib/domains/roster/profile";
import { isPlainObject } from "#lib/utils/json";
import { clampInt } from "#lib/utils/math";

export const ENDFIELD_IS_CANONICAL_URL = "https://www.endfieldis.dpdns.org/";
const ENDFIELD_IS_SHARE_VERSION = 2;

/**
 * Verified slug overrides where Endfield-IS differs from EFKit canonical slugs.
 */
const EFKIT_TO_ENDFIELD_IS_SLUG: Partial<Record<OperatorId, string>> = {
  [OPERATOR_ID.chen_qianyu]: "chen",
  [OPERATOR_ID.da_pan]: "dapan",
  [OPERATOR_ID.last_rite]: "last-rite",
  [OPERATOR_ID.zhuang_fangyi]: "zhuang",
  [OPERATOR_ID.argent_flow]: "argent-flow",
};

const ENDFIELD_IS_SLUG_TO_EFKIT: Record<string, OperatorId> = Object.fromEntries(
  Object.entries(EFKIT_TO_ENDFIELD_IS_SLUG).map(([opId, slug]) => [slug, opId as OperatorId]),
);

function toEndfieldIsSlug(opId: OperatorId): string {
  return EFKIT_TO_ENDFIELD_IS_SLUG[opId] ?? OPERATOR_META[opId].slug;
}

function fromEndfieldIsSlug(slug: string): OperatorId | null {
  const key = slug.trim().toLowerCase();
  if (!key) return null;
  if (ENDFIELD_IS_SLUG_TO_EFKIT[key]) return ENDFIELD_IS_SLUG_TO_EFKIT[key]!;
  return resolveOperatorId(key) ?? resolveOperatorId(key.replaceAll("-", "_"));
}

function encodeBase64Url(value: string): string {
  const bytes = new TextEncoder().encode(value);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/u, "");
}

function decodeBase64Url(value: string): string {
  const normalized = value.replaceAll("-", "+").replaceAll("_", "/");
  const padded = normalized.padEnd(Math.ceil(normalized.length / 4) * 4, "=");
  const binary = atob(padded);
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new TextDecoder().decode(bytes);
}

function extractConfigToken(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 65536) return null;

  const hashIdx = trimmed.indexOf("#");
  if (hashIdx >= 0) {
    const hashPart = trimmed.slice(hashIdx + 1);
    const params = new URLSearchParams(hashPart);
    const cfg = params.get("config");
    if (cfg) return cfg.trim();
  }
  if (trimmed.startsWith("config=")) {
    const cfg = new URLSearchParams(trimmed).get("config");
    if (cfg) return cfg.trim();
  }
  if (/^[A-Za-z0-9_-]{16,}$/.test(trimmed)) {
    return trimmed;
  }
  return null;
}

function mapRecipeToMfg(recipe: unknown): MfgKind | null {
  if (recipe === "weapon-inspection-kit" || recipe === "weapon-exp") return "wp_exp";
  if (
    recipe === "advanced-cognitive-carrier" ||
    recipe === "advanced-battle-record" ||
    recipe === "operator-exp"
  ) {
    return "op_exp";
  }
  return null;
}

function mapMfgToRecipe(kind: MfgKind, slotIndex: 0 | 1): string {
  if (kind === "wp_exp") return "weapon-inspection-kit";
  return slotIndex === 0 ? "advanced-cognitive-carrier" : "advanced-battle-record";
}

function dominantGrowCategory(grow: GrowAllocation): "vitrified" | "fungal" | "rare-mineral" {
  if (grow.mineral >= grow.crystal && grow.mineral >= grow.fungus) return "rare-mineral";
  if (grow.fungus >= grow.crystal && grow.fungus >= grow.mineral) return "fungal";
  return "vitrified";
}

function mapGrowthCategoryToAllocation(
  category: unknown,
  maxPlots: number,
): GrowAllocation | null {
  const cap = Math.max(0, maxPlots);
  if (category === "vitrified") return { crystal: cap, fungus: 0, mineral: 0 };
  if (category === "fungal") return { crystal: 0, fungus: cap, mineral: 0 };
  if (category === "rare-mineral") return { crystal: 0, fungus: 0, mineral: cap };
  return null;
}

export interface EndfieldIsImportResult {
  operators: RosterSolverEntry[];
  mfg?: [MfgKind, MfgKind];
  grow?: GrowAllocation;
  unmatchedIds: string[];
  summary: string;
}

export function parseEndfieldIsShare(
  raw: string,
  maxPlots = 9,
): EndfieldIsImportResult | null {
  const token = extractConfigToken(raw);
  if (!token) return null;

  let payload: unknown;
  try {
    payload = JSON.parse(decodeBase64Url(token));
  } catch {
    return null;
  }
  if (!isPlainObject(payload)) return null;
  if ((payload.v !== 1 && payload.v !== ENDFIELD_IS_SHARE_VERSION) || !Array.isArray(payload.o)) {
    return null;
  }

  const promoMap = new Map<string, number>();
  if (Array.isArray(payload.p)) {
    for (const pair of payload.p) {
      if (Array.isArray(pair) && typeof pair[0] === "string") {
        promoMap.set(pair[0], clampInt(pair[1], 0, 4, 4));
      }
    }
  }

  const operators: RosterSolverEntry[] = [];
  const unmatchedIds: string[] = [];
  const seen = new Set<OperatorId>();

  for (const item of payload.o) {
    if (typeof item !== "string") continue;
    const opId = fromEndfieldIsSlug(item);
    if (!opId) {
      unmatchedIds.push(item);
      continue;
    }
    if (seen.has(opId) || opId === OPERATOR_ID.endministrator) continue;
    seen.add(opId);
    operators.push({
      id: opId,
      name: OPERATOR_META[opId].name,
      elite: promoMap.get(item) ?? 4,
    });
  }

  if (operators.length === 0) return null;

  let mfg: [MfgKind, MfgKind] | undefined;
  if (Array.isArray(payload.r) && payload.r.length >= 2) {
    const m0 = mapRecipeToMfg(payload.r[0]);
    const m1 = mapRecipeToMfg(payload.r[1]);
    if (m0 && m1) mfg = [m0, m1];
  }

  const grow = mapGrowthCategoryToAllocation(payload.g, maxPlots) ?? undefined;
  const extras: string[] = [];
  if (mfg) extras.push("制造配方");
  if (grow) extras.push("培养方向");

  return {
    operators,
    ...(mfg ? { mfg } : {}),
    ...(grow ? { grow } : {}),
    unmatchedIds,
    summary:
      extras.length > 0
        ? `已导入 Endfield-IS 分享配置（${operators.length} 名干员与${extras.join("、")}）`
        : `已导入 Endfield-IS 分享配置（${operators.length} 名干员）`,
  };
}

export interface EndfieldIsShareExport {
  token: string;
  url: string;
  operatorCount: number;
}

export function buildEndfieldIsShare(
  roster: Readonly<ProfileRosterMap>,
  dijiangConfig: Readonly<DijiangConfig>,
  shipCatalog: readonly CatalogOperator[],
): EndfieldIsShareExport {
  const entries = profileRosterToSolverEntries(roster, shipCatalog);
  const selected: string[] = [];
  const promotions: Array<[string, number]> = [];
  for (const e of entries) {
    const slug = toEndfieldIsSlug(e.id);
    selected.push(slug);
    if (e.elite !== 4) {
      promotions.push([slug, e.elite]);
    }
  }

  const payload = {
    v: ENDFIELD_IS_SHARE_VERSION,
    m: "a",
    o: selected,
    p: promotions,
    r: [
      mapMfgToRecipe(dijiangConfig.mfg[0], 0),
      mapMfgToRecipe(dijiangConfig.mfg[1], 1),
    ],
    g: dominantGrowCategory(dijiangConfig.grow),
  };

  const token = encodeBase64Url(JSON.stringify(payload));
  return {
    token,
    url: `${ENDFIELD_IS_CANONICAL_URL}#config=${token}`,
    operatorCount: selected.length,
  };
}
