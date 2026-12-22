import { clampInt } from "#lib/utils/math";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import {
  ensurePlannerCatalog,
  getPlannerCatalog,
  getPlannerOperator,
} from "#lib/domains/planner/catalog";
import { minBreakForLevel } from "#lib/domains/planner/constants";
import { scanImageWithTemplates } from "./detector";
import { readBadgeNumber } from "./ocr-digits";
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
  countConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
}

export interface RecognizedRosterHit {
  operatorId: OperatorId;
  rarity: number;
  level: number;
  elite: number;
  levelConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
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

      const parsed = readBadgeNumber(
        workCanvas,
        det.x - det.size * 0.12,
        det.y + det.size * 0.68,
        det.size * 1.24,
        det.size * 0.8,
        99_999,
      );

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

      const prev = byItem.get(item.id);
      if (!prev || det.score > prev.matchScore) {
        byItem.set(item.id, {
          itemId: item.id,
          name: item.name,
          icon: item.icon,
          rarity: item.rarity,
          unit,
          count: parsed.value ?? 1,
          countConfidence: parsed.confidence,
          matchScore: det.score,
          cropDataUrl,
          selected: true,
        });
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
      const level = parsedLv.value ?? 80;
      const elite = level >= 80 ? 4 : minBreakForLevel(level);

      const cropDataUrl = await cropToDataUrl(
        workCanvas,
        det.x - det.size * 0.14,
        det.y - det.size * 0.08,
        det.size * 1.28,
        det.size * 1.85,
      );

      const prev = byOp.get(op.id);
      if (!prev || det.score > prev.matchScore) {
        byOp.set(op.id, {
          operatorId: op.id,
          rarity: op.rarity,
          level,
          elite,
          levelConfidence: parsedLv.confidence,
          matchScore: det.score,
          cropDataUrl,
          selected: true,
        });
      }
    }
    onProgress?.({ phase: "scanning", completed: i + 1, total: list.length });
  }

  return [...byOp.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}
