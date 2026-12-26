import { clampInt } from "#lib/utils/math";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import {
  ensurePlannerCatalog,
  getPlannerCatalog,
  getPlannerOperator,
} from "#lib/domains/planner/catalog";
import { minBreakForLevel } from "#lib/domains/planner/constants";
import { scanImageWithTemplates } from "./detector";
import { readBadgeNumber, type BadgeNumberResult } from "./ocr-digits";
import {
  areItemTemplatesCached,
  areOperatorTemplatesCached,
  getItemTemplates,
  getOperatorTemplates,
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

export function inventoryHitQuality(
  hit: Pick<RecognizedInventoryHit, "countRecognized" | "countConfidence">,
): number {
  return (hit.countRecognized ? 2 : 0) + (hit.countConfidence === "high" ? 1 : 0);
}

export function isBetterInventoryHit(
  candidate: Pick<
    RecognizedInventoryHit,
    "countRecognized" | "countConfidence" | "matchScore"
  >,
  existing: Pick<
    RecognizedInventoryHit,
    "countRecognized" | "countConfidence" | "matchScore"
  >,
): boolean {
  const candQ = inventoryHitQuality(candidate);
  const prevQ = inventoryHitQuality(existing);
  return candQ !== prevQ ? candQ > prevQ : candidate.matchScore > existing.matchScore;
}

export function rosterHitQuality(
  hit: Pick<RecognizedRosterHit, "levelRecognized" | "levelConfidence">,
): number {
  return (hit.levelRecognized ? 2 : 0) + (hit.levelConfidence === "high" ? 1 : 0);
}

export function isBetterRosterHit(
  candidate: Pick<
    RecognizedRosterHit,
    "levelRecognized" | "levelConfidence" | "matchScore"
  >,
  existing: Pick<
    RecognizedRosterHit,
    "levelRecognized" | "levelConfidence" | "matchScore"
  >,
): boolean {
  const candQ = rosterHitQuality(candidate);
  const prevQ = rosterHitQuality(existing);
  return candQ !== prevQ ? candQ > prevQ : candidate.matchScore > existing.matchScore;
}

export function mergeInventoryHits(
  existing: readonly RecognizedInventoryHit[],
  incoming: readonly RecognizedInventoryHit[],
): RecognizedInventoryHit[] {
  const map = new Map(existing.map((h) => [h.itemId, h]));
  for (const h of incoming) {
    const prev = map.get(h.itemId);
    if (!prev) {
      map.set(h.itemId, h);
      continue;
    }
    if (prev.userEdited) {
      continue;
    }
    if (!h.countRecognized) {
      if (prev.countRecognized || prev.selected || h.matchScore <= prev.matchScore) {
        continue;
      }
      map.set(h.itemId, {
        ...h,
        count: prev.count,
        selected: prev.selected,
      });
      continue;
    }
    if (isBetterInventoryHit(h, prev)) {
      map.set(h.itemId, h);
    }
  }
  return [...map.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}

export function mergeRosterHits(
  existing: readonly RecognizedRosterHit[],
  incoming: readonly RecognizedRosterHit[],
): RecognizedRosterHit[] {
  const map = new Map(existing.map((h) => [h.operatorId, h]));
  for (const h of incoming) {
    const prev = map.get(h.operatorId);
    if (!prev) {
      map.set(h.operatorId, h);
      continue;
    }
    if (prev.userEdited) {
      continue;
    }
    if (!h.levelRecognized) {
      if (prev.levelRecognized || prev.selected || h.matchScore <= prev.matchScore) {
        continue;
      }
      map.set(h.operatorId, {
        ...h,
        level: prev.level,
        elite: prev.elite,
        selected: prev.selected,
      });
      continue;
    }
    if (isBetterRosterHit(h, prev)) {
      map.set(h.operatorId, h);
    }
  }
  return [...map.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}

export interface ResolvedInventoryBadge {
  count: number;
  countRecognized: boolean;
  countConfidence: "high" | "low";
  selected: boolean;
}

export interface ResolvedRosterBadge {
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
export function resolveTcredsBadgeValue(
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
export function resolveInventoryBadgeValue(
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
export function resolveRosterLevelBadge(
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

export async function scanInventoryScreenshot(
  files: Blob | readonly Blob[],
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<RecognizedInventoryHit[]> {
  const list = toBlobList(files);
  if (list.length === 0) return [];

  if (!areItemTemplatesCached()) {
    onProgress?.({ phase: "templates", completed: 0, total: list.length });
  }
  await ensurePlannerCatalog();
  const catalog = getPlannerCatalog();
  const templates = await getItemTemplates();
  const byItem = new Map<string, RecognizedInventoryHit>();

  for (let i = 0; i < list.length; i++) {
    onProgress?.({ phase: "scanning", completed: i, total: list.length });
    const { workCanvas, detections } = await scanImageWithTemplates(
      list[i],
      templates,
      false,
    );
    for (const det of detections) {
      const item = catalog.items[det.templateId];
      if (!item) continue;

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

      const candidate: RecognizedInventoryHit = {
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
      const prev = byItem.get(item.id);
      if (!prev || isBetterInventoryHit(candidate, prev)) {
        byItem.set(item.id, candidate);
      }
    }
    onProgress?.({ phase: "scanning", completed: i + 1, total: list.length });
  }

  return [...byItem.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}

export async function scanRosterScreenshot(
  files: Blob | readonly Blob[],
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<RecognizedRosterHit[]> {
  const list = toBlobList(files);
  if (list.length === 0) return [];

  if (!areOperatorTemplatesCached()) {
    onProgress?.({ phase: "templates", completed: 0, total: list.length });
  }
  await ensurePlannerCatalog();
  const templates = await getOperatorTemplates();
  const byOp = new Map<OperatorId, RecognizedRosterHit>();

  for (let i = 0; i < list.length; i++) {
    onProgress?.({ phase: "scanning", completed: i, total: list.length });
    const { workCanvas, detections } = await scanImageWithTemplates(
      list[i],
      templates,
      true,
    );
    for (const det of detections) {
      const op = getPlannerOperator(det.templateId);
      if (!op) continue;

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

      const candidate: RecognizedRosterHit = {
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
      const prev = byOp.get(op.id);
      if (!prev || isBetterRosterHit(candidate, prev)) {
        byOp.set(op.id, candidate);
      }
    }
    onProgress?.({ phase: "scanning", completed: i + 1, total: list.length });
  }

  return [...byOp.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}
