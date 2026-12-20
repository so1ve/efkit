import { resolveOperatorPortraitUrl } from "../game-data";
import { OPERATOR_ID, OPERATOR_META, resolveOperatorId } from "../operators.gen";
import {
  getCombatOperator,
  resolveStepSkillIcon,
  type CombatElement,
} from "./catalog";
import type { OperatorCombatLoadout } from "./types";
import type { PlaybackFrameSnapshot } from "./playback";

export interface ElemPalette {
  core: string;
  mid: string;
  glow: string;
  spark: string;
  dmgText: string;
}

export const ELEM_PALETTES: Record<CombatElement, ElemPalette> = {
  Physical: {
    core: "#ffffff",
    mid: "#cbd5e1",
    glow: "rgba(226, 232, 240, 0.78)",
    spark: "#f8fafc",
    dmgText: "#f8fafc",
  },
  Fire: {
    core: "#fff7ed",
    mid: "#ff5a36",
    glow: "rgba(255, 90, 54, 0.85)",
    spark: "#fbbf24",
    dmgText: "#ff6e48",
  },
  Pulse: {
    core: "#fefce8",
    mid: "#facc15",
    glow: "rgba(250, 204, 21, 0.85)",
    spark: "#fde047",
    dmgText: "#facc15",
  },
  Cryst: {
    core: "#f0f9ff",
    mid: "#25d0e4",
    glow: "rgba(37, 208, 228, 0.85)",
    spark: "#a5f3fc",
    dmgText: "#28d7ea",
  },
  Natural: {
    core: "#ecfdf5",
    mid: "#9be13b",
    glow: "rgba(155, 225, 59, 0.85)",
    spark: "#d9f99d",
    dmgText: "#a3e635",
  },
};

function drawCircularImage(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | undefined,
  cx: number,
  cy: number,
  radius: number,
  borderColor: string,
  borderWidth: number,
  fallbackChar: string,
  alpha = 1
) {
  ctx.save();
  ctx.globalAlpha *= alpha;
  ctx.beginPath();
  ctx.arc(cx, cy, radius, 0, Math.PI * 2);
  ctx.fillStyle = "#22252c";
  ctx.fill();

  if (img && img.complete && img.naturalWidth > 0) {
    ctx.save();
    ctx.clip();
    ctx.drawImage(
      img,
      cx - radius,
      cy - radius,
      radius * 2,
      radius * 2
    );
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

function drawCrescentSlash(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  rx: number,
  ry: number,
  tiltRad: number,
  startAng: number,
  endAng: number,
  thickness: number,
  palette: ElemPalette,
  alpha: number
) {
  if (alpha <= 0.02) return;
  ctx.save();
  ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
  ctx.translate(cx, cy);
  ctx.rotate(tiltRad);

  const steps = 18;
  const outerPts: Array<[number, number]> = [];
  const innerPts: Array<[number, number]> = [];

  for (let i = 0; i <= steps; i++) {
    const f = i / steps;
    const ang = startAng + (endAng - startAng) * f;
    const taper = Math.sin(Math.pow(f, 0.75) * Math.PI);
    const halfW = thickness * taper;
    const cos = Math.cos(ang);
    const sin = Math.sin(ang);
    outerPts.push([(rx + halfW) * cos, (ry + halfW * 0.68) * sin]);
    innerPts.push([
      Math.max(4, rx - halfW * 0.85) * cos,
      Math.max(4, ry - halfW * 0.55) * sin,
    ]);
  }

  ctx.shadowColor = palette.glow;
  ctx.shadowBlur = 16;
  ctx.beginPath();
  ctx.moveTo(outerPts[0][0], outerPts[0][1]);
  for (let i = 1; i < outerPts.length; i++) {
    ctx.lineTo(outerPts[i][0], outerPts[i][1]);
  }
  for (let i = innerPts.length - 1; i >= 0; i--) {
    ctx.lineTo(innerPts[i][0], innerPts[i][1]);
  }
  ctx.closePath();
  ctx.fillStyle = palette.mid;
  ctx.fill();

  ctx.shadowBlur = 6;
  ctx.beginPath();
  for (let i = 2; i <= steps - 2; i++) {
    const f = i / steps;
    const ang = startAng + (endAng - startAng) * f;
    const x = rx * Math.cos(ang);
    const y = ry * Math.sin(ang);
    if (i === 2) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.strokeStyle = palette.core;
  ctx.lineWidth = Math.max(2, thickness * 0.34);
  ctx.lineCap = "round";
  ctx.stroke();

  ctx.restore();
}

function drawImpactSparks(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  progress: number,
  count: number,
  spread: number,
  palette: ElemPalette,
  seedOffset: number
) {
  const p = Math.max(0, Math.min(1, progress));
  if (p <= 0 || p >= 1) return;
  ctx.save();
  ctx.globalAlpha = Math.max(0, 1 - p * 0.95);
  ctx.strokeStyle = palette.spark;
  ctx.shadowColor = palette.glow;
  ctx.shadowBlur = 8;
  ctx.lineCap = "round";

  for (let i = 0; i < count; i++) {
    const pseudo = Math.sin((i + 1) * 19.73 + seedOffset * 7.13);
    const ang =
      -Math.PI * 0.65 +
      (i / Math.max(1, count - 1)) * Math.PI * 1.3 +
      pseudo * 0.22;
    const speed = spread * (0.55 + (pseudo * 0.5 + 0.5) * 0.65);
    const r0 = 10 + speed * p * 0.62;
    const r1 = 16 + speed * Math.min(1, p * 1.15);
    ctx.lineWidth = i % 3 === 0 ? 2.4 : 1.5;
    ctx.beginPath();
    ctx.moveTo(cx + Math.cos(ang) * r0, cy + Math.sin(ang) * r0 + p * p * 10);
    ctx.lineTo(cx + Math.cos(ang) * r1, cy + Math.sin(ang) * r1 + p * p * 12);
    ctx.stroke();
  }
  ctx.restore();
}

export function renderCombatStageFrame({
  canvas,
  width: w,
  height: h,
  squad,
  mainControlOp,
  enemyAvatarUrl,
  enemyName,
  frame,
  imageCache,
}: {
  canvas: HTMLCanvasElement;
  width: number;
  height: number;
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  enemyAvatarUrl: string;
  enemyName: string;
  frame: PlaybackFrameSnapshot;
  imageCache: ReadonlyMap<string, HTMLImageElement>;
}): void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const dpr = Math.min(2.5, window.devicePixelRatio || 1);
  if (
    canvas.width !== Math.round(w * dpr) ||
    canvas.height !== Math.round(h * dpr)
  ) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }

  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, w, h);

  const reducedMotion =
    typeof window !== "undefined" &&
    window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

  const bgGrad = ctx.createLinearGradient(0, 0, 0, h);
  bgGrad.addColorStop(0, "#171a20");
  bgGrad.addColorStop(0.62, "#22262f");
  bgGrad.addColorStop(1, "#15181e");
  ctx.fillStyle = bgGrad;
  ctx.fillRect(0, 0, w, h);

  const isCompact = w < 600;
  const centerX = w * 0.5;
  // On mobile/compact width, raise groundY to 0.55 so the bottom 118px console band never overlaps character portraits
  const groundY = Math.round(h * (isCompact ? 0.55 : 0.65));

  ctx.strokeStyle = "rgba(255, 255, 255, 0.038)";
  ctx.lineWidth = 1;
  const gridStep = 44;
  ctx.beginPath();
  for (let gx = (w % gridStep) * 0.5; gx < w; gx += gridStep) {
    ctx.moveTo(gx, 0);
    ctx.lineTo(gx, groundY);
  }
  for (let gy = 34; gy < groundY; gy += 36) {
    ctx.moveTo(0, gy);
    ctx.lineTo(w, gy);
  }
  ctx.stroke();

  ctx.strokeStyle = "rgba(235, 224, 40, 0.22)";
  ctx.beginPath();
  ctx.moveTo(0, groundY);
  ctx.lineTo(w, groundY);
  ctx.stroke();

  ctx.save();
  ctx.fillStyle = "rgba(235, 224, 40, 0.075)";
  for (let hx = centerX - 280; hx <= centerX + 260; hx += 60) {
    ctx.beginPath();
    ctx.moveTo(hx, groundY + 5);
    ctx.lineTo(hx + 20, groundY + 5);
    ctx.lineTo(hx + 9, groundY + 16);
    ctx.lineTo(hx - 11, groundY + 16);
    ctx.closePath();
    ctx.fill();
  }
  ctx.restore();

  ctx.strokeStyle = "rgba(255, 255, 255, 0.048)";
  ctx.beginPath();
  for (let i = -6; i <= 6; i++) {
    const xTop = centerX + i * 64;
    const xBot = centerX + i * 98;
    ctx.moveTo(xTop, groundY);
    ctx.lineTo(xBot, h);
  }
  ctx.stroke();

  if (w > 720) {
    const vigL = ctx.createLinearGradient(0, 0, centerX - 250, 0);
    vigL.addColorStop(0, "rgba(14, 16, 20, 0.55)");
    vigL.addColorStop(1, "rgba(14, 16, 20, 0)");
    ctx.fillStyle = vigL;
    ctx.fillRect(0, 0, centerX - 250, h);

    const vigR = ctx.createLinearGradient(centerX + 250, 0, w, 0);
    vigR.addColorStop(0, "rgba(14, 16, 20, 0)");
    vigR.addColorStop(1, "rgba(14, 16, 20, 0.55)");
    ctx.fillStyle = vigR;
    ctx.fillRect(centerX + 250, 0, w - (centerX + 250), h);
  }

  const activeStep = frame.activeStep;
  const opGuide = frame.operation;
  const activeBeat = frame.activeBeat;
  const beatP = frame.activeBeatLocalProgress;
  const actionElem = opGuide?.actionElement ?? "Physical";
  const palette = ELEM_PALETTES[actionElem];

  if (activeBeat?.motion === "ult_hold") {
    ctx.fillStyle = `rgba(8, 10, 14, ${(0.22 + beatP * 0.25).toFixed(3)})`;
    ctx.fillRect(0, 0, w, h);
  }

  if (!reducedMotion && frame.isHeavyImpactMoment && frame.hitPulse > 0.15) {
    const amp =
      frame.hitPulse * (activeBeat?.motion === "ult_burst" ? 5.5 : 3.8);
    const sx = Math.sin(frame.timeSec * 95) * amp;
    const sy = Math.cos(frame.timeSec * 82) * amp * 0.65;
    ctx.translate(sx, sy);
  }

  const mainHomeX = centerX - (isCompact ? 64 : 96);
  const bossHomeX = centerX + (isCompact ? 62 : 88);
  const bossCenterY = groundY - (isCompact ? 34 : 40);

  const ev = frame.enemyVisual;
  if (ev.hasTangWaterField) {
    ctx.save();
    ctx.translate(bossHomeX, groundY + 2);
    ctx.scale(1, 0.34);
    const rot = frame.timeSec * 1.4;
    ctx.strokeStyle = "rgba(37, 208, 228, 0.72)";
    ctx.lineWidth = 2.5;
    ctx.beginPath();
    ctx.arc(0, 0, 64, 0, Math.PI * 2);
    ctx.stroke();

    ctx.rotate(rot);
    ctx.strokeStyle = "rgba(165, 243, 252, 0.55)";
    ctx.setLineDash([12, 8]);
    ctx.beginPath();
    ctx.arc(0, 0, 46, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
  }

  if (ev.hasJueMatrix || frame.liveHud.jueP2?.active) {
    ctx.save();
    ctx.translate(bossHomeX, groundY + 2);
    ctx.scale(1, 0.32);
    ctx.strokeStyle = frame.liveHud.jueP2?.p2Ready
      ? "rgba(163, 230, 53, 0.92)"
      : "rgba(163, 230, 53, 0.64)";
    ctx.lineWidth = frame.liveHud.jueP2?.p2Ready ? 2.8 : 2;
    ctx.strokeRect(-56, -56, 112, 112);
    ctx.beginPath();
    ctx.moveTo(-64, 0);
    ctx.lineTo(64, 0);
    ctx.moveTo(0, -64);
    ctx.lineTo(0, 64);
    ctx.stroke();
    ctx.restore();
  }

  if (ev.hasJsspsiInkPool) {
    ctx.save();
    const bob = Math.sin(frame.timeSec * 3.2) * 3;
    const orbX = bossHomeX + 34;
    const orbY = bossCenterY - 32 + bob;
    const g = ctx.createRadialGradient(orbX, orbY, 2, orbX, orbY, 15);
    g.addColorStop(0, "#ecfdf5");
    g.addColorStop(0.5, "rgba(37, 208, 228, 0.75)");
    g.addColorStop(1, "rgba(15, 23, 42, 0)");
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.arc(orbX, orbY, 15, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  const bossKnockX =
    !reducedMotion && frame.hitPulse > 0.04
      ? frame.hitPulse * (frame.isHeavyImpactMoment ? 14 : 5)
      : 0;
  const bossBobY = reducedMotion ? 0 : Math.sin(frame.timeSec * 2.4) * 1.8;
  const bossX = bossHomeX + bossKnockX;
  const bossY = bossCenterY + bossBobY;
  const bossImg = imageCache.get(enemyAvatarUrl);

  ctx.save();
  ctx.fillStyle = "rgba(0, 0, 0, 0.48)";
  ctx.beginPath();
  ctx.ellipse(bossX, groundY + 3, 40, 10, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();

  if (ev.isStaggered) {
    ctx.save();
    ctx.strokeStyle = "rgba(251, 191, 36, 0.78)";
    ctx.setLineDash([6, 5]);
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(bossX, bossY + 4, 48, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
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

  const bossSize = isCompact ? 76 : 90;
  ctx.save();
  if (!reducedMotion && frame.isHeavyImpactMoment && frame.hitPulse > 0.25) {
    ctx.translate(bossX, bossY);
    ctx.rotate(0.06 * frame.hitPulse);
    ctx.translate(-bossX, -bossY);
  }
  if (bossImg && bossImg.complete && bossImg.naturalWidth > 0) {
    ctx.drawImage(
      bossImg,
      bossX - bossSize / 2,
      bossY - bossSize / 2 + 4,
      bossSize,
      bossSize
    );
  } else {
    drawCircularImage(
      ctx,
      undefined,
      bossX,
      bossY,
      34,
      "#e84a62",
      2.5,
      enemyName.slice(0, 1)
    );
  }

  if (frame.hitPulse > 0.12) {
    ctx.beginPath();
    ctx.arc(
      bossX - 6,
      bossY + 2,
      20 + (1 - frame.hitPulse) * (frame.isHeavyImpactMoment ? 38 : 22),
      0,
      Math.PI * 2
    );
    ctx.strokeStyle = frame.isHeavyImpactMoment ? "#ebe028" : palette.mid;
    ctx.lineWidth = frame.isHeavyImpactMoment ? 3.2 : 2;
    ctx.globalAlpha = frame.hitPulse * 0.9;
    ctx.stroke();
  }
  ctx.restore();

  if (frame.consumedStacksFlash) {
    const shPal =
      frame.consumedStacksFlash.element === "Break"
        ? ELEM_PALETTES.Fire
        : ELEM_PALETTES[frame.consumedStacksFlash.element];
    drawImpactSparks(
      ctx,
      bossX,
      bossY,
      Math.min(1, frame.stepProgress * 1.6),
      14,
      48,
      shPal,
      9
    );
  }

  const effectiveMainOp = frame.liveMainControlOp || mainControlOp;
  const mainIdx = Math.max(
    0,
    squad.findIndex((s) => s.operatorName === effectiveMainOp)
  );
  const mainSlot = squad[mainIdx] ?? squad[0];
  const offSlots = squad
    .map((slot, idx) => ({ slot, slotNumber: idx + 1 }))
    .filter((_, idx) => idx !== mainIdx);

  const followUpOp =
    activeStep?.creditedFollowUpOperator &&
    (activeStep.creditedFollowUpDamage ?? 0) > 0 &&
    (activeStep.kind !== "attack_chain" ||
      activeBeat?.isHeavyFinal ||
      frame.stepProgress >= 0.78) &&
    (activeStep.kind !== "plunging_attack" ||
      activeBeat?.motion === "plunge_slam")
      ? activeStep.creditedFollowUpOperator
      : null;

  let activeCasterPos = { x: mainHomeX, y: groundY - (isCompact ? 22 : 24) };

  offSlots.forEach(({ slot }, benchPos) => {
    const nm = slot.operatorName;
    const portraitImg = imageCache.get(resolveOperatorPortraitUrl(nm));
    const isDirectCaster =
      activeStep != null &&
      activeStep.kind !== "wait_sp" &&
      activeStep.operatorName === nm;
    const isAssist = followUpOp === nm;
    if (!isDirectCaster && !isAssist) return;

    const opMeta = getCombatOperator(nm);
    const isMeleeTeammate =
      (opMeta?.weaponType ?? 1) !== 2 && (opMeta?.weaponType ?? 1) !== 6;
    const entryOriginX = mainHomeX - (isCompact ? 32 : 52);
    const baseGroundOffset = isCompact ? 22 : 24;
    const entryOriginY = groundY - baseGroundOffset - benchPos * 8;

    let drawX = entryOriginX;
    let drawY = entryOriginY;

    if (isDirectCaster) {
      if (activeBeat?.motion === "ult_hold") {
        drawX = mainHomeX + (isCompact ? 16 : 28);
        drawY = groundY - baseGroundOffset - 2;
      } else if (activeStep.kind === "combo_skill") {
        // DISTINCT QTE COMBO ENTRY: High-angle aerial warp-in & diagonal dive strike across the Boss!
        const p = Math.min(1, frame.stepProgress);
        const warpStartX = bossX - (isCompact ? 80 : 108);
        const warpStartY = bossCenterY - (isCompact ? 46 : 58);
        const strikeX = bossX - (isCompact ? 38 : 48);
        const strikeY = groundY - baseGroundOffset - 4;
        if (p < 0.34) {
          const dive = 1 - Math.pow(1 - p / 0.34, 2.4);
          drawX = warpStartX + (strikeX - warpStartX) * dive;
          drawY = warpStartY + (strikeY - warpStartY) * dive;
        } else {
          const recoil = Math.min(1, (p - 0.34) / 0.66);
          drawX = strikeX - recoil * (isCompact ? 12 : 18);
          drawY = strikeY;
        }

        if (!reducedMotion && p < 0.5) {
          // High-speed diagonal emerald/elemental warp trail + origin diamond flash
          ctx.save();
          ctx.globalAlpha = Math.max(0, 0.85 - p * 1.6);
          ctx.strokeStyle = "#4ade80";
          ctx.shadowColor = palette.glow;
          ctx.shadowBlur = 12;
          ctx.lineWidth = 3.2;
          ctx.beginPath();
          ctx.moveTo(warpStartX, warpStartY);
          ctx.lineTo(drawX, drawY);
          ctx.stroke();

          ctx.translate(warpStartX, warpStartY);
          ctx.rotate(Math.PI / 4);
          ctx.strokeStyle = "#ffffff";
          ctx.lineWidth = 2;
          ctx.strokeRect(-7, -7, 14, 14);
          ctx.restore();
        }
      } else {
        // DISTINCT BATTLE SKILL ENTRY: Grounded tactical forward step (stays firmly on ground plane!)
        const stepIn = Math.sin(
          Math.min(1, frame.stepProgress * 1.1) * Math.PI
        );
        const targetX = isMeleeTeammate
          ? bossX - (isCompact ? 54 : 70)
          : mainHomeX + (isCompact ? 24 : 36);
        drawX =
          entryOriginX + (targetX - entryOriginX) * Math.min(1, stepIn * 1.45);
        drawY = groundY - baseGroundOffset;
      }
      activeCasterPos = { x: drawX, y: drawY };
    } else if (isAssist) {
      drawX = resolveOperatorId(nm) === OPERATOR_ID.last_rite ? bossX - 46 : mainHomeX + 34;
      drawY = resolveOperatorId(nm) === OPERATOR_ID.last_rite ? bossY - 24 : groundY - 38;
    }

    const offAirH = Math.max(0, groundY - baseGroundOffset - drawY);
    const offShadow = Math.max(0.35, 1 - offAirH / 85);
    ctx.fillStyle = "rgba(0, 0, 0, 0.42)";
    ctx.beginPath();
    ctx.ellipse(
      drawX,
      groundY + 2,
      17 * offShadow,
      4.5 * offShadow,
      0,
      0,
      Math.PI * 2
    );
    ctx.fill();

    const borderCol =
      isDirectCaster && activeStep?.kind === "combo_skill"
        ? "#4ade80"
        : isDirectCaster && activeStep?.kind === "battle_skill"
          ? "#60a5fa"
          : "#ffffff";
    drawCircularImage(
      ctx,
      portraitImg,
      drawX,
      drawY,
      isCompact ? 17 : 19,
      borderCol,
      2.4,
      nm.slice(0, 1),
      1
    );
  });

  if (mainSlot) {
    const mainName = mainSlot.operatorName;
    const mainImg = imageCache.get(resolveOperatorPortraitUrl(mainName));
    const mainIsCaster =
      activeStep != null && activeStep.operatorName === mainName;
    const mainWpn = getCombatOperator(mainName)?.weaponType ?? 1;
    const isMeleeMain = mainWpn !== 2 && mainWpn !== 6;

    const mainGroundOffset = isCompact ? 22 : 24;
    let mx = mainHomeX;
    let my = groundY - mainGroundOffset;
    let showAfterimages = false;

    if (mainIsCaster && activeBeat) {
      const engageX = isMeleeMain
        ? bossX - (isCompact ? 52 : 70)
        : mainHomeX + (isCompact ? 16 : 28);
      switch (activeBeat.motion) {
        case "light_slash": {
          const swing = Math.sin(beatP * Math.PI);
          mx =
            frame.stepProgress < 0.14
              ? mainHomeX + (engageX - mainHomeX) * (frame.stepProgress / 0.14)
              : engageX + swing * (isMeleeMain ? 12 : -4);
          showAfterimages = isMeleeMain && frame.stepProgress < 0.22;
          break;
        }
        case "heavy_windup": {
          mx = engageX - 18 * beatP;
          my = groundY - mainGroundOffset + 2 * beatP;
          ctx.save();
          ctx.strokeStyle = "#ebe028";
          ctx.lineWidth = 2.2;
          ctx.setLineDash([5, 4]);
          ctx.beginPath();
          ctx.arc(mx, my, 33 - beatP * 9, 0, Math.PI * 2);
          ctx.stroke();
          ctx.restore();
          break;
        }
        case "heavy_strike": {
          const lunge = Math.min(1, beatP * 3.0);
          mx = isMeleeMain
            ? engageX - 18 + (bossX - 52 - (engageX - 18)) * lunge
            : engageX - 8 * Math.sin(beatP * Math.PI);
          showAfterimages = isMeleeMain && beatP < 0.55;
          break;
        }
        case "jump_rise": {
          mx = mainHomeX + (bossX - 92 - mainHomeX) * beatP;
          my = groundY - mainGroundOffset - Math.sin(beatP * Math.PI * 0.5) * 48;
          showAfterimages = true;
          break;
        }
        case "plunge_slam": {
          const drop = Math.min(1, beatP * 2.3);
          const apexX = bossX - 92;
          const landX = bossX - 58;
          mx = apexX + (landX - apexX) * drop;
          my = groundY - 70 + 48 * drop;
          showAfterimages = drop < 0.95;
          break;
        }
        case "ult_hold": {
          mx = mainHomeX + 10 * beatP;
          my = groundY - mainGroundOffset - 4 * beatP;
          break;
        }
        case "qte_dash": {
          // Main-control operator casting their own Combo Skill: aerial hop + diagonal QTE dive!
          const hop = Math.sin(Math.min(1, beatP * 1.15) * Math.PI);
          mx = mainHomeX + (bossX - (isCompact ? 44 : 56) - mainHomeX) * hop;
          my = groundY - mainGroundOffset - Math.sin(Math.min(1, beatP * 1.5) * Math.PI) * 30;
          showAfterimages = hop > 0.2;
          break;
        }
        case "skill_cast":
        case "ult_burst":
        case "micro_cancel": {
          // Grounded tactical cast stance
          const surge = Math.sin(Math.min(1, beatP * 1.1) * Math.PI);
          mx =
            mainHomeX +
            (isMeleeMain ? (bossX - 68 - mainHomeX) * surge * 0.72 : 20 * surge);
          my = groundY - mainGroundOffset;
          break;
        }
        case "footwork_wait": {
          if (!reducedMotion) {
            mx = mainHomeX + Math.sin(frame.timeSec * 3.1) * 10;
            my = groundY - mainGroundOffset + Math.cos(frame.timeSec * 6.2) * 2;
          }
          break;
        }
      }
      activeCasterPos = { x: mx, y: my };
    } else if (!reducedMotion && activeStep?.kind === "wait_sp") {
      mx = mainHomeX + Math.sin(frame.timeSec * 3.1) * 10;
      my = groundY - mainGroundOffset + Math.cos(frame.timeSec * 6.2) * 2;
    }

    const airHeight = Math.max(0, groundY - 24 - my);
    const shadowScale = Math.max(0.35, 1 - airHeight / 90);
    ctx.fillStyle = "rgba(0, 0, 0, 0.48)";
    ctx.beginPath();
    ctx.ellipse(
      mx,
      groundY + 2,
      22 * shadowScale,
      5.5 * shadowScale,
      0,
      0,
      Math.PI * 2
    );
    ctx.fill();

    const zhuangMech = frame.liveHud.mechanisms.find(
      (m) => resolveOperatorId(m.operatorName) === OPERATOR_ID.zhuang_fangyi && m.label === "青霆剑"
    );
    if (zhuangMech && (zhuangMech.stacks ?? 0) > 0) {
      const cnt = zhuangMech.stacks ?? 0;
      ctx.save();
      ctx.strokeStyle = "#facc15";
      ctx.shadowColor = "rgba(250, 204, 21, 0.85)";
      ctx.shadowBlur = 8;
      ctx.lineWidth = 2.2;
      for (let s = 0; s < cnt; s++) {
        const fanAng =
          -Math.PI * 0.88 + (s / Math.max(1, cnt - 1 || 1)) * Math.PI * 0.72;
        const sx = mx - 6 + Math.cos(fanAng) * 30;
        const sy = my - 10 + Math.sin(fanAng) * 24;
        ctx.beginPath();
        ctx.moveTo(sx, sy);
        ctx.lineTo(sx + Math.cos(fanAng) * 11, sy + Math.sin(fanAng) * 11);
        ctx.stroke();
      }
      ctx.restore();
    }

    const hasFrostInfusion = frame.liveHud.mechanisms.some(
      (m) => m.label === "低温灌注"
    );
    if (hasFrostInfusion) {
      ctx.save();
      ctx.translate(mx, my + 4);
      ctx.scale(1, 0.42);
      ctx.rotate(frame.timeSec * 2.8);
      ctx.strokeStyle = "#25d0e4";
      ctx.shadowColor = "rgba(37, 208, 228, 0.85)";
      ctx.shadowBlur = 10;
      ctx.lineWidth = 2.4;
      ctx.setLineDash([16, 10]);
      ctx.beginPath();
      ctx.arc(0, 0, 31, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }

    if (frame.liveHud.activeUltDurations[OPERATOR_META[OPERATOR_ID.laevatain].name]) {
      ctx.save();
      ctx.strokeStyle = "#ff5a36";
      ctx.shadowColor = "rgba(255, 90, 54, 0.9)";
      ctx.shadowBlur = 14;
      ctx.lineWidth = 2.5;
      ctx.beginPath();
      ctx.arc(mx, my, 27 + Math.sin(frame.timeSec * 8) * 2, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }

    if (frame.liveHud.activeUltDurations[OPERATOR_META[OPERATOR_ID.yvonne].name]) {
      const orbitAng = frame.timeSec * 3.6;
      const dx = mx - 24 + Math.cos(orbitAng) * 8;
      const dy = my - 18 + Math.sin(orbitAng * 1.4) * 5;
      ctx.save();
      ctx.strokeStyle = "#25d0e4";
      ctx.fillStyle = "#ecfeff";
      ctx.shadowColor = "rgba(37, 208, 228, 0.9)";
      ctx.shadowBlur = 12;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(dx, dy, 6.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(mx, my, 27, -0.5, 1.35);
      ctx.stroke();
      ctx.restore();
    }

    if (!reducedMotion && showAfterimages) {
      drawCircularImage(
        ctx,
        mainImg,
        mx - 18,
        my - (activeBeat?.motion === "plunge_slam" ? 16 : 0),
        20,
        palette.mid,
        1,
        mainName.slice(0, 1),
        0.25
      );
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

    drawCircularImage(
      ctx,
      mainImg,
      mx,
      my,
      isCompact ? 19 : 22,
      "#ebe028",
      2.4,
      mainName.slice(0, 1)
    );

    ctx.fillStyle = "#ebe028";
    ctx.beginPath();
    ctx.moveTo(mx - 4.5, my - 30);
    ctx.lineTo(mx + 4.5, my - 30);
    ctx.lineTo(mx, my - 25.5);
    ctx.closePath();
    ctx.fill();
  }

  if (activeStep && opGuide && activeBeat) {
    const wpn = opGuide.weaponType;
    const isRanged = wpn === 2 || wpn === 6;
    const hitCenterX = bossX - 8;
    const hitCenterY = bossY + 2;
    const casterName = activeStep.operatorName;

    if (activeBeat.motion === "ult_hold") {
      ctx.save();
      const rOuter = 54 * (1 - beatP * 0.58);
      const rInner = 34 * (1 - beatP * 0.35);
      ctx.shadowColor = palette.glow;
      ctx.shadowBlur = 18;
      ctx.strokeStyle = "#ebe028";
      ctx.lineWidth = 2.8;
      ctx.beginPath();
      ctx.arc(activeCasterPos.x, activeCasterPos.y, rOuter, 0, Math.PI * 2);
      ctx.stroke();

      ctx.strokeStyle = palette.mid;
      ctx.lineWidth = 2.2;
      ctx.setLineDash([8, 5]);
      ctx.beginPath();
      ctx.arc(
        activeCasterPos.x,
        activeCasterPos.y,
        rInner,
        frame.timeSec * 5,
        frame.timeSec * 5 + Math.PI * 1.65
      );
      ctx.stroke();

      ctx.setLineDash([]);
      ctx.strokeStyle = palette.core;
      ctx.globalAlpha = 0.45 + beatP * 0.5;
      [-22, -10, 10, 22].forEach((dx, idx) => {
        const hRay = 18 + beatP * (idx % 2 === 0 ? 28 : 20);
        ctx.beginPath();
        ctx.moveTo(activeCasterPos.x + dx, groundY);
        ctx.lineTo(activeCasterPos.x + dx, groundY - hRay);
        ctx.stroke();
      });
      ctx.restore();
    } else if (activeBeat.motion === "light_slash") {
      const segIdx = (activeBeat.segmentNumber ?? 1) - 1;
      const swingVis = Math.sin(Math.pow(beatP, 0.72) * Math.PI);

      if (!isRanged) {
        const tilts = [-0.62, 0.58, -0.08, -0.45, 0.42];
        const tilt = tilts[segIdx % tilts.length];
        const rx = wpn === 3 ? 60 : wpn === 5 ? 56 : 48;
        const ry = wpn === 3 ? 40 : 32;
        const thick = wpn === 3 ? 14 : 9.5;

        if (wpn === 5 && segIdx % 2 === 1) {
          ctx.save();
          ctx.globalAlpha = swingVis;
          ctx.shadowColor = palette.glow;
          ctx.shadowBlur = 14;
          const x0 = activeCasterPos.x + 12;
          const x1 = hitCenterX + 24 * beatP;
          ctx.strokeStyle = palette.mid;
          ctx.lineWidth = 7.5;
          ctx.lineCap = "round";
          ctx.beginPath();
          ctx.moveTo(x0, activeCasterPos.y);
          ctx.lineTo(x1, hitCenterY);
          ctx.stroke();
          ctx.strokeStyle = palette.core;
          ctx.lineWidth = 2.8;
          ctx.stroke();
          ctx.restore();
        } else {
          const sweepHead = -1.35 + beatP * 2.55;
          drawCrescentSlash(
            ctx,
            hitCenterX - 8,
            hitCenterY,
            rx,
            ry,
            tilt,
            sweepHead - 1.55,
            sweepHead,
            thick,
            palette,
            swingVis
          );
          if (activeBeat.subHitCount >= 2 && beatP > 0.28) {
            drawCrescentSlash(
              ctx,
              hitCenterX - 3,
              hitCenterY - 4,
              rx * 0.88,
              ry * 0.88,
              -tilt * 0.85,
              sweepHead - 1.3,
              sweepHead + 0.2,
              thick * 0.8,
              palette,
              swingVis * 0.85
            );
          }
        }
      } else if (wpn === 6) {
        const shots = Math.max(1, activeBeat.subHitCount);
        for (let s = 0; s < shots; s++) {
          const localShot = Math.max(
            0,
            Math.min(1, (beatP - s * 0.16) / 0.55)
          );
          if (localShot <= 0 || localShot >= 1) continue;
          const startX = activeCasterPos.x + 22;
          const startY = activeCasterPos.y - 4 + (s % 2 === 0 ? -4 : 4);
          const curX = startX + (hitCenterX - startX) * localShot;
          const curY = startY + (hitCenterY - startY) * localShot;
          const tailX =
            startX + (hitCenterX - startX) * Math.max(0, localShot - 0.34);
          const tailY =
            startY + (hitCenterY - startY) * Math.max(0, localShot - 0.34);

          ctx.save();
          ctx.shadowColor = palette.glow;
          ctx.shadowBlur = 10;
          ctx.strokeStyle = palette.mid;
          ctx.lineWidth = 4;
          ctx.lineCap = "round";
          ctx.beginPath();
          ctx.moveTo(tailX, tailY);
          ctx.lineTo(curX, curY);
          ctx.stroke();

          ctx.strokeStyle = palette.core;
          ctx.lineWidth = 1.8;
          ctx.stroke();
          ctx.restore();
        }
      } else {
        const t = Math.min(1, beatP * 1.45);
        const sx = activeCasterPos.x + 22;
        const sy = activeCasterPos.y - 14;
        const ctrlY = sy - 30 * (segIdx % 2 === 0 ? 1 : -0.7);
        const bx =
          (1 - t) * (1 - t) * sx +
          2 * (1 - t) * t * ((sx + hitCenterX) * 0.5) +
          t * t * hitCenterX;
        const by =
          (1 - t) * (1 - t) * sy +
          2 * (1 - t) * t * ctrlY +
          t * t * hitCenterY;

        ctx.save();
        ctx.shadowColor = palette.glow;
        ctx.shadowBlur = 14;
        ctx.fillStyle = palette.core;
        ctx.beginPath();
        ctx.arc(bx, by, 5.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = palette.mid;
        ctx.lineWidth = 2.4;
        ctx.stroke();

        if (beatP > 0.45) {
          const sigP = (beatP - 0.45) / 0.55;
          ctx.translate(hitCenterX, hitCenterY);
          ctx.rotate(sigP * 1.6);
          ctx.globalAlpha = 1 - sigP * 0.85;
          ctx.strokeRect(
            -14 - sigP * 11,
            -14 - sigP * 11,
            28 + sigP * 22,
            28 + sigP * 22
          );
        }
        ctx.restore();
      }

      if (beatP >= 0.38) {
        drawImpactSparks(
          ctx,
          hitCenterX,
          hitCenterY,
          (beatP - 0.38) / 0.62,
          7,
          32,
          palette,
          segIdx + 1
        );
      }
    } else if (activeBeat.motion === "heavy_strike") {
      const fade = Math.max(0, 1 - beatP * 0.78);
      if (!isRanged) {
        drawCrescentSlash(
          ctx,
          hitCenterX - 5,
          hitCenterY,
          wpn === 3 ? 76 : 64,
          wpn === 3 ? 50 : 42,
          -0.5,
          -1.6,
          1.25,
          wpn === 3 ? 18 : 14,
          palette,
          fade
        );
        drawCrescentSlash(
          ctx,
          hitCenterX - 2,
          hitCenterY,
          wpn === 3 ? 68 : 58,
          wpn === 3 ? 45 : 38,
          0.55,
          -1.4,
          1.35,
          11,
          ELEM_PALETTES.Pulse,
          fade * 0.88
        );
      } else {
        ctx.save();
        ctx.globalAlpha = fade;
        ctx.shadowColor = palette.glow;
        ctx.shadowBlur = 18;
        const sx = activeCasterPos.x + 24;
        const sy = activeCasterPos.y - 6;
        ctx.strokeStyle = palette.mid;
        ctx.lineWidth = 13 * fade;
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.moveTo(sx, sy);
        ctx.lineTo(bossX + 30, hitCenterY);
        ctx.stroke();

        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 4.5 * fade;
        ctx.stroke();
        ctx.restore();
      }

      ctx.save();
      ctx.globalAlpha = fade;
      ctx.strokeStyle = "#ebe028";
      ctx.lineWidth = 2.8;
      ctx.beginPath();
      ctx.ellipse(
        bossX - 6,
        groundY + 2,
        22 + beatP * 50,
        6 + beatP * 13,
        0,
        0,
        Math.PI * 2
      );
      ctx.stroke();
      ctx.restore();

      drawImpactSparks(
        ctx,
        hitCenterX,
        hitCenterY,
        beatP,
        16,
        58,
        palette,
        77
      );
    } else if (activeBeat.motion === "plunge_slam") {
      const fade = Math.max(0, 1 - beatP * 0.72);
      ctx.save();
      ctx.globalAlpha = fade;
      ctx.shadowColor = palette.glow;
      ctx.shadowBlur = 18;
      ctx.strokeStyle = "#ebe028";
      ctx.lineWidth = 8;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(bossX - 46, 44);
      ctx.lineTo(bossX - 8, groundY);
      ctx.stroke();
      ctx.restore();

      if (resolveOperatorId(followUpOp) === OPERATOR_ID.tangtang) {
        const wPal = ELEM_PALETTES.Cryst;
        ctx.save();
        ctx.globalAlpha = fade;
        ctx.shadowColor = wPal.glow;
        ctx.shadowBlur = 18;
        [-22, 0, 22].forEach((dx, idx) => {
          const colH = (idx === 1 ? 108 : 82) * Math.min(1, beatP * 2.2);
          const grad = ctx.createLinearGradient(
            bossX + dx,
            groundY,
            bossX + dx,
            groundY - colH
          );
          grad.addColorStop(0, "rgba(37, 208, 228, 0.92)");
          grad.addColorStop(0.6, "rgba(165, 243, 252, 0.75)");
          grad.addColorStop(1, "rgba(240, 249, 255, 0)");
          ctx.fillStyle = grad;
          ctx.fillRect(bossX + dx - 10, groundY - colH, 20, colH);
        });
        ctx.restore();
      }
      drawImpactSparks(
        ctx,
        hitCenterX,
        groundY - 12,
        beatP,
        16,
        60,
        resolveOperatorId(followUpOp) === OPERATOR_ID.tangtang ? ELEM_PALETTES.Cryst : palette,
        42
      );
    } else if (
      activeBeat.motion === "skill_cast" ||
      activeBeat.motion === "micro_cancel"
    ) {
      // BATTLE SKILL VISUAL SIGNATURE: Grounded Tactical Array Ring + Rising Pillar + [1..4 战技] Callout
      const fade = Math.max(0, 1 - beatP * 0.72);
      const skUrl = resolveStepSkillIcon(
        casterName,
        activeStep.kind,
        activeStep.actionLabel
      );
      const skImg = imageCache.get(skUrl);

      // Grounded Double Tactical Ring + Upward Elemental Cast Column under Caster
      ctx.save();
      ctx.globalAlpha = fade * 0.92;
      ctx.shadowColor = palette.glow;
      ctx.shadowBlur = 14;
      ctx.strokeStyle = "#60a5fa";
      ctx.lineWidth = 2.4;
      ctx.beginPath();
      ctx.ellipse(
        activeCasterPos.x,
        groundY + 2,
        20 + beatP * 24,
        6 + beatP * 6,
        0,
        0,
        Math.PI * 2
      );
      ctx.stroke();

      ctx.strokeStyle = palette.mid;
      ctx.setLineDash([7, 4]);
      ctx.beginPath();
      ctx.ellipse(
        activeCasterPos.x,
        groundY + 2,
        14 + beatP * 14,
        4.5 + beatP * 4,
        0,
        0,
        Math.PI * 2
      );
      ctx.stroke();
      ctx.setLineDash([]);

      if (beatP < 0.45) {
        const colAlpha = (1 - beatP / 0.45) * 0.42;
        const colGrad = ctx.createLinearGradient(
          activeCasterPos.x,
          groundY,
          activeCasterPos.x,
          groundY - 62
        );
        colGrad.addColorStop(0, palette.mid);
        colGrad.addColorStop(1, "rgba(15, 23, 42, 0)");
        ctx.globalAlpha = colAlpha;
        ctx.fillStyle = colGrad;
        ctx.fillRect(activeCasterPos.x - 16, groundY - 62, 32, 62);
      }
      ctx.restore();

      // Floating [1..4 战技] Tactical Callout Pill Above Caster
      if (beatP < 0.74) {
        const pillAlpha = Math.max(0, 1 - Math.max(0, beatP - 0.5) / 0.24);
        const badgeY = Math.max(36, activeCasterPos.y - 36);
        const tagText =
          activeBeat.motion === "micro_cancel"
            ? `${opGuide.slotNumber} 派生`
            : `${opGuide.slotNumber} 战技`;
        ctx.save();
        ctx.globalAlpha = pillAlpha;
        ctx.fillStyle = "rgba(23, 39, 64, 0.94)";
        ctx.strokeStyle = "#60a5fa";
        ctx.lineWidth = 1.6;
        const bw = 54;
        const bh = 18;
        const bx = activeCasterPos.x - bw / 2;
        const by = badgeY - bh / 2;
        ctx.beginPath();
        ctx.roundRect(bx, by, bw, bh, 4);
        ctx.fill();
        ctx.stroke();
        if (skImg && skImg.complete && skImg.naturalWidth > 0) {
          ctx.drawImage(skImg, bx + 3, by + 2, 14, 14);
        }
        ctx.fillStyle = "#ffffff";
        ctx.font = "800 10.5px Inter, sans-serif";
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(tagText, bx + 19, badgeY + 0.5);
        ctx.restore();
      }

      if (resolveOperatorId(casterName) === OPERATOR_ID.last_rite || resolveOperatorId(casterName) === OPERATOR_ID.xaihi) {
        ctx.save();
        ctx.globalAlpha = fade;
        ctx.shadowColor = palette.glow;
        ctx.shadowBlur = 18;
        ctx.strokeStyle = palette.mid;
        ctx.lineWidth = 3.5;
        ctx.beginPath();
        ctx.arc(mainHomeX, groundY - 24, 18 + beatP * 32, 0, Math.PI * 2);
        ctx.stroke();

        drawCrescentSlash(
          ctx,
          mainHomeX + 10,
          groundY - 26,
          42,
          34,
          -0.4,
          -1.5,
          1.4,
          11,
          palette,
          fade
        );
        ctx.restore();
      } else if (resolveOperatorId(casterName) === OPERATOR_ID.zhuang_fangyi || resolveOperatorId(casterName) === OPERATOR_ID.perlica) {
        const swordCnt =
          resolveOperatorId(casterName) === OPERATOR_ID.zhuang_fangyi
            ? Math.max(
                3,
                Math.min(
                  6,
                  frame.liveHud.mechanisms.find((m) => m.label === "青霆剑")
                    ?.stacks ?? 3
                )
              )
            : 3;
        ctx.save();
        ctx.shadowColor = palette.glow;
        ctx.shadowBlur = 16;
        for (let s = 0; s < swordCnt; s++) {
          const localT = Math.max(
            0,
            Math.min(1, (beatP - s * 0.08) / 0.55)
          );
          if (localT <= 0) continue;
          const sx = bossX - 24 + (s - (swordCnt - 1) * 0.5) * 14;
          const yTop = 28;
          const yBot = yTop + (groundY - yTop) * Math.min(1, localT * 1.6);
          ctx.globalAlpha = Math.max(0, 1 - Math.max(0, localT - 0.55) * 2);
          ctx.strokeStyle = palette.mid;
          ctx.lineWidth = s === swordCnt - 1 ? 8 : 5;
          ctx.beginPath();
          ctx.moveTo(sx, yTop);
          ctx.lineTo(sx, yBot);
          ctx.stroke();
          ctx.strokeStyle = "#ffffff";
          ctx.lineWidth = 2.2;
          ctx.stroke();
        }
        ctx.restore();
      } else if (resolveOperatorId(casterName) === OPERATOR_ID.tangtang) {
        ctx.save();
        ctx.globalAlpha = fade;
        ctx.shadowColor = palette.glow;
        ctx.shadowBlur = 16;
        [-14, 12].forEach((dx, idx) => {
          const hCol = (idx === 0 ? 88 : 70) * Math.min(1, beatP * 2.1);
          const g = ctx.createLinearGradient(
            bossX + dx,
            groundY,
            bossX + dx,
            groundY - hCol
          );
          g.addColorStop(0, "rgba(37, 208, 228, 0.9)");
          g.addColorStop(0.7, "rgba(165, 243, 252, 0.65)");
          g.addColorStop(1, "rgba(240, 249, 255, 0)");
          ctx.fillStyle = g;
          ctx.fillRect(bossX + dx - 8, groundY - hCol, 16, hCol);
        });
        ctx.restore();
      } else if (resolveOperatorId(casterName) === OPERATOR_ID.si || resolveOperatorId(casterName) === OPERATOR_ID.arcane) {
        ctx.save();
        ctx.globalAlpha = fade;
        ctx.shadowColor = palette.glow;
        ctx.shadowBlur = 18;
        ctx.strokeStyle = palette.mid;
        ctx.lineWidth = 2.6;
        ctx.beginPath();
        ctx.ellipse(
          bossX,
          groundY + 1,
          24 + beatP * 44,
          8 + beatP * 14,
          0,
          0,
          Math.PI * 2
        );
        ctx.stroke();
        ctx.restore();

        drawCrescentSlash(
          ctx,
          hitCenterX,
          hitCenterY,
          58,
          38,
          -0.32,
          -1.45,
          1.35,
          13,
          palette,
          fade
        );
        drawCrescentSlash(
          ctx,
          hitCenterX,
          hitCenterY,
          48,
          32,
          0.48,
          -1.2,
          1.2,
          9,
          palette,
          fade * 0.82
        );
      } else {
        const waveX =
          activeCasterPos.x +
          18 +
          (hitCenterX - (activeCasterPos.x + 18)) * Math.min(1, beatP * 1.9);
        drawCrescentSlash(
          ctx,
          waveX,
          hitCenterY,
          60,
          42,
          -0.36,
          -1.45,
          1.35,
          14,
          palette,
          fade
        );
        drawCrescentSlash(
          ctx,
          hitCenterX,
          hitCenterY,
          50,
          35,
          0.52,
          -1.25,
          1.25,
          10,
          palette,
          fade * 0.82
        );
        ctx.save();
        ctx.globalAlpha = fade * 0.85;
        ctx.strokeStyle = palette.mid;
        ctx.lineWidth = 2.4;
        ctx.beginPath();
        ctx.ellipse(
          bossX - 4,
          groundY + 2,
          18 + beatP * 40,
          5 + beatP * 11,
          0,
          0,
          Math.PI * 2
        );
        ctx.stroke();
        ctx.restore();
      }

      if (beatP >= 0.2) {
        drawImpactSparks(
          ctx,
          hitCenterX,
          hitCenterY,
          (beatP - 0.2) / 0.8,
          13,
          48,
          palette,
          activeStep.index
        );
      }
    } else if (activeBeat.motion === "qte_dash") {
      // COMBO SKILL VISUAL SIGNATURE: Chain-Link Tether + Rotating Diamond Boss Reticle + [E 连携] Callout + X-Cross Chain Slash!
      const fade = Math.max(0, 1 - beatP * 0.68);
      const skUrl = resolveStepSkillIcon(
        casterName,
        "combo_skill",
        activeStep.actionLabel
      );
      const skImg = imageCache.get(skUrl);

      // 1. Emerald/Gold QTE Chain-Link Tether from Main Ground Position -> Boss Diamond Reticle
      ctx.save();
      ctx.globalAlpha = fade * 0.95;
      ctx.shadowColor = "rgba(74, 222, 128, 0.9)";
      ctx.shadowBlur = 14;
      ctx.strokeStyle = "#4ade80";
      ctx.lineWidth = 2.4;
      ctx.setLineDash([8, 5]);
      ctx.beginPath();
      ctx.moveTo(mainHomeX + 14, groundY - 22);
      ctx.quadraticCurveTo(
        (mainHomeX + hitCenterX) * 0.5,
        bossCenterY - 42,
        hitCenterX,
        hitCenterY
      );
      ctx.stroke();
      ctx.setLineDash([]);

      // 2. Rotating Tactical Diamond Target-Lock Reticle on Boss
      const diamondScale = 24 + beatP * 20;
      ctx.translate(hitCenterX, hitCenterY);
      ctx.rotate(Math.PI / 4 + beatP * 0.55);
      ctx.strokeStyle = "#ebe028";
      ctx.lineWidth = 2.6;
      ctx.strokeRect(
        -diamondScale * 0.5,
        -diamondScale * 0.5,
        diamondScale,
        diamondScale
      );
      ctx.strokeStyle = "#4ade80";
      ctx.lineWidth = 1.8;
      const outerD = diamondScale + 12;
      ctx.strokeRect(-outerD * 0.5, -outerD * 0.5, outerD, outerD);
      ctx.restore();

      // 3. Sharp Diagonal X-Cross Chain Burst Slashes (visually distinct from curved battle skill waves)
      ctx.save();
      ctx.globalAlpha = fade;
      ctx.shadowColor = palette.glow;
      ctx.shadowBlur = 18;
      const slashLen = isCompact ? 46 : 58;
      [
        [-slashLen, -slashLen * 0.68, slashLen, slashLen * 0.68],
        [-slashLen * 0.85, slashLen * 0.62, slashLen * 0.85, -slashLen * 0.62],
      ].forEach(([x0, y0, x1, y1], idx) => {
        ctx.strokeStyle = idx === 0 ? palette.mid : "#4ade80";
        ctx.lineWidth = idx === 0 ? 7.5 : 5.5;
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.moveTo(hitCenterX + x0, hitCenterY + y0);
        ctx.lineTo(hitCenterX + x1, hitCenterY + y1);
        ctx.stroke();

        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 2.2;
        ctx.stroke();
      });
      ctx.restore();

      // 4. Floating [E 连携] Emerald Badge Above Diving Combo Caster
      if (beatP < 0.78) {
        const pillAlpha = Math.max(0, 1 - Math.max(0, beatP - 0.54) / 0.24);
        const badgeY = Math.max(34, activeCasterPos.y - 34);
        const bw = 54;
        const bh = 18;
        const bx = activeCasterPos.x - bw / 2;
        const by = badgeY - bh / 2;
        ctx.save();
        ctx.globalAlpha = pillAlpha;
        ctx.fillStyle = "rgba(18, 56, 41, 0.95)";
        ctx.strokeStyle = "#4ade80";
        ctx.lineWidth = 1.8;
        ctx.beginPath();
        ctx.roundRect(bx, by, bw, bh, 4);
        ctx.fill();
        ctx.stroke();
        if (skImg && skImg.complete && skImg.naturalWidth > 0) {
          ctx.drawImage(skImg, bx + 3, by + 2, 14, 14);
        }
        ctx.fillStyle = "#ebe028";
        ctx.font = "900 10.5px Inter, sans-serif";
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText("E 连携", bx + 19, badgeY + 0.5);
        ctx.restore();
      }

      if (beatP >= 0.16) {
        drawImpactSparks(
          ctx,
          hitCenterX,
          hitCenterY,
          (beatP - 0.16) / 0.84,
          14,
          54,
          palette,
          activeStep.index
        );
      }
    } else if (activeBeat.motion === "ult_burst") {
      const fade = Math.max(0, 1 - beatP * 0.68);
      const isJueP2 = activeStep.kind === "ultimate_p2";

      if (beatP < 0.18) {
        ctx.save();
        ctx.fillStyle = palette.glow;
        ctx.globalAlpha = (1 - beatP / 0.18) * 0.22;
        ctx.fillRect(0, 0, w, h);
        ctx.restore();
      }

      if (isJueP2) {
        ctx.save();
        ctx.globalAlpha = fade;
        ctx.shadowColor = ELEM_PALETTES.Natural.glow;
        ctx.shadowBlur = 22;
        const beamGrad = ctx.createLinearGradient(
          activeCasterPos.x,
          activeCasterPos.y,
          bossX + 70,
          hitCenterY
        );
        beamGrad.addColorStop(0, "#ecfdf5");
        beamGrad.addColorStop(0.45, "rgba(163, 230, 53, 0.92)");
        beamGrad.addColorStop(1, "rgba(163, 230, 53, 0)");
        ctx.fillStyle = beamGrad;
        ctx.beginPath();
        ctx.moveTo(activeCasterPos.x + 12, activeCasterPos.y - 6);
        ctx.lineTo(bossX + 86, hitCenterY - 46);
        ctx.lineTo(bossX + 86, hitCenterY + 38);
        ctx.closePath();
        ctx.fill();
        ctx.restore();
      }

      ctx.save();
      ctx.globalAlpha = fade;
      ctx.shadowColor = palette.glow;
      ctx.shadowBlur = 22;
      ctx.strokeStyle = palette.mid;
      ctx.lineWidth = 4.5;
      ctx.beginPath();
      ctx.arc(hitCenterX, hitCenterY, 18 + beatP * 68, 0, Math.PI * 2);
      ctx.stroke();

      ctx.strokeStyle = "#ebe028";
      ctx.lineWidth = 2.8;
      ctx.beginPath();
      ctx.arc(hitCenterX, hitCenterY, 10 + beatP * 42, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();

      drawCrescentSlash(
        ctx,
        hitCenterX,
        hitCenterY,
        82,
        52,
        -0.28,
        -1.7,
        1.5,
        19,
        palette,
        fade
      );
      drawCrescentSlash(
        ctx,
        hitCenterX,
        hitCenterY,
        72,
        46,
        0.45,
        -1.5,
        1.4,
        13,
        palette,
        fade * 0.85
      );

      drawImpactSparks(
        ctx,
        hitCenterX,
        hitCenterY,
        beatP,
        18,
        68,
        palette,
        activeStep.index + 31
      );
    }

    if (resolveOperatorId(followUpOp) === OPERATOR_ID.last_rite) {
      drawCrescentSlash(
        ctx,
        hitCenterX,
        hitCenterY - 6,
        58,
        48,
        1.15,
        -1.4,
        1.3,
        13,
        ELEM_PALETTES.Cryst,
        Math.max(0.25, frame.hitPulse)
      );
    } else if (resolveOperatorId(followUpOp) === OPERATOR_ID.arcane) {
      ctx.save();
      ctx.globalAlpha = Math.max(0.35, frame.hitPulse);
      ctx.shadowColor = ELEM_PALETTES.Natural.glow;
      ctx.shadowBlur = 18;
      ctx.fillStyle = "rgba(163, 230, 53, 0.86)";
      ctx.fillRect(hitCenterX - 7, 38, 14, groundY - 38);
      ctx.fillStyle = "#ecfdf5";
      ctx.fillRect(hitCenterX - 2.5, 38, 5, groundY - 38);
      ctx.restore();
    }

    if (frame.liveBeatDamage > 0 && beatP >= 0.2) {
      const floatP = Math.min(1, (beatP - 0.2) / 0.8);
      const popY = bossY - 36 - floatP * 15;
      const rawInt = Math.max(1, Math.round(frame.liveBeatDamage));
      const numText =
        rawInt >= 1_000_000
          ? `${(rawInt / 10_000).toFixed(1)}万`
          : String(rawInt);

      ctx.save();
      ctx.globalAlpha = Math.max(0, 1 - Math.max(0, floatP - 0.68) / 0.32);
      ctx.font = `${
        activeBeat.isHeavyFinal ? "800 24px" : "700 18px"
      } 'Barlow Condensed', Inter, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.lineWidth = 3.8;
      ctx.strokeStyle = "rgba(11, 14, 19, 0.92)";
      ctx.strokeText(numText, bossX - 5, popY);
      ctx.fillStyle = palette.dmgText;
      ctx.fillText(numText, bossX - 5, popY);
      ctx.restore();
    }
  }

  ctx.restore();
}
