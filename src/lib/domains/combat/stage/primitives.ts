import { getStageImageUrl } from "#lib/utils/assets/urls";
import { clamp } from "#lib/utils/math";
import { getCombatOperator } from "../catalog";
import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
import type { CombatElement, OperatorCombatLoadout } from "../types";

export interface ElemPalette {
  core: string;
  mid: string;
  glow: string;
  spark: string;
  dmgText: string;
}

export const ELEM_PALETTES: Record<CombatElement, ElemPalette> = {
  Physical: { core: "#ffffff", mid: "#cbd5e1", glow: "rgba(226, 232, 240, 0.78)", spark: "#f8fafc", dmgText: "#f8fafc" },
  Fire: { core: "#fff7ed", mid: "#ff5a36", glow: "rgba(255, 90, 54, 0.85)", spark: "#fbbf24", dmgText: "#ff6e48" },
  Pulse: { core: "#fefce8", mid: "#facc15", glow: "rgba(250, 204, 21, 0.85)", spark: "#fde047", dmgText: "#facc15" },
  Cryst: { core: "#f0f9ff", mid: "#25d0e4", glow: "rgba(37, 208, 228, 0.85)", spark: "#a5f3fc", dmgText: "#28d7ea" },
  Natural: { core: "#ecfdf5", mid: "#9be13b", glow: "rgba(155, 225, 59, 0.85)", spark: "#d9f99d", dmgText: "#a3e635" },
};

export interface StageTheme {
  bgTop: string;
  bgMid: string;
  bgBot: string;
  accent: string;
  gridColor: string;
  vignetteColor: string;
}

export const DEFAULT_STAGE_THEME: StageTheme = {
  bgTop: "#171a20",
  bgMid: "#22262f",
  bgBot: "#15181e",
  accent: "#ebe028",
  gridColor: "rgba(255, 255, 255, 0.038)",
  vignetteColor: "rgba(14, 16, 20, 0.55)",
};

export interface StageEnemyInfo { id: string; name: string; avatarUrl: string; }

export interface StageGeometry {
  width: number;
  height: number;
  isCompact: boolean;
  centerX: number;
  groundY: number;
  mainHomeX: number;
  bossHomeX: number;
  bossCenterY: number;
  bossX: number;
  bossY: number;
}

export interface StageRenderOptions {
  imageCache?: Map<string, HTMLImageElement>;
  onImageLoad?: () => void;
  reducedMotion?: boolean;
}

export interface StageRenderContext {
  ctx: CanvasRenderingContext2D;
  width: number;
  height: number;
  geometry: StageGeometry;
  frame: PlaybackFrameSnapshot;
  squad: readonly OperatorCombatLoadout[];
  enemy: StageEnemyInfo;
  theme: StageTheme;
  palette: ElemPalette;
  reducedMotion: boolean;
  imageCache: Map<string, HTMLImageElement>;
  activeCasterPos: { x: number; y: number };
  onImageLoad?: () => void;
}

export const DEFAULT_STAGE_IMAGE_CACHE = new Map<string, HTMLImageElement>();

export function withAlpha(hexOrRgb: string, alpha: number): string {
  const a = clamp(alpha, 0, 1).toFixed(3);
  if (hexOrRgb.startsWith("#")) {
    const raw = hexOrRgb.slice(1);
    const full = raw.length === 3 ? raw.split("").map((c) => c + c).join("") : raw;
    if (full.length === 6) {
      return `rgba(${parseInt(full.slice(0, 2), 16)}, ${parseInt(full.slice(2, 4), 16)}, ${parseInt(full.slice(4, 6), 16)}, ${a})`;
    }
  }
  const m = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/.exec(hexOrRgb);
  return m ? `rgba(${m[1]}, ${m[2]}, ${m[3]}, ${a})` : hexOrRgb;
}

export function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number, y: number, w: number, h: number, radius: number,
): void {
  const r = Math.min(radius, w * 0.5, h * 0.5);
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

export function drawPill(
  ctx: CanvasRenderingContext2D,
  opts: {
    cx: number; cy: number; width: number; height: number;
    text: string; fill: string; stroke: string; textColor: string;
    icon?: HTMLImageElement; alpha?: number; radius?: number;
  },
): void {
  const bx = opts.cx - opts.width * 0.5;
  const by = opts.cy - opts.height * 0.5;
  ctx.save();
  if (opts.alpha != null) ctx.globalAlpha *= clamp(opts.alpha, 0, 1);
  drawRoundedRect(ctx, bx, by, opts.width, opts.height, opts.radius ?? 4);
  ctx.fillStyle = opts.fill;
  ctx.fill();
  ctx.strokeStyle = opts.stroke;
  ctx.lineWidth = 1.6;
  ctx.stroke();

  const hasIcon = Boolean(opts.icon && opts.icon.complete && opts.icon.naturalWidth > 0);
  if (hasIcon && opts.icon) ctx.drawImage(opts.icon, bx + 3, by + 2, opts.height - 4, opts.height - 4);
  ctx.fillStyle = opts.textColor;
  ctx.font = "800 10.5px Inter, sans-serif";
  ctx.textAlign = hasIcon ? "left" : "center";
  ctx.textBaseline = "middle";
  ctx.fillText(opts.text, hasIcon ? bx + opts.height + 1 : opts.cx, opts.cy + 0.5);
  ctx.restore();
}

export function drawClippedAvatar(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | undefined,
  cx: number, cy: number, radius: number,
  borderColor: string, borderWidth: number, fallbackChar: string, alpha = 1,
): void {
  ctx.save();
  ctx.globalAlpha *= clamp(alpha, 0, 1);
  ctx.beginPath();
  ctx.arc(cx, cy, radius, 0, Math.PI * 2);
  ctx.fillStyle = "#22252c";
  ctx.fill();
  if (img && img.complete && img.naturalWidth > 0) {
    ctx.save();
    ctx.clip();
    ctx.drawImage(img, cx - radius, cy - radius, radius * 2, radius * 2);
    ctx.restore();
  } else if (fallbackChar) {
    ctx.fillStyle = "#e5e7eb";
    ctx.font = `700 ${Math.round(radius * 0.85)}px Inter, sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(fallbackChar, cx, cy + 1);
  }
  if (borderWidth > 0) {
    ctx.beginPath();
    ctx.arc(cx, cy, radius, 0, Math.PI * 2);
    ctx.strokeStyle = borderColor;
    ctx.lineWidth = borderWidth;
    ctx.stroke();
  }
  ctx.restore();
}

export function drawGlowRing(
  ctx: CanvasRenderingContext2D,
  cx: number, cy: number, rx: number, ry: number, color: string, lineWidth: number,
  opts?: { glowColor?: string; glowBlur?: number; dash?: number[]; rotation?: number; alpha?: number },
): void {
  ctx.save();
  if (opts?.alpha != null) ctx.globalAlpha *= clamp(opts.alpha, 0, 1);
  ctx.strokeStyle = color;
  ctx.lineWidth = lineWidth;
  if (opts?.glowColor) { ctx.shadowColor = opts.glowColor; ctx.shadowBlur = opts.glowBlur ?? 12; }
  if (opts?.dash) ctx.setLineDash(opts.dash);
  ctx.beginPath();
  ctx.ellipse(cx, cy, rx, ry, opts?.rotation ?? 0, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();
}

export function drawGlowStroke(
  ctx: CanvasRenderingContext2D,
  x0: number, y0: number, x1: number, y1: number,
  outerW: number, innerW: number, outerCol: string, innerCol: string,
  glowCol: string, alpha = 1,
): void {
  ctx.save();
  ctx.globalAlpha *= clamp(alpha, 0, 1);
  ctx.shadowColor = glowCol;
  ctx.shadowBlur = 14;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(x0, y0);
  ctx.lineTo(x1, y1);
  ctx.strokeStyle = outerCol;
  ctx.lineWidth = outerW;
  ctx.stroke();
  if (innerW > 0) {
    ctx.strokeStyle = innerCol;
    ctx.lineWidth = innerW;
    ctx.stroke();
  }
  ctx.restore();
}

export function loadStageImage(
  cache: Map<string, HTMLImageElement>,
  logicalOrUrl: string | null | undefined,
  onLoad?: () => void,
): HTMLImageElement | undefined {
  if (!logicalOrUrl) return undefined;
  const resolved = getStageImageUrl(logicalOrUrl) || logicalOrUrl;
  if (!resolved) return undefined;
  const cached = cache.get(resolved);
  if (cached) return cached;
  if (typeof Image === "undefined") return undefined;
  const img = new Image();
  img.decoding = "async";
  if (onLoad) img.onload = () => onLoad();
  img.src = resolved;
  cache.set(resolved, img);
  return img;
}

export function resolveOwnerPalette(
  ownerSlot: number,
  visualTag: string,
  squad: readonly OperatorCombatLoadout[],
): ElemPalette {
  const member = squad[ownerSlot];
  const elem = member ? getCombatOperator(member.operatorId || member.operatorName)?.element : undefined;
  if (elem) return ELEM_PALETTES[elem];
  if (visualTag.includes("water") || visualTag.includes("frost")) return ELEM_PALETTES.Cryst;
  if (visualTag.includes("matrix") || visualTag.includes("nature")) return ELEM_PALETTES.Natural;
  if (visualTag.includes("fire") || visualTag.includes("burn")) return ELEM_PALETTES.Fire;
  if (visualTag.includes("pulse") || visualTag.includes("conduct")) return ELEM_PALETTES.Pulse;
  return ELEM_PALETTES.Physical;
}

export function drawRisingColumn(
  ctx: CanvasRenderingContext2D,
  x: number, groundY: number, width: number, height: number,
  topCol: string, botCol: string, alpha: number,
): void {
  ctx.save();
  ctx.globalAlpha *= clamp(alpha, 0, 1);
  const grad = ctx.createLinearGradient(x, groundY, x, groundY - height);
  grad.addColorStop(0, botCol);
  grad.addColorStop(1, topCol);
  ctx.fillStyle = grad;
  ctx.fillRect(x - width * 0.5, groundY - height, width, height);
  ctx.restore();
}
