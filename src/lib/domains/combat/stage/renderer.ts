import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
import type { OperatorCombatLoadout } from "../types";
import { renderStageActors } from "./actors";
import { renderStageBackdrop } from "./backdrop";
import { renderStageFloatingText } from "./floating-text";
import { renderStageActionCallout, renderStageEnemyHud } from "./hud";
import {
  DEFAULT_STAGE_IMAGE_CACHE,
  DEFAULT_STAGE_THEME,
  ELEM_PALETTES,
  type StageEnemyInfo,
  type StageGeometry,
  type StageRenderContext,
  type StageRenderOptions,
  type StageTheme,
} from "./primitives";
import { renderStageVfx } from "./vfx";

/**
 * Configures a canvas backing buffer for crisp HiDPI rendering and returns its 2D context.
 */
export function configureStageCanvas(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
): CanvasRenderingContext2D | null {
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  const dpr = Math.min(2.5, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1);
  const targetW = Math.round(width * dpr);
  const targetH = Math.round(height * dpr);
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return ctx;
}

function buildStageGeometry(
  width: number,
  height: number,
  frame: PlaybackFrameSnapshot,
  reducedMotion: boolean,
): StageGeometry {
  const isCompact = width < 600;
  const centerX = width * 0.5;
  const groundY = Math.round(height * (isCompact ? 0.55 : 0.65));
  const mainHomeX = centerX - (isCompact ? 64 : 96);
  const bossHomeX = centerX + (isCompact ? 62 : 88);
  const bossCenterY = groundY - (isCompact ? 34 : 40);
  const bossKnockX =
    !reducedMotion && frame.hitPulse > 0.04
      ? frame.hitPulse * (frame.isHeavyImpactMoment ? 14 : 5)
      : 0;
  const bossBobY = reducedMotion ? 0 : Math.sin(frame.timeSec * 2.4) * 1.8;

  return {
    width,
    height,
    isCompact,
    centerX,
    groundY,
    mainHomeX,
    bossHomeX,
    bossCenterY,
    bossX: bossHomeX + bossKnockX,
    bossY: bossCenterY + bossBobY,
  };
}

/**
 * Thin orchestrator rendering all layered combat stage passes in painter's order.
 */
export function renderCombatStageFrame(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  frame: PlaybackFrameSnapshot,
  squad: readonly OperatorCombatLoadout[],
  enemy: StageEnemyInfo,
  theme: StageTheme = DEFAULT_STAGE_THEME,
  options?: StageRenderOptions,
): void {
  const reducedMotion =
    options?.reducedMotion ??
    (typeof window !== "undefined" &&
      Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)").matches));

  const geometry = buildStageGeometry(width, height, frame, reducedMotion);
  const actionElem = frame.operation?.actionElement ?? "Physical";
  const stage: StageRenderContext = {
    ctx,
    width,
    height,
    geometry,
    frame,
    squad,
    enemy,
    theme,
    palette: ELEM_PALETTES[actionElem],
    reducedMotion,
    imageCache: options?.imageCache ?? DEFAULT_STAGE_IMAGE_CACHE,
    activeCasterPos: {
      x: geometry.mainHomeX,
      y: geometry.groundY - (geometry.isCompact ? 22 : 24),
    },
    onImageLoad: options?.onImageLoad,
  };

  ctx.save();
  ctx.clearRect(0, 0, width, height);

  renderStageBackdrop(stage);

  if (!reducedMotion && frame.isHeavyImpactMoment && frame.hitPulse > 0.15) {
    const amp = frame.hitPulse * (frame.activeBeat?.motion === "ult_burst" ? 5.5 : 3.8);
    ctx.translate(
      Math.sin(frame.timeSec * 95) * amp,
      Math.cos(frame.timeSec * 82) * amp * 0.65,
    );
  }

  renderStageEnemyHud(stage);
  renderStageActors(stage);
  renderStageVfx(stage);
  renderStageActionCallout(stage);
  renderStageFloatingText(stage);

  ctx.restore();
}
