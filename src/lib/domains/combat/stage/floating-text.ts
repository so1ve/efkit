import { clamp } from "#lib/utils/math";
import type { CombatElement } from "../types";
import { ELEM_PALETTES, type StageRenderContext } from "./primitives";

export interface FloatingDamageItem {
  value: number;
  element: CombatElement;
  x: number;
  y: number;
  progress: number;
  isHeavy: boolean;
  label?: string;
}

export function formatFloatingDamage(rawValue: number): string {
  const rawInt = Math.max(1, Math.round(rawValue));
  return rawInt >= 1_000_000
    ? `${(rawInt / 10_000).toFixed(1)}万`
    : String(rawInt);
}

export function drawFloatingDamageItem(
  ctx: CanvasRenderingContext2D,
  item: FloatingDamageItem,
): void {
  const p = clamp(item.progress, 0, 1);
  const alpha = Math.max(0, 1 - Math.max(0, p - 0.68) / 0.32);
  if (alpha <= 0.01) return;

  const popY = item.y - p * 15;
  const numText = formatFloatingDamage(item.value);
  const palette = ELEM_PALETTES[item.element];

  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.font = `${
    item.isHeavy ? "800 24px" : "700 18px"
  } 'Barlow Condensed', Inter, sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.lineWidth = 3.8;
  ctx.strokeStyle = "rgba(11, 14, 19, 0.92)";
  ctx.strokeText(numText, item.x, popY);
  ctx.fillStyle = palette.dmgText;
  ctx.fillText(numText, item.x, popY);

  if (item.label) {
    ctx.font = "700 10px Inter, sans-serif";
    ctx.lineWidth = 2.4;
    ctx.strokeText(item.label, item.x, popY - 16);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(item.label, item.x, popY - 16);
  }
  ctx.restore();
}

export function renderStageFloatingText(stage: StageRenderContext): void {
  const { ctx, geometry, frame } = stage;
  const activeBeat = frame.activeBeat;
  const opGuide = frame.operation;
  const beatP = frame.activeBeatLocalProgress;
  if (!activeBeat || !opGuide || frame.liveBeatDamage <= 0 || beatP < 0.2) return;

  drawFloatingDamageItem(ctx, {
    value: frame.liveBeatDamage,
    element: opGuide.actionElement,
    x: geometry.bossX - 5,
    y: geometry.bossY - 36,
    progress: (beatP - 0.2) / 0.8,
    isHeavy: activeBeat.isHeavyFinal,
  });
}
