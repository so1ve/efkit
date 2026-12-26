import { clamp } from "#lib/utils/math";
import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { getCombatOperator } from "../catalog";
import {
  drawClippedAvatar,
  drawGlowRing,
  drawGlowStroke,
  ELEM_PALETTES,
  loadStageImage,
  withAlpha,
  type StageRenderContext,
} from "./primitives";

function isMeleeWeapon(weaponType: number): boolean {
  return weaponType !== 2 && weaponType !== 6;
}

function drawGroundShadow(
  ctx: CanvasRenderingContext2D,
  x: number,
  groundY: number,
  rx: number,
  ry: number,
  alpha = 1,
): void {
  ctx.save();
  ctx.globalAlpha *= alpha;
  ctx.fillStyle = "rgba(0, 0, 0, 0.46)";
  ctx.beginPath();
  ctx.ellipse(x, groundY + 2, rx, ry, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

export function renderStageActors(stage: StageRenderContext): void {
  const { ctx, geometry, frame, squad, palette, reducedMotion, imageCache, onImageLoad } = stage;
  const { isCompact, groundY, mainHomeX, bossCenterY, bossX, bossY } = geometry;
  const activeStep = frame.activeStep?.blockedReason ? null : frame.activeStep;
  const activeBeat = frame.activeBeat;
  const beatP = frame.activeBeatLocalProgress;
  const groundOff = isCompact ? 22 : 24;

  const mainIdx = Math.max(0, squad.findIndex((s) => s.operatorId === frame.liveMainControlOperatorId));
  const mainSlot = squad[mainIdx] ?? squad[0];
  const offSlots = squad
    .map((slot, idx) => ({ slot, idx }))
    .filter(({ idx }) => idx !== mainIdx);

  stage.activeCasterPos = { x: mainHomeX, y: groundY - groundOff };

  const stageActorId =
    activeStep == null || activeStep.action === "hold"
      ? null
      : activeStep.action === "pickup"
        ? (activeStep.controllerOperatorId ?? frame.liveMainControlOperatorId)
        : activeStep.operatorId;

  // 1. Off-field squad members (faded standby formation + active cast / QTE warp / assist)
  offSlots.forEach(({ slot }, benchPos) => {
    const opId = slot.operatorId;
    const opMeta = getCombatOperator(opId);
    const portraitImg = loadStageImage(imageCache, opMeta?.portrait ?? OPERATOR_META[opId].portrait, onImageLoad);
    const isDirectCaster = stageActorId === opId;
    const isAssist = frame.followUpOperatorId === opId;
    const melee = isMeleeWeapon(opMeta?.weaponType ?? 1);

    const standbyX = mainHomeX - (isCompact ? 34 : 52) - benchPos * (isCompact ? 16 : 24);
    const standbyY = groundY - groundOff - (benchPos % 2) * 5;
    let drawX = standbyX;
    let drawY = standbyY;

    if (isDirectCaster && activeStep) {
      if (activeBeat?.motion === "ult_hold") {
        drawX = mainHomeX + (isCompact ? 16 : 28);
        drawY = groundY - groundOff - 2;
      } else if (activeStep.action === "combo") {
        const p = Math.min(1, frame.stepProgress);
        const warpX = bossX - (isCompact ? 80 : 108);
        const warpY = bossCenterY - (isCompact ? 46 : 58);
        const strikeX = bossX - (isCompact ? 38 : 48);
        const strikeY = groundY - groundOff - 4;
        if (p < 0.34) {
          const dive = 1 - Math.pow(1 - p / 0.34, 2.4);
          drawX = warpX + (strikeX - warpX) * dive;
          drawY = warpY + (strikeY - warpY) * dive;
        } else {
          drawX = strikeX - Math.min(1, (p - 0.34) / 0.66) * (isCompact ? 12 : 18);
          drawY = strikeY;
        }
        if (!reducedMotion && p < 0.5) {
          drawGlowStroke(ctx, warpX, warpY, drawX, drawY, 3.2, 0, "#4ade80", "", palette.glow, Math.max(0, 0.85 - p * 1.6));
          ctx.save();
          ctx.globalAlpha = Math.max(0, 0.85 - p * 1.6);
          ctx.translate(warpX, warpY);
          ctx.rotate(Math.PI / 4);
          ctx.strokeStyle = "#ffffff";
          ctx.lineWidth = 2;
          ctx.strokeRect(-7, -7, 14, 14);
          ctx.restore();
        }
      } else if (activeStep.action === "switch_controller") {
        const handoff = Math.min(1, frame.stepProgress * 1.35);
        drawX = standbyX + (mainHomeX - standbyX) * handoff;
        drawY = groundY - groundOff;
      } else {
        const stepIn = Math.sin(Math.min(1, frame.stepProgress * 1.1) * Math.PI);
        const targetX = melee ? bossX - (isCompact ? 54 : 70) : mainHomeX + (isCompact ? 24 : 36);
        drawX = standbyX + (targetX - standbyX) * Math.min(1, stepIn * 1.45);
        drawY = groundY - groundOff;
      }
      stage.activeCasterPos = { x: drawX, y: drawY };
    } else if (isAssist) {
      drawX = melee ? bossX - 46 : mainHomeX + 34;
      drawY = melee ? bossY - 24 : groundY - 38;
    }

    const active = isDirectCaster || isAssist;
    const alpha = active ? 1 : 0.34;
    const radius = active ? (isCompact ? 17 : 19) : (isCompact ? 13 : 15);
    const shScale = clamp(1 - (groundY - groundOff - drawY) / 85, 0.35, 1);
    drawGroundShadow(ctx, drawX, groundY, radius * 0.9 * shScale, 4.2 * shScale, alpha);

    const elemPal = ELEM_PALETTES[opMeta?.element ?? "Physical"];
    const borderCol = isDirectCaster && activeStep?.action === "combo"
      ? "#4ade80"
      : isDirectCaster && activeStep?.action === "switch_controller"
        ? "#ebe028"
        : isDirectCaster && activeStep?.action === "battle"
          ? "#60a5fa"
          : active ? "#ffffff" : withAlpha(elemPal.mid, 0.7);
    drawClippedAvatar(ctx, portraitImg, drawX, drawY, radius, borderCol, active ? 2.4 : 1.5, OPERATOR_META[opId].name.slice(0, 1), alpha);
  });

  // 2. Main-control operator kinematics, generic mechanism aura & golden ring
  if (!mainSlot) return;
  const mainId = mainSlot.operatorId;
  const mainLabel = OPERATOR_META[mainId].name;
  const mainMeta = getCombatOperator(mainId);
  const mainImg = loadStageImage(imageCache, mainMeta?.portrait ?? OPERATOR_META[mainId].portrait, onImageLoad);
  const mainWpn = mainMeta?.weaponType ?? 1;
  const meleeMain = isMeleeWeapon(mainWpn);
  const mainIsActing = frame.operation?.operatorId === mainId;

  let mx = mainHomeX;
  let my = groundY - groundOff;
  let showAfterimages = false;

  if (mainIsActing && activeBeat) {
    const engageX = meleeMain ? bossX - (isCompact ? 52 : 70) : mainHomeX + (isCompact ? 16 : 28);
    switch (activeBeat.motion) {
      case "light_slash": {
        const swing = Math.sin(beatP * Math.PI);
        mx = frame.stepProgress < 0.14
          ? mainHomeX + (engageX - mainHomeX) * (frame.stepProgress / 0.14)
          : engageX + swing * (meleeMain ? 12 : -4);
        showAfterimages = meleeMain && frame.stepProgress < 0.22;
        break;
      }
      case "heavy_windup": {
        mx = engageX - 18 * beatP;
        my = groundY - groundOff + 2 * beatP;
        drawGlowRing(ctx, mx, my, 33 - beatP * 9, 33 - beatP * 9, "#ebe028", 2.2, { dash: [5, 4] });
        break;
      }
      case "heavy_strike": {
        const lunge = Math.min(1, beatP * 3.0);
        mx = meleeMain ? engageX - 18 + (bossX - 52 - (engageX - 18)) * lunge : engageX - 8 * Math.sin(beatP * Math.PI);
        showAfterimages = meleeMain && beatP < 0.55;
        break;
      }
      case "jump_rise": {
        mx = mainHomeX + (bossX - 92 - mainHomeX) * beatP;
        my = groundY - groundOff - Math.sin(beatP * Math.PI * 0.5) * 48;
        showAfterimages = true;
        break;
      }
      case "plunge_slam": {
        const drop = Math.min(1, beatP * 2.3);
        mx = bossX - 92 + 34 * drop;
        my = groundY - 70 + 48 * drop;
        showAfterimages = drop < 0.95;
        break;
      }
      case "ult_hold": mx = mainHomeX + 10 * beatP; my = groundY - groundOff - 4 * beatP; break;
      case "qte_dash": {
        const hop = Math.sin(Math.min(1, beatP * 1.15) * Math.PI);
        mx = mainHomeX + (bossX - (isCompact ? 44 : 56) - mainHomeX) * hop;
        my = groundY - groundOff - Math.sin(Math.min(1, beatP * 1.5) * Math.PI) * 30;
        showAfterimages = hop > 0.2;
        break;
      }
      case "skill_cast":
      case "ult_burst":
      case "micro_cancel": {
        const surge = Math.sin(Math.min(1, beatP * 1.1) * Math.PI);
        mx = mainHomeX + (meleeMain ? (bossX - 68 - mainHomeX) * surge * 0.72 : 20 * surge);
        break;
      }
      case "controller_swap": {
        const settle = Math.sin(Math.min(1, beatP * 1.1) * Math.PI);
        mx = mainHomeX + 8 * settle;
        break;
      }
      case "footwork_wait": {
        if (!reducedMotion) {
          const stepOut = activeStep?.action === "pickup" ? Math.sin(Math.min(1, beatP) * Math.PI) * 18 : 0;
          mx = mainHomeX + stepOut + Math.sin(frame.timeSec * 3.1) * 10;
          my = groundY - groundOff + Math.cos(frame.timeSec * 6.2) * 2;
        }
        break;
      }
    }
    stage.activeCasterPos = { x: mx, y: my };
  } else if (!reducedMotion && activeStep?.action === "hold") {
    mx = mainHomeX + Math.sin(frame.timeSec * 3.1) * 10;
    my = groundY - groundOff + Math.cos(frame.timeSec * 6.2) * 2;
  }

  const shScale = clamp(1 - (groundY - groundOff - my) / 90, 0.35, 1);
  drawGroundShadow(ctx, mx, groundY, 22 * shScale, 5.5 * shScale);

  const mainMech = frame.liveHud.mechanisms.find((m) => m.operatorId === mainId && (m.stacks ?? 0) > 0);
  if (mainMech) {
    const cnt = Math.min(6, mainMech.stacks ?? 0);
    const mPal = ELEM_PALETTES[mainMech.element];
    ctx.save();
    ctx.strokeStyle = mPal.mid;
    ctx.shadowColor = mPal.glow;
    ctx.shadowBlur = 8;
    ctx.lineWidth = 2.2;
    for (let s = 0; s < cnt; s += 1) {
      const ang = -Math.PI * 0.88 + (s / Math.max(1, cnt - 1 || 1)) * Math.PI * 0.72;
      const sx = mx - 6 + Math.cos(ang) * 30;
      const sy = my - 10 + Math.sin(ang) * 24;
      ctx.beginPath();
      ctx.moveTo(sx, sy);
      ctx.lineTo(sx + Math.cos(ang) * 10, sy + Math.sin(ang) * 10);
      ctx.stroke();
    }
    ctx.restore();
  }

  if (frame.liveHud.activeUltDurations[mainId]) {
    const uPal = ELEM_PALETTES[mainMeta?.element ?? "Physical"];
    const r = 27 + Math.sin(frame.timeSec * 8) * 2;
    drawGlowRing(ctx, mx, my, r, r, uPal.mid, 2.4, { glowColor: uPal.glow, glowBlur: 14 });
  }

  if (!reducedMotion && showAfterimages) {
    drawClippedAvatar(ctx, mainImg, mx - 18, my - (activeBeat?.motion === "plunge_slam" ? 16 : 0), 20, palette.mid, 1, mainLabel.slice(0, 1), 0.25);
  }
  if (mainWpn === 2) {
    const bob = reducedMotion ? 0 : Math.sin(frame.timeSec * 4.5) * 3.5;
    ctx.save();
    ctx.translate(mx + 24, my - 16 + bob);
    ctx.rotate(Math.PI / 4 + frame.timeSec * 1.5);
    ctx.fillStyle = palette.mid;
    ctx.shadowColor = palette.glow;
    ctx.shadowBlur = 10;
    ctx.fillRect(-4.5, -4.5, 9, 9);
    ctx.restore();
  }

  drawClippedAvatar(ctx, mainImg, mx, my, isCompact ? 19 : 22, "#ebe028", 2.4, mainLabel.slice(0, 1));
  ctx.fillStyle = "#ebe028";
  ctx.beginPath();
  ctx.moveTo(mx - 4.5, my - 30);
  ctx.lineTo(mx + 4.5, my - 30);
  ctx.lineTo(mx, my - 25.5);
  ctx.closePath();
  ctx.fill();
}
