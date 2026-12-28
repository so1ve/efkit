import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { minBreakForLevel } from "#lib/domains/operators/progression";
import {
  ensurePlannerCatalog,
  getPlannerCatalog,
  getPlannerOperator,
} from "#lib/domains/planner/catalog";
import { clampInt } from "#lib/utils/math";
import { scanImageWithTemplates, type RawDetection } from "./detector";
import { readBadgeNumber, type BadgeNumberResult } from "./ocr-digits";
import {
  areItemTemplatesCached,
  areOperatorTemplatesCached,
  getItemTemplates,
  getOperatorTemplates,
  type MaskedTemplate,
} from "./templates";

export interface VisionScanProgress {
  phase: "templates" | "scanning";
  completed: number;
  total: number;
}

export interface RecognizedInventoryHit {
  itemId: string;
  name: string;
  icon: string;
  rarity: number;
  unit: string;
  count: number;
  countRecognized: boolean;
  countConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
  userEdited?: boolean;
}

export interface RecognizedRosterHit {
  operatorId: OperatorId;
  rarity: number;
  level: number;
  elite: number;
  levelRecognized: boolean;
  levelConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
  userEdited?: boolean;
}

interface HitQualityMetrics {
  recognized: boolean;
  confidence: "high" | "low";
  matchScore: number;
}

interface BaseRecognizedHit {
  rarity: number;
  matchScore: number;
  selected: boolean;
  userEdited?: boolean;
}

function hitQualityScore(metrics: HitQualityMetrics): number {
  return (metrics.recognized ? 2 : 0) + (metrics.confidence === "high" ? 1 : 0);
}

function isBetterHit(
  candidate: HitQualityMetrics,
  existing: HitQualityMetrics,
): boolean {
  const candQ = hitQualityScore(candidate);
  const prevQ = hitQualityScore(existing);
  return candQ !== prevQ ? candQ > prevQ : candidate.matchScore > existing.matchScore;
}

function sortRecognizedHits<THit extends BaseRecognizedHit>(
  hits: Iterable<THit>,
): THit[] {
  return [...hits].sort((a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore);
}

function mergeRecognizedHits<THit extends BaseRecognizedHit, TKey>(
  existing: readonly THit[],
  incoming: readonly THit[],
  getKey: (hit: THit) => TKey,
  getQuality: (hit: THit) => HitQualityMetrics,
  mergeUnrecognizedHigherScore: (incomingHit: THit, prevHit: THit) => THit,
): THit[] {
  const map = new Map(existing.map((h) => [getKey(h), h]));
  for (const h of incoming) {
    const key = getKey(h);
    const prev = map.get(key);
    if (!prev) {
      map.set(key, h);
      continue;
    }
    if (prev.userEdited) {
      continue;
    }
    const candQ = getQuality(h);
    const prevQ = getQuality(prev);
    if (!candQ.recognized) {
      if (prevQ.recognized || prev.selected || h.matchScore <= prev.matchScore) {
        continue;
      }
      map.set(key, mergeUnrecognizedHigherScore(h, prev));
      continue;
    }
    if (isBetterHit(candQ, prevQ)) {
      map.set(key, h);
    }
  }
  return sortRecognizedHits(map.values());
}

const inventoryHitMetrics = (hit: RecognizedInventoryHit): HitQualityMetrics => ({
  recognized: hit.countRecognized,
  confidence: hit.countConfidence,
  matchScore: hit.matchScore,
});

const rosterHitMetrics = (hit: RecognizedRosterHit): HitQualityMetrics => ({
  recognized: hit.levelRecognized,
  confidence: hit.levelConfidence,
  matchScore: hit.matchScore,
});

export function mergeInventoryHits(
  existing: readonly RecognizedInventoryHit[],
  incoming: readonly RecognizedInventoryHit[],
): RecognizedInventoryHit[] {
  return mergeRecognizedHits(
    existing,
    incoming,
    (h) => h.itemId,
    inventoryHitMetrics,
    (h, prev) => ({ ...h, count: prev.count, selected: prev.selected }),
  );
}

export function mergeRosterHits(
  existing: readonly RecognizedRosterHit[],
  incoming: readonly RecognizedRosterHit[],
): RecognizedRosterHit[] {
  return mergeRecognizedHits(
    existing,
    incoming,
    (h) => h.operatorId,
    rosterHitMetrics,
    (h, prev) => ({
      ...h,
      level: prev.level,
      elite: prev.elite,
      selected: prev.selected,
    }),
  );
}

interface ResolvedInventoryBadge {
  count: number;
  countRecognized: boolean;
  countConfidence: "high" | "low";
  selected: boolean;
}

interface ResolvedRosterBadge {
  level: number;
  elite: number;
  levelRecognized: boolean;
  levelConfidence: "high" | "low";
  selected: boolean;
}

/**
 * Converts a scanned T-Creds (`item_gold`) badge into inventory `万` units:
 * - Explicit `万` suffix: already in `万` units.
 * - Raw integer >= 1,000 without suffix (e.g. `25000` -> `2.5` 万): converts raw T-Creds to `万`.
 * - Ambiguous small value `< 1,000` without detected `万` suffix, or unrecognized value:
 *   left unselected with low confidence so the user confirms before writing.
 */
function resolveTcredsBadgeValue(
  parsed: Pick<BadgeNumberResult, "value" | "confidence"> & { unitSuffix?: "wan" | null },
): ResolvedInventoryBadge {
  if (parsed.value === null || !Number.isFinite(parsed.value) || parsed.value < 0) {
    return {
      count: 0,
      countRecognized: false,
      countConfidence: "low",
      selected: false,
    };
  }
  if (parsed.unitSuffix === "wan") {
    return {
      count: Math.round(parsed.value * 10) / 10,
      countRecognized: true,
      countConfidence: parsed.confidence,
      selected: true,
    };
  }
  if (parsed.value >= 1_000) {
    return {
      count: Math.round((parsed.value / 10_000) * 10) / 10,
      countRecognized: true,
      countConfidence: parsed.confidence,
      selected: true,
    };
  }
  return {
    count: Math.round((parsed.value / 10_000) * 10) / 10,
    countRecognized: false,
    countConfidence: "low",
    selected: false,
  };
}

/**
 * Resolves a scanned inventory item badge into count, confidence, and default selection.
 * Unrecognized counts stay unselected by default so existing inventory is never overwritten with `1`.
 */
function resolveInventoryBadgeValue(
  itemId: string,
  parsed: Pick<BadgeNumberResult, "value" | "confidence"> & { unitSuffix?: "wan" | null },
): ResolvedInventoryBadge {
  if (itemId === "item_gold") {
    return resolveTcredsBadgeValue(parsed);
  }
  if (parsed.value === null || !Number.isFinite(parsed.value) || parsed.value < 0) {
    return {
      count: 0,
      countRecognized: false,
      countConfidence: "low",
      selected: false,
    };
  }
  return {
    count: Math.round(parsed.value),
    countRecognized: true,
    countConfidence: parsed.confidence,
    selected: true,
  };
}

/**
 * Resolves a scanned operator card level badge.
 * Unrecognized levels stay unselected with neutral Lv.1 E0 instead of silently defaulting to Lv.80 E4.
 */
function resolveRosterLevelBadge(
  parsed: Pick<BadgeNumberResult, "value" | "confidence">,
): ResolvedRosterBadge {
  if (parsed.value === null || !Number.isFinite(parsed.value) || parsed.value < 1) {
    return {
      level: 1,
      elite: 0,
      levelRecognized: false,
      levelConfidence: "low",
      selected: false,
    };
  }
  const level = clampInt(parsed.value, 1, 90, 1);
  const elite = level >= 80 ? 4 : minBreakForLevel(level);
  return {
    level,
    elite,
    levelRecognized: true,
    levelConfidence: parsed.confidence,
    selected: true,
  };
}

async function blobToDataUrl(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let binary = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return `data:${blob.type || "image/png"};base64,${btoa(binary)}`;
}

async function cropToDataUrl(
  canvas: OffscreenCanvas,
  x: number,
  y: number,
  w: number,
  h: number,
): Promise<string> {
  const sx = Math.max(0, Math.round(x));
  const sy = Math.max(0, Math.round(y));
  const sw = clampInt(w, 1, canvas.width - sx, 1);
  const sh = clampInt(h, 1, canvas.height - sy, 1);
  const out = new OffscreenCanvas(sw, sh);
  out.getContext("2d")!.drawImage(canvas, sx, sy, sw, sh, 0, 0, sw, sh);
  const blob = await out.convertToBlob({ type: "image/png" });
  return blobToDataUrl(blob);
}

function toBlobList(files: Blob | readonly Blob[]): readonly Blob[] {
  return Array.isArray(files) ? files : [files as Blob];
}

async function scanScreenshotsBatch<THit extends BaseRecognizedHit, TKey>(options: {
  files: Blob | readonly Blob[];
  isPortrait: boolean;
  areTemplatesCached: () => boolean;
  loadTemplates: () => Promise<MaskedTemplate[]>;
  getKey: (hit: THit) => TKey;
  getQuality: (hit: THit) => HitQualityMetrics;
  buildHit: (
    det: RawDetection,
    workCanvas: OffscreenCanvas,
  ) => Promise<THit | null>;
  onProgress?: (progress: VisionScanProgress) => void;
}): Promise<THit[]> {
  const list = toBlobList(options.files);
  if (list.length === 0) return [];

  if (!options.areTemplatesCached()) {
    options.onProgress?.({ phase: "templates", completed: 0, total: list.length });
  }
  await ensurePlannerCatalog();
  const templates = await options.loadTemplates();
  const byKey = new Map<TKey, THit>();

  for (let i = 0; i < list.length; i++) {
    options.onProgress?.({ phase: "scanning", completed: i, total: list.length });
    const { workCanvas, detections } = await scanImageWithTemplates(
      list[i],
      templates,
      options.isPortrait,
    );
    for (const det of detections) {
      const candidate = await options.buildHit(det, workCanvas);
      if (!candidate) continue;
      const key = options.getKey(candidate);
      const prev = byKey.get(key);
      if (!prev || isBetterHit(options.getQuality(candidate), options.getQuality(prev))) {
        byKey.set(key, candidate);
      }
    }
    options.onProgress?.({ phase: "scanning", completed: i + 1, total: list.length });
  }

  return sortRecognizedHits(byKey.values());
}

export async function scanInventoryScreenshot(
  files: Blob | readonly Blob[],
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<RecognizedInventoryHit[]> {
  return scanScreenshotsBatch({
    files,
    isPortrait: false,
    areTemplatesCached: areItemTemplatesCached,
    loadTemplates: getItemTemplates,
    getKey: (hit) => hit.itemId,
    getQuality: inventoryHitMetrics,
    onProgress,
    async buildHit(det, workCanvas) {
      const item = getPlannerCatalog().items[det.templateId];
      if (!item) return null;

      const isGold = item.id === "item_gold";
      const parsed = readBadgeNumber(
        workCanvas,
        det.x - det.size * 0.12,
        det.y + det.size * 0.68,
        det.size * 1.24,
        det.size * 0.8,
        isGold ? 99_999_999 : 99_999,
        { detectUnit: isGold },
      );
      const resolved = resolveInventoryBadgeValue(item.id, parsed);
      const cropDataUrl = await cropToDataUrl(
        workCanvas,
        det.x - det.size * 0.1,
        det.y - det.size * 0.06,
        det.size * 1.2,
        det.size * 1.42,
      );
      const unit =
        item.id === "item_gold"
          ? "万"
          : item.category === "currency_exp"
            ? "本"
            : "个";

      return {
        itemId: item.id,
        name: item.name,
        icon: item.icon,
        rarity: item.rarity,
        unit,
        count: resolved.count,
        countRecognized: resolved.countRecognized,
        countConfidence: resolved.countConfidence,
        matchScore: det.score,
        cropDataUrl,
        selected: resolved.selected,
      };
    },
  });
}

export async function scanRosterScreenshot(
  files: Blob | readonly Blob[],
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<RecognizedRosterHit[]> {
  return scanScreenshotsBatch({
    files,
    isPortrait: true,
    areTemplatesCached: areOperatorTemplatesCached,
    loadTemplates: getOperatorTemplates,
    getKey: (hit) => hit.operatorId,
    getQuality: rosterHitMetrics,
    onProgress,
    async buildHit(det, workCanvas) {
      const op = getPlannerOperator(det.templateId);
      if (!op) return null;

      // det is the central 80%x74% portrait face crop; card level footer sits at +0.85..+1.90 of det.size
      const parsedLv = readBadgeNumber(
        workCanvas,
        det.x - det.size * 0.18,
        det.y + det.size * 0.85,
        det.size * 1.36,
        det.size * 1.05,
        90,
      );
      const resolvedLv = resolveRosterLevelBadge(parsedLv);
      const cropDataUrl = await cropToDataUrl(
        workCanvas,
        det.x - det.size * 0.14,
        det.y - det.size * 0.08,
        det.size * 1.28,
        det.size * 1.85,
      );

      return {
        operatorId: op.id,
        rarity: op.rarity,
        level: resolvedLv.level,
        elite: resolvedLv.elite,
        levelRecognized: resolvedLv.levelRecognized,
        levelConfidence: resolvedLv.levelConfidence,
        matchScore: det.score,
        cropDataUrl,
        selected: resolvedLv.selected,
      };
    },
  });
}
