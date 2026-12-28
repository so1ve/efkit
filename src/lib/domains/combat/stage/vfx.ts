import { clamp } from "#lib/utils/math";
import { getCombatOperator } from "../catalog";
import {
  drawGlowRing,
  drawGlowStroke,
  drawRisingColumn,
  ELEM_PALETTES,
  resolveOwnerPalette,
  withAlpha,
  type ElemPalette,
  type StageRenderContext,
} from "./primitives";

function drawCrescentSlash(
  ctx: CanvasRenderingContext2D,
  cx: number, cy: number, rx: number, ry: number,
  tiltRad: number, startAng: number, endAng: number,
  thickness: number, palette: ElemPalette, alpha: number,
): void {
  if (alpha <= 0.02) return;
  ctx.save();
  ctx.globalAlpha = clamp(alpha, 0, 1);
  ctx.translate(cx, cy);
  ctx.rotate(tiltRad);
  const steps = 14;
  const outer: Array<[number, number]> = [];
  const inner: Array<[number, number]> = [];
  for (let i = 0; i <= steps; i += 1) {
    const f = i / steps;
    const ang = startAng + (endAng - startAng) * f;
    const hw = thickness * Math.sin(Math.pow(f, 0.75) * Math.PI);
    const c = Math.cos(ang), s = Math.sin(ang);
    outer.push([(rx + hw) * c, (ry + hw * 0.68) * s]);
    inner.push([Math.max(4, rx - hw * 0.85) * c, Math.max(4, ry - hw * 0.55) * s]);
  }
  ctx.shadowColor = palette.glow;
  ctx.shadowBlur = 14;
  ctx.beginPath();
  ctx.moveTo(outer[0][0], outer[0][1]);
  for (let i = 1; i < outer.length; i += 1) ctx.lineTo(outer[i][0], outer[i][1]);
  for (let i = inner.length - 1; i >= 0; i -= 1) ctx.lineTo(inner[i][0], inner[i][1]);
  ctx.closePath();
  ctx.fillStyle = palette.mid;
  ctx.fill();

  ctx.shadowBlur = 6;
  ctx.beginPath();
  for (let i = 2; i <= steps - 2; i += 1) {
    const ang = startAng + (endAng - startAng) * (i / steps);
    const x = rx * Math.cos(ang), y = ry * Math.sin(ang);
    if (i === 2) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  }
  ctx.strokeStyle = palette.core;
  ctx.lineWidth = Math.max(2, thickness * 0.34);
  ctx.lineCap = "round";
  ctx.stroke();
  ctx.restore();
}

function drawImpactSparks(
  ctx: CanvasRenderingContext2D,
  cx: number, cy: number, progress: number,
  count: number, spread: number, palette: ElemPalette, seed: number,
): void {
  const p = clamp(progress, 0, 1);
  if (p <= 0 || p >= 1) return;
  ctx.save();
  ctx.globalAlpha = Math.max(0, 1 - p * 0.95);
  ctx.strokeStyle = palette.spark;
  ctx.shadowColor = palette.glow;
  ctx.shadowBlur = 8;
  ctx.lineCap = "round";
  for (let i = 0; i < count; i += 1) {
    const pseudo = Math.sin((i + 1) * 19.73 + seed * 7.13);
    const ang = -Math.PI * 0.65 + (i / Math.max(1, count - 1)) * Math.PI * 1.3 + pseudo * 0.22;
    const spd = spread * (0.55 + (pseudo * 0.5 + 0.5) * 0.65);
    const r0 = 10 + spd * p * 0.62, r1 = 16 + spd * Math.min(1, p * 1.15);
    ctx.lineWidth = i % 3 === 0 ? 2.4 : 1.5;
    ctx.beginPath();
    ctx.moveTo(cx + Math.cos(ang) * r0, cy + Math.sin(ang) * r0 + p * p * 10);
    ctx.lineTo(cx + Math.cos(ang) * r1, cy + Math.sin(ang) * r1 + p * p * 12);
    ctx.stroke();
  }
  ctx.restore();
}

function drawSkillBurstByTag(
  stage: StageRenderContext,
  tag: string, fade: number, beatP: number, hitX: number, hitY: number,
): void {
  const { ctx, geometry, palette, activeCasterPos } = stage;
  const { bossX, groundY } = geometry;
  if (tag === "conduct") {
    for (let s = 0; s < 4; s += 1) {
      const localT = clamp((beatP - s * 0.08) / 0.55, 0, 1);
      if (localT <= 0) continue;
      const sx = bossX - 20 + (s - 1.5) * 14;
      drawGlowStroke(ctx, sx, 28, sx, 28 + (groundY - 28) * Math.min(1, localT * 1.6), s === 3 ? 7 : 4.5, 2, palette.mid, "#ffffff", palette.glow, clamp(1 - (localT - 0.55) * 2, 0, 1));
    }
    return;
  }
  if (tag === "frozen" || tag === "shatter") {
    drawGlowRing(ctx, hitX, hitY, 18 + beatP * 36, 18 + beatP * 36, palette.mid, 2.8, { glowColor: palette.glow, glowBlur: 16, alpha: fade });
    drawCrescentSlash(ctx, hitX, hitY, 54, 38, -0.45, -1.5, 1.4, 12, palette, fade);
    return;
  }
  if (tag === "corrupt" || tag === "vuln" || tag === "shred") {
    drawGlowRing(ctx, bossX, groundY + 1, 24 + beatP * 44, 8 + beatP * 14, palette.mid, 2.6, { glowColor: palette.glow, glowBlur: 18, alpha: fade });
    drawCrescentSlash(ctx, hitX, hitY, 56, 36, -0.32, -1.45, 1.35, 12, palette, fade);
    drawCrescentSlash(ctx, hitX, hitY, 46, 30, 0.48, -1.2, 1.2, 9, palette, fade * 0.82);
    return;
  }
  const waveX = activeCasterPos.x + 18 + (hitX - (activeCasterPos.x + 18)) * Math.min(1, beatP * 1.9);
  drawCrescentSlash(ctx, waveX, hitY, 58, 40, -0.36, -1.45, 1.35, 13, palette, fade);
  drawCrescentSlash(ctx, hitX, hitY, 48, 34, 0.52, -1.25, 1.25, 9.5, palette, fade * 0.82);
  drawGlowRing(ctx, bossX - 4, groundY + 2, 18 + beatP * 40, 5 + beatP * 11, palette.mid, 2.4, { alpha: fade * 0.85 });
}

export function renderStageVfx(stage: StageRenderContext): void {
  const { ctx, width: w, height: h, geometry, frame, squad, palette, activeCasterPos } = stage;
  const { isCompact, groundY, mainHomeX, bossCenterY, bossX, bossY } = geometry;
  const hitX = bossX - 8, hitY = bossY + 2;

  if (frame.consumedStacksFlash) {
    const shPal = frame.consumedStacksFlash.element === "Break" ? ELEM_PALETTES.Fire : ELEM_PALETTES[frame.consumedStacksFlash.element];
    drawImpactSparks(ctx, bossX, bossY, Math.min(1, frame.stepProgress * 1.6), 14, 48, shPal, 9);
  }

  const opGuide = frame.operation;
  const activeBeat = frame.activeBeat;
  if (!opGuide || !activeBeat) return;

  const beatP = frame.activeBeatLocalProgress;
  const wpn = opGuide.weaponType;
  const isRanged = wpn === 2 || wpn === 6;
  const seed = frame.activeStep?.index ?? (activeBeat.segmentNumber ?? 1);

  if (activeBeat.motion === "ult_hold") {
    drawGlowRing(ctx, activeCasterPos.x, activeCasterPos.y, 54 * (1 - beatP * 0.58), 54 * (1 - beatP * 0.58), "#ebe028", 2.8, { glowColor: palette.glow, glowBlur: 18 });
    drawGlowRing(ctx, activeCasterPos.x, activeCasterPos.y, 34 * (1 - beatP * 0.35), 34 * (1 - beatP * 0.35), palette.mid, 2.2, { dash: [8, 5], rotation: frame.timeSec * 5 });
    [-22, -10, 10, 22].forEach((dx, idx) => {
      drawGlowStroke(ctx, activeCasterPos.x + dx, groundY, activeCasterPos.x + dx, groundY - (18 + beatP * (idx % 2 === 0 ? 28 : 20)), 2, 0, palette.core, "", palette.glow, 0.45 + beatP * 0.5);
    });
  } else if (activeBeat.motion === "light_slash") {
    const segIdx = (activeBeat.segmentNumber ?? 1) - 1;
    const swingVis = Math.sin(Math.pow(beatP, 0.72) * Math.PI);
    if (!isRanged) {
      if (wpn === 5 && segIdx % 2 === 1) {
        drawGlowStroke(ctx, activeCasterPos.x + 12, activeCasterPos.y, hitX + 24 * beatP, hitY, 7.5, 2.8, palette.mid, palette.core, palette.glow, swingVis);
      } else {
        const tilts = [-0.62, 0.58, -0.08, -0.45, 0.42];
        const sweep = -1.35 + beatP * 2.55;
        drawCrescentSlash(ctx, hitX - 8, hitY, wpn === 3 ? 60 : wpn === 5 ? 56 : 48, wpn === 3 ? 40 : 32, tilts[segIdx % tilts.length], sweep - 1.55, sweep, wpn === 3 ? 14 : 9.5, palette, swingVis);
      }
    } else if (wpn === 6) {
      for (let s = 0; s < Math.max(1, activeBeat.subHitCount); s += 1) {
        const t = clamp((beatP - s * 0.16) / 0.55, 0, 1);
        if (t <= 0 || t >= 1) continue;
        const sx = activeCasterPos.x + 22, sy = activeCasterPos.y - 4 + (s % 2 === 0 ? -4 : 4), t0 = Math.max(0, t - 0.34);
        drawGlowStroke(ctx, sx + (hitX - sx) * t0, sy + (hitY - sy) * t0, sx + (hitX - sx) * t, sy + (hitY - sy) * t, 4, 1.8, palette.mid, palette.core, palette.glow);
      }
    } else {
      const t = Math.min(1, beatP * 1.45), sx = activeCasterPos.x + 22, sy = activeCasterPos.y - 14;
      const bx = (1 - t) * (1 - t) * sx + 2 * (1 - t) * t * ((sx + hitX) * 0.5) + t * t * hitX;
      const by = (1 - t) * (1 - t) * sy + 2 * (1 - t) * t * (sy - 30 * (segIdx % 2 === 0 ? 1 : -0.7)) + t * t * hitY;
      drawGlowRing(ctx, bx, by, 5.5, 5.5, palette.mid, 2.4, { glowColor: palette.glow, glowBlur: 14 });
    }
    if (beatP >= 0.38) drawImpactSparks(ctx, hitX, hitY, (beatP - 0.38) / 0.62, 7, 32, palette, segIdx + 1);
  } else if (activeBeat.motion === "heavy_strike") {
    const fade = Math.max(0, 1 - beatP * 0.78);
    if (!isRanged) {
      drawCrescentSlash(ctx, hitX - 5, hitY, wpn === 3 ? 76 : 64, wpn === 3 ? 50 : 42, -0.5, -1.6, 1.25, wpn === 3 ? 18 : 14, palette, fade);
      drawCrescentSlash(ctx, hitX - 2, hitY, wpn === 3 ? 68 : 58, wpn === 3 ? 45 : 38, 0.55, -1.4, 1.35, 11, ELEM_PALETTES.Pulse, fade * 0.88);
    } else {
      drawGlowStroke(ctx, activeCasterPos.x + 24, activeCasterPos.y - 6, bossX + 30, hitY, 13 * fade, 4.5 * fade, palette.mid, "#ffffff", palette.glow, fade);
    }
    drawGlowRing(ctx, bossX - 6, groundY + 2, 22 + beatP * 50, 6 + beatP * 13, "#ebe028", 2.8, { alpha: fade });
    drawImpactSparks(ctx, hitX, hitY, beatP, 16, 58, palette, 77);
  } else if (activeBeat.motion === "plunge_slam") {
    const fade = Math.max(0, 1 - beatP * 0.72);
    drawGlowStroke(ctx, bossX - 46, 44, bossX - 8, groundY, 8, 2.4, "#ebe028", "#ffffff", palette.glow, fade);
    const activeField = frame.enemyVisual.fields[0];
    const sparkPal = activeField ? resolveOwnerPalette(activeField.ownerSlot, activeField.visualTag, squad) : palette;
    if (activeField) {
      [-22, 0, 22].forEach((dx, idx) => {
        drawRisingColumn(ctx, bossX + dx, groundY, 20, (idx === 1 ? 108 : 82) * Math.min(1, beatP * 2.2), withAlpha(sparkPal.core, 0), withAlpha(sparkPal.mid, 0.92), fade);
      });
    }
    drawImpactSparks(ctx, hitX, groundY - 12, beatP, 16, 60, sparkPal, 42);
  } else if (activeBeat.motion === "controller_swap") {
    const fade = Math.max(0, 1 - beatP * 0.72);
    drawGlowRing(ctx, activeCasterPos.x, groundY + 2, 18 + beatP * 22, 5.5 + beatP * 5.5, "#ebe028", 2.4, {
      glowColor: "rgba(235, 224, 40, 0.55)",
      glowBlur: 14,
      alpha: fade * 0.95,
    });
    drawGlowRing(ctx, activeCasterPos.x, activeCasterPos.y, 24 + beatP * 10, 24 + beatP * 10, "#ebe028", 1.8, {
      dash: [6, 4],
      rotation: frame.timeSec * 3.5,
      alpha: fade * 0.85,
    });
  } else if (activeBeat.motion === "skill_cast" || activeBeat.motion === "micro_cancel") {
    const fade = Math.max(0, 1 - beatP * 0.72);
    drawGlowRing(ctx, activeCasterPos.x, groundY + 2, 20 + beatP * 24, 6 + beatP * 6, "#60a5fa", 2.4, { glowColor: palette.glow, glowBlur: 14, alpha: fade * 0.92 });
    drawGlowRing(ctx, activeCasterPos.x, groundY + 2, 14 + beatP * 14, 4.5 + beatP * 4, palette.mid, 2, { dash: [7, 4], alpha: fade * 0.92 });
    if (beatP < 0.45) drawRisingColumn(ctx, activeCasterPos.x, groundY, 32, 62, "rgba(15, 23, 42, 0)", palette.mid, (1 - beatP / 0.45) * 0.42);
    drawSkillBurstByTag(stage, frame.activeStep?.visualTag ?? "", fade, beatP, hitX, hitY);
    if (beatP >= 0.2) drawImpactSparks(ctx, hitX, hitY, (beatP - 0.2) / 0.8, 13, 48, palette, seed);
  } else if (activeBeat.motion === "qte_dash") {
    const fade = Math.max(0, 1 - beatP * 0.68);
    ctx.save();
    ctx.globalAlpha = fade * 0.95;
    ctx.strokeStyle = "#4ade80";
    ctx.lineWidth = 2.4;
    ctx.setLineDash([8, 5]);
    ctx.beginPath();
    ctx.moveTo(mainHomeX + 14, groundY - 22);
    ctx.quadraticCurveTo((mainHomeX + hitX) * 0.5, bossCenterY - 42, hitX, hitY);
    ctx.stroke();
    ctx.setLineDash([]);
    const dScale = 24 + beatP * 20;
    ctx.translate(hitX, hitY);
    ctx.rotate(Math.PI / 4 + beatP * 0.55);
    ctx.strokeStyle = "#ebe028";
    ctx.lineWidth = 2.6;
    ctx.strokeRect(-dScale * 0.5, -dScale * 0.5, dScale, dScale);
    ctx.strokeStyle = "#4ade80";
    ctx.lineWidth = 1.8;
    ctx.strokeRect(-(dScale + 12) * 0.5, -(dScale + 12) * 0.5, dScale + 12, dScale + 12);
    ctx.restore();
    const sl = isCompact ? 46 : 58;
    drawGlowStroke(ctx, hitX - sl, hitY - sl * 0.68, hitX + sl, hitY + sl * 0.68, 7.5, 2.2, palette.mid, "#ffffff", palette.glow, fade);
    drawGlowStroke(ctx, hitX - sl * 0.85, hitY + sl * 0.62, hitX + sl * 0.85, hitY - sl * 0.62, 5.5, 2.2, "#4ade80", "#ffffff", palette.glow, fade);
    if (beatP >= 0.16) drawImpactSparks(ctx, hitX, hitY, (beatP - 0.16) / 0.84, 14, 54, palette, seed);
  } else if (activeBeat.motion === "ult_burst") {
    const fade = Math.max(0, 1 - beatP * 0.68);
    if (beatP < 0.18) {
      ctx.save();
      ctx.fillStyle = palette.glow;
      ctx.globalAlpha = (1 - beatP / 0.18) * 0.22;
      ctx.fillRect(0, 0, w, h);
      ctx.restore();
    }
    if (frame.activeStep?.action === "ultimate" && frame.activeStep.formId === "ult_p2") {
      ctx.save();
      ctx.globalAlpha = fade;
      const beamGrad = ctx.createLinearGradient(activeCasterPos.x, activeCasterPos.y, bossX + 70, hitY);
      beamGrad.addColorStop(0, palette.core);
      beamGrad.addColorStop(0.45, withAlpha(palette.mid, 0.92));
      beamGrad.addColorStop(1, withAlpha(palette.mid, 0));
      ctx.fillStyle = beamGrad;
      ctx.beginPath();
      ctx.moveTo(activeCasterPos.x + 12, activeCasterPos.y - 6);
      ctx.lineTo(bossX + 86, hitY - 46);
      ctx.lineTo(bossX + 86, hitY + 38);
      ctx.closePath();
      ctx.fill();
      ctx.restore();
    }
    drawGlowRing(ctx, hitX, hitY, 18 + beatP * 68, 18 + beatP * 68, palette.mid, 4.5, { glowColor: palette.glow, glowBlur: 22, alpha: fade });
    drawGlowRing(ctx, hitX, hitY, 10 + beatP * 42, 10 + beatP * 42, "#ebe028", 2.8, { alpha: fade });
    drawCrescentSlash(ctx, hitX, hitY, 82, 52, -0.28, -1.7, 1.5, 19, palette, fade);
    drawCrescentSlash(ctx, hitX, hitY, 72, 46, 0.45, -1.5, 1.4, 13, palette, fade * 0.85);
    drawImpactSparks(ctx, hitX, hitY, beatP, 18, 68, palette, seed + 31);
  }

  if (frame.followUpOperatorId) {
    const fPal = ELEM_PALETTES[getCombatOperator(frame.followUpOperatorId)?.element ?? "Physical"];
    drawCrescentSlash(ctx, hitX, hitY - 6, 56, 44, 1.12, -1.4, 1.3, 12, fPal, Math.max(0.25, frame.hitPulse));
  }
}
