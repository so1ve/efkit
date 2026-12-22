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
import { getItemTemplates, getOperatorTemplates } from "./templates";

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
  operatorName: string;
  rarity: number;
  level: number;
  elite: number;
  levelConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
}

function cropToDataUrl(
  canvas: HTMLCanvasElement,
  x: number,
  y: number,
  w: number,
  h: number,
): string {
  const sx = Math.max(0, Math.round(x));
  const sy = Math.max(0, Math.round(y));
  const sw = clampInt(w, 1, canvas.width - sx, 1);
  const sh = clampInt(h, 1, canvas.height - sy, 1);
  const out = document.createElement("canvas");
  out.width = sw;
  out.height = sh;
  out.getContext("2d")!.drawImage(canvas, sx, sy, sw, sh, 0, 0, sw, sh);
  return out.toDataURL("image/png");
}

function toFileList(files: File | readonly File[]): readonly File[] {
  return Array.isArray(files) ? files : [files as File];
}

export async function scanInventoryScreenshot(
  files: File | readonly File[],
): Promise<RecognizedInventoryHit[]> {
  await ensurePlannerCatalog();
  const catalog = getPlannerCatalog();
  const templates = await getItemTemplates();
  const byItem = new Map<string, RecognizedInventoryHit>();

  for (const file of toFileList(files)) {
    const { workCanvas, detections } = await scanImageWithTemplates(
      file,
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

      const cropDataUrl = cropToDataUrl(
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
  }

  return [...byItem.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}

export async function scanRosterScreenshot(
  files: File | readonly File[],
): Promise<RecognizedRosterHit[]> {
  await ensurePlannerCatalog();
  const templates = await getOperatorTemplates();
  const byOp = new Map<OperatorId, RecognizedRosterHit>();

  for (const file of toFileList(files)) {
    const { workCanvas, detections } = await scanImageWithTemplates(
      file,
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

      const cropDataUrl = cropToDataUrl(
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
          operatorName: op.name,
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
  }

  return [...byOp.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore,
  );
}
