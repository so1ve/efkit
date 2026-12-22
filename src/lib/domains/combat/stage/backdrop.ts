import {
  drawGlowRing,
  resolveOwnerPalette,
  withAlpha,
  type StageRenderContext,
} from "./primitives";

export function renderStageBackdrop(stage: StageRenderContext): void {
  const { ctx, width: w, height: h, geometry, frame, squad, theme } = stage;
  const { centerX, groundY, bossHomeX } = geometry;

  const bgGrad = ctx.createLinearGradient(0, 0, 0, h);
  bgGrad.addColorStop(0, theme.bgTop);
  bgGrad.addColorStop(0.62, theme.bgMid);
  bgGrad.addColorStop(1, theme.bgBot);
  ctx.fillStyle = bgGrad;
  ctx.fillRect(0, 0, w, h);

  // Subtle architectural grid above horizon
  ctx.strokeStyle = theme.gridColor;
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

  // Industrial horizon rule & caution chevrons
  ctx.strokeStyle = withAlpha(theme.accent, 0.22);
  ctx.beginPath();
  ctx.moveTo(0, groundY);
  ctx.lineTo(w, groundY);
  ctx.stroke();

  ctx.save();
  ctx.fillStyle = withAlpha(theme.accent, 0.075);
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

  // Perspective floor lines
  ctx.strokeStyle = "rgba(255, 255, 255, 0.048)";
  ctx.beginPath();
  for (let i = -6; i <= 6; i += 1) {
    ctx.moveTo(centerX + i * 64, groundY);
    ctx.lineTo(centerX + i * 98, h);
  }
  ctx.stroke();

  // Side lighting vignettes on wide stages
  if (w > 720) {
    const vigL = ctx.createLinearGradient(0, 0, centerX - 250, 0);
    vigL.addColorStop(0, theme.vignetteColor);
    vigL.addColorStop(1, "rgba(14, 16, 20, 0)");
    ctx.fillStyle = vigL;
    ctx.fillRect(0, 0, centerX - 250, h);

    const vigR = ctx.createLinearGradient(centerX + 250, 0, w, 0);
    vigR.addColorStop(0, "rgba(14, 16, 20, 0)");
    vigR.addColorStop(1, theme.vignetteColor);
    ctx.fillStyle = vigR;
    ctx.fillRect(centerX + 250, 0, w - (centerX + 250), h);
  }

  // Generic ambient elemental field overlays from enemyVisual.fields
  const drawnFieldSlots = new Set<number>();
  for (const field of frame.enemyVisual.fields) {
    drawnFieldSlots.add(field.ownerSlot);
    const fPal = resolveOwnerPalette(field.ownerSlot, field.visualTag, squad);
    const p2 = frame.liveHud.ultP2BySlot[field.ownerSlot];
    const isMatrix =
      field.visualTag.includes("matrix") || field.visualTag.includes("grid");

    if (isMatrix) {
      ctx.save();
      ctx.translate(bossHomeX, groundY + 2);
      ctx.scale(1, 0.32);
      ctx.strokeStyle = withAlpha(fPal.mid, p2?.ready ? 0.92 : 0.64);
      ctx.lineWidth = p2?.ready ? 2.8 : 2;
      ctx.strokeRect(-56, -56, 112, 112);
      ctx.beginPath();
      ctx.moveTo(-64, 0);
      ctx.lineTo(64, 0);
      ctx.moveTo(0, -64);
      ctx.lineTo(0, 64);
      ctx.stroke();
      ctx.restore();
    } else {
      drawGlowRing(ctx, bossHomeX, groundY + 2, 64, 22, withAlpha(fPal.mid, 0.72), 2.5, {
        glowColor: fPal.glow,
        glowBlur: 10,
      });
      ctx.save();
      ctx.translate(bossHomeX, groundY + 2);
      ctx.scale(1, 0.34);
      ctx.rotate(frame.timeSec * 1.4);
      ctx.strokeStyle = withAlpha(fPal.spark, 0.55);
      ctx.lineWidth = 2;
      ctx.setLineDash([12, 8]);
      ctx.beginPath();
      ctx.arc(0, 0, 46, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }
  }

  // Generic P2 ultimate array indicator if active on a slot without a field
  for (const p2 of Object.values(frame.liveHud.ultP2BySlot)) {
    if (!p2.active || drawnFieldSlots.has(p2.slot)) continue;
    const p2Pal = resolveOwnerPalette(p2.slot, "", squad);
    drawGlowRing(
      ctx,
      bossHomeX,
      groundY + 2,
      58,
      19,
      withAlpha(p2Pal.mid, p2.ready ? 0.88 : 0.55),
      p2.ready ? 2.6 : 1.8,
      { dash: p2.ready ? undefined : [10, 6], glowColor: p2Pal.glow, glowBlur: 10 },
    );
  }

  // Ultimate hold dramatic dim backdrop
  if (frame.activeBeat?.motion === "ult_hold") {
    const dimAlpha = 0.22 + frame.activeBeatLocalProgress * 0.25;
    ctx.fillStyle = `rgba(8, 10, 14, ${dimAlpha.toFixed(3)})`;
    ctx.fillRect(0, 0, w, h);
  }
}
