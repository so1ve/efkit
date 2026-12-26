import { clamp } from "#lib/utils/math";
import { resolveCueSkillIcon } from "../catalog";
import {
  drawClippedAvatar,
  drawGlowRing,
  drawPill,
  ELEM_PALETTES,
  loadStageImage,
  resolveOwnerPalette,
  withAlpha,
  type StageRenderContext,
} from "./primitives";

export function renderStageEnemyHud(stage: StageRenderContext): void {
  const { ctx, geometry, frame, squad, enemy, palette, reducedMotion, imageCache, onImageLoad } = stage;
  const { isCompact, groundY, bossHomeX, bossCenterY, bossX, bossY } = geometry;
  const ev = frame.enemyVisual;

  // Generic damage pool aura orb near enemy
  if (ev.damagePoolAmount > 0 || ev.damagePoolRemainSec > 0.01) {
    ctx.save();
    const bob = reducedMotion ? 0 : Math.sin(frame.timeSec * 3.2) * 3;
    const orbX = bossHomeX + 34;
    const orbY = bossCenterY - 32 + bob;
    const grad = ctx.createRadialGradient(orbX, orbY, 2, orbX, orbY, 15);
    grad.addColorStop(0, "#ecfdf5");
    grad.addColorStop(0.5, "rgba(37, 208, 228, 0.75)");
    grad.addColorStop(1, "rgba(15, 23, 42, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(orbX, orbY, 15, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  // Contact shadow
  ctx.save();
  ctx.fillStyle = "rgba(0, 0, 0, 0.48)";
  ctx.beginPath();
  ctx.ellipse(bossX, groundY + 3, 40, 10, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();

  // Boss anomaly rings & overlays
  if (ev.isStaggered) {
    drawGlowRing(ctx, bossX, bossY + 4, 48, 48, "rgba(251, 191, 36, 0.78)", 2, { dash: [6, 5] });
  }
  if (ev.isBurning) {
    drawGlowRing(ctx, bossX, bossY + 2, 42, 42, withAlpha(ELEM_PALETTES.Fire.mid, 0.55), 2, {
      glowColor: ELEM_PALETTES.Fire.glow,
      glowBlur: 10,
    });
  }
  if (ev.isConduct) {
    drawGlowRing(ctx, bossX, bossY + 2, 45, 45, withAlpha(ELEM_PALETTES.Pulse.mid, 0.65), 1.8, {
      dash: [4, 7],
      rotation: frame.timeSec * 2,
    });
  }
  if (ev.isCorrupt) {
    drawGlowRing(ctx, bossX, groundY + 3, 44, 12, withAlpha(ELEM_PALETTES.Natural.mid, 0.62), 2);
  }
  if (ev.isFrozen) {
    ctx.save();
    ctx.fillStyle = "rgba(37, 208, 228, 0.2)";
    ctx.strokeStyle = "rgba(165, 243, 252, 0.78)";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(bossX - 34, groundY + 2);
    ctx.lineTo(bossX - 16, bossY - 24);
    ctx.lineTo(bossX + 12, bossY - 36);
    ctx.lineTo(bossX + 36, groundY + 2);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    ctx.restore();
  }

  // Boss sprite with heavy-hit tilt
  const bossImg = loadStageImage(imageCache, enemy.avatarUrl, onImageLoad);
  const bossSize = isCompact ? 76 : 90;
  ctx.save();
  if (!reducedMotion && frame.isHeavyImpactMoment && frame.hitPulse > 0.25) {
    ctx.translate(bossX, bossY);
    ctx.rotate(0.06 * frame.hitPulse);
    ctx.translate(-bossX, -bossY);
  }
  if (bossImg && bossImg.complete && bossImg.naturalWidth > 0) {
    ctx.drawImage(bossImg, bossX - bossSize * 0.5, bossY - bossSize * 0.5 + 4, bossSize, bossSize);
  } else {
    drawClippedAvatar(ctx, undefined, bossX, bossY, 34, "#e84a62", 2.5, enemy.name.slice(0, 1));
  }

  if (frame.hitPulse > 0.12) {
    ctx.beginPath();
    ctx.arc(bossX - 6, bossY + 2, 20 + (1 - frame.hitPulse) * (frame.isHeavyImpactMoment ? 38 : 22), 0, Math.PI * 2);
    ctx.strokeStyle = frame.isHeavyImpactMoment ? "#ebe028" : palette.mid;
    ctx.lineWidth = frame.isHeavyImpactMoment ? 3.2 : 2;
    ctx.globalAlpha = frame.hitPulse * 0.9;
    ctx.stroke();
  }
  ctx.restore();

  // Generic orbiting attachment markers on target
  ev.attachments.forEach((att, idx) => {
    const aPal = resolveOwnerPalette(att.ownerSlot, att.visualTag, squad);
    const angle = -Math.PI * 0.72 + idx * 0.78 + Math.sin(frame.timeSec * 2.2 + idx) * 0.08;
    ctx.save();
    ctx.translate(bossX - 8 + Math.cos(angle) * 34, bossY + 2 + Math.sin(angle) * 28);
    ctx.rotate(Math.PI / 4 + frame.timeSec * 0.8);
    ctx.fillStyle = withAlpha(aPal.mid, 0.85);
    ctx.strokeStyle = aPal.core;
    ctx.shadowColor = aPal.glow;
    ctx.shadowBlur = 10;
    ctx.lineWidth = 1.6;
    ctx.fillRect(-5, -5, 10, 10);
    ctx.strokeRect(-5, -5, 10, 10);
    ctx.restore();
  });

  // Compact on-canvas infliction & armor-break stack pips underneath boss
  const pipItems: Array<{ color: string; count: number }> = [];
  if (ev.inflictElement && ev.inflictStacks > 0) {
    pipItems.push({ color: ELEM_PALETTES[ev.inflictElement].mid, count: Math.min(4, ev.inflictStacks) });
  }
  if (ev.armorBreakStacks > 0) {
    pipItems.push({ color: "#e3c19a", count: Math.min(4, ev.armorBreakStacks) });
  }
  if (pipItems.length > 0) {
    const totalPips = pipItems.reduce((sum, g) => sum + g.count, 0);
    let px = bossX - ((totalPips - 1) * 8) * 0.5;
    ctx.save();
    for (const grp of pipItems) {
      ctx.fillStyle = grp.color;
      ctx.shadowColor = grp.color;
      ctx.shadowBlur = 4;
      for (let i = 0; i < grp.count; i += 1) {
        ctx.beginPath();
        ctx.arc(px, groundY + 12, 2.8, 0, Math.PI * 2);
        ctx.fill();
        px += 8;
      }
    }
    ctx.restore();
  }
}

export function renderStageActionCallout(stage: StageRenderContext): void {
  const { ctx, frame, activeCasterPos, imageCache, onImageLoad } = stage;
  const activeStep = frame.activeStep;
  const opGuide = frame.operation;
  const activeBeat = frame.activeBeat;
  const beatP = frame.activeBeatLocalProgress;

  if (activeStep && opGuide && activeBeat) {
    if ((activeBeat.motion === "skill_cast" || activeBeat.motion === "micro_cancel") && beatP < 0.74) {
      const skIcon = loadStageImage(
        imageCache,
        resolveCueSkillIcon(activeStep.operatorId, activeStep.action, activeStep.formId, activeStep.iconKind, activeStep.visualTag),
        onImageLoad,
      );
      drawPill(ctx, {
        cx: activeCasterPos.x,
        cy: Math.max(36, activeCasterPos.y - 36),
        width: 58,
        height: 18,
        text: activeBeat.motion === "micro_cancel" ? `${opGuide.slotNumber} 派生` : `${opGuide.slotNumber} 战技`,
        fill: "rgba(23, 39, 64, 0.94)",
        stroke: "#60a5fa",
        textColor: "#ffffff",
        icon: skIcon,
        alpha: clamp(1 - (beatP - 0.5) / 0.24, 0, 1),
      });
    } else if (activeBeat.motion === "controller_swap" && beatP < 0.78) {
      drawPill(ctx, {
        cx: activeCasterPos.x,
        cy: Math.max(36, activeCasterPos.y - 36),
        width: 62,
        height: 18,
        text: `切${opGuide.slotNumber} 主控`,
        fill: "rgba(36, 33, 25, 0.94)",
        stroke: "#ebe028",
        textColor: "#ebe028",
        alpha: clamp(1 - (beatP - 0.54) / 0.24, 0, 1),
      });
    } else if (activeBeat.motion === "qte_dash" && beatP < 0.78) {
      const skIcon = loadStageImage(
        imageCache,
        resolveCueSkillIcon(activeStep.operatorId, "combo", activeStep.formId, activeStep.iconKind, activeStep.visualTag),
        onImageLoad,
      );
      drawPill(ctx, {
        cx: activeCasterPos.x,
        cy: Math.max(34, activeCasterPos.y - 34),
        width: 58,
        height: 18,
        text: "E 连携",
        fill: "rgba(18, 56, 41, 0.95)",
        stroke: "#4ade80",
        textColor: "#ebe028",
        icon: skIcon,
        alpha: clamp(1 - (beatP - 0.54) / 0.24, 0, 1),
      });
    }
  }
}
