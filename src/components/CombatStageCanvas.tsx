import { useEffect, useMemo, useRef, useState } from "react";
import {
  COMBAT_CATALOG,
  formatSpBars,
  OFFICIAL_INFLICTION_ICONS,
  resolveEnemyOfficialStatusTiles,
  resolveStepSkillIcon,
  type CombatElement,
  type LitComboPrompt,
  type OperatorCombatLoadout,
  type OperatorMechanismBadge,
  type PlaybackFrameSnapshot,
} from "../lib/combat";
import { CATALOG_BY_NAME } from "../lib/game-data";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SlashDivider } from "./OperatorControls";

interface ElemPalette {
  core: string;
  mid: string;
  glow: string;
  spark: string;
  dmgText: string;
}

const ELEM_PALETTES: Record<CombatElement, ElemPalette> = {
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

function resolveOperatorPortraitUrl(name: string): string {
  if (name === "管理员") {
    return "/images/operators/portrait_chr_0002_endminm.png";
  }
  return CATALOG_BY_NAME.get(name)?.portrait ?? "";
}

function polarToCartesian(cx: number, cy: number, r: number, degFromTop: number) {
  const rad = ((degFromTop - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

function describeArcPath(
  cx: number,
  cy: number,
  r: number,
  startDeg: number,
  endDeg: number
): string {
  const clampedSpan = Math.max(0.5, Math.min(359.5, endDeg - startDeg));
  const start = polarToCartesian(cx, cy, r, startDeg);
  const end = polarToCartesian(cx, cy, r, startDeg + clampedSpan);
  const largeArc = clampedSpan <= 180 ? "0" : "1";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} 1 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}

/**
 * Official Endfield 4-Arc Infliction / Armor Break Stack Ring next to Boss HP bar.
 */
function OfficialStackArcBadge({
  kind,
  stacks,
  isConsuming = false,
}: {
  kind: Exclude<CombatElement, "Physical"> | "Break";
  stacks: number;
  isConsuming?: boolean;
}) {
  const meta = OFFICIAL_INFLICTION_ICONS[kind];
  const segments: ReadonlyArray<[number, number]> = [
    [9, 81],
    [99, 171],
    [189, 261],
    [279, 351],
  ];

  return (
    <div
      title={`${meta.label} ${stacks}层`}
      className={`relative inline-flex h-7.5 w-7.5 shrink-0 items-center justify-center transition-transform ${
        isConsuming ? "scale-118" : ""
      }`}
    >
      {isConsuming && (
        <span
          aria-hidden="true"
          style={{ borderColor: meta.accent }}
          className="pointer-events-none absolute inset-0 animate-ping rounded-full border-2 opacity-75"
        />
      )}
      <svg
        viewBox="0 0 32 32"
        className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
        aria-hidden="true"
      >
        {segments.map(([a0, a1], idx) => {
          const lit = idx < stacks;
          return (
            <path
              key={`arc-${idx}`}
              d={describeArcPath(16, 16, 13.8, a0, a1)}
              fill="none"
              stroke={lit ? "#ffffff" : "rgba(255, 255, 255, 0.2)"}
              strokeWidth={lit ? 2.6 : 1.7}
              strokeLinecap="round"
              style={
                lit
                  ? {
                      filter: `drop-shadow(0 0 3px ${meta.accent})`,
                    }
                  : undefined
              }
            />
          );
        })}
      </svg>

      <span
        style={{
          backgroundColor: meta.plateBg,
          borderColor: `${meta.accent}88`,
        }}
        className="relative inline-flex h-[21px] w-[21px] items-center justify-center rounded-full border shadow-xs"
      >
        <img
          src={meta.hudIcon}
          alt={meta.label}
          className="h-3.5 w-3.5 object-contain"
          draggable={false}
        />
      </span>
    </div>
  );
}

/**
 * Official Endfield Personal Mechanism Gauge Medallion displayed immediately
 * beside the bottom-center SP & HP HUD (e.g. 祀 笔意真伤+20s环, 莱万汀 熔火1~4,
 * 庄方宜 青霆剑0~9, 提弗洛斯 启示0~8 / 猎矢0~4, 汤汤 涡流, 骏卫 铁誓, 小刻 热切/武器, etc.).
 */
function OperatorMechanismMedallion({
  badge,
}: {
  badge: OperatorMechanismBadge;
}) {
  const accent = ELEM_PALETTES[badge.element].mid;
  const r = 13.5;
  const circ = 2 * Math.PI * r;
  const hasStacks =
    badge.maxStacks != null && badge.maxStacks > 0 && badge.stacks != null;
  const hasTimer =
    badge.remainSec != null && badge.totalSec != null && badge.totalSec > 0;

  return (
    <div
      title={`${badge.operatorName} ${badge.label}：${badge.valueText}${
        hasTimer ? ` (${badge.remainSec?.toFixed(1)}s)` : ""
      }`}
      className="flex shrink-0 flex-col items-center"
    >
      <div className="relative inline-flex h-[31px] w-[31px] items-center justify-center">
        <svg
          viewBox="0 0 32 32"
          className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
          aria-hidden="true"
        >
          <circle
            cx="16"
            cy="16"
            r="12"
            fill="rgba(16, 20, 26, 0.9)"
            stroke="rgba(255, 255, 255, 0.18)"
            strokeWidth="1"
          />

          {hasStacks && badge.maxStacks! <= 9 ? (
            badge.maxStacks === 1 ? (
              <circle
                cx="16"
                cy="16"
                r={r}
                fill="none"
                stroke={badge.stacks! >= 1 ? accent : "rgba(255,255,255,0.2)"}
                strokeWidth="2.4"
              />
            ) : (
              Array.from({ length: badge.maxStacks! }, (_, idx) => {
                const stepDeg = 360 / badge.maxStacks!;
                const gap = badge.maxStacks! >= 7 ? 7 : 11;
                const a0 = idx * stepDeg + gap * 0.5;
                const a1 = (idx + 1) * stepDeg - gap * 0.5;
                const lit = idx < (badge.stacks ?? 0);
                return (
                  <path
                    key={`pip-${idx}`}
                    d={describeArcPath(16, 16, r, a0, a1)}
                    fill="none"
                    stroke={lit ? accent : "rgba(255, 255, 255, 0.18)"}
                    strokeWidth={lit ? 2.5 : 1.7}
                    strokeLinecap="round"
                    style={
                      lit
                        ? { filter: `drop-shadow(0 0 3px ${accent})` }
                        : undefined
                    }
                  />
                );
              })
            )
          ) : hasStacks ? (
            <>
              <circle
                cx="16"
                cy="16"
                r={r}
                fill="none"
                stroke="rgba(255, 255, 255, 0.18)"
                strokeWidth="2.2"
              />
              <circle
                cx="16"
                cy="16"
                r={r}
                fill="none"
                stroke={accent}
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeDasharray={circ}
                strokeDashoffset={
                  circ *
                  (1 -
                    Math.max(
                      0,
                      Math.min(1, (badge.stacks ?? 0) / badge.maxStacks!)
                    ))
                }
                transform="rotate(-90 16 16)"
                style={{ filter: `drop-shadow(0 0 3px ${accent})` }}
              />
            </>
          ) : hasTimer ? (
            <>
              <circle
                cx="16"
                cy="16"
                r={r}
                fill="none"
                stroke="rgba(255, 255, 255, 0.18)"
                strokeWidth="2.2"
              />
              <circle
                cx="16"
                cy="16"
                r={r}
                fill="none"
                stroke={accent}
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeDasharray={circ}
                strokeDashoffset={
                  circ *
                  (1 -
                    Math.max(
                      0,
                      Math.min(1, badge.remainSec! / badge.totalSec!)
                    ))
                }
                transform="rotate(-90 16 16)"
                style={{ filter: `drop-shadow(0 0 3px ${accent})` }}
              />
            </>
          ) : (
            <circle
              cx="16"
              cy="16"
              r={r}
              fill="none"
              stroke={accent}
              strokeWidth="2.2"
            />
          )}
        </svg>

        {/* Faint Skill Icon Watermark + Bold Live Value */}
        <img
          src={badge.icon}
          alt=""
          className="pointer-events-none absolute h-4 w-4 object-contain opacity-32"
          draggable={false}
        />
        <span className="relative z-[1] whitespace-nowrap font-display-num text-[9.5px] leading-none font-extrabold tracking-tight tabular-nums text-white drop-shadow-[0_1px_2px_rgba(0,0,0,0.95)]">
          {badge.valueText}
        </span>
      </div>

      <span
        style={{ color: accent }}
        className="mt-0.5 max-w-[38px] truncate text-[8.5px] leading-none font-bold drop-shadow-xs"
      >
        {badge.label.slice(0, 4)}
      </span>
    </div>
  );
}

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

export function CombatStageCanvas({
  squad,
  mainControlOp,
  enemyId,
  enemyName,
  enemyLevel,
  frame,
  onClickComboPrompt,
}: {
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  enemyId: string;
  enemyName: string;
  enemyLevel: number;
  frame: PlaybackFrameSnapshot;
  onClickComboPrompt: (prompt: LitComboPrompt) => void;
}) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const imgCacheRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const [imgTick, setImgTick] = useState(0);
  const [canvasSize, setCanvasSize] = useState<{ w: number; h: number }>({
    w: 760,
    h: 254,
  });

  useEffect(() => {
    const urls = new Set<string>();
    for (const s of squad) {
      const p = resolveOperatorPortraitUrl(s.operatorName);
      if (p) urls.add(p);
    }
    urls.add(resolveEnemyAvatar(enemyId));
    if (frame.activeStep && frame.activeStep.kind !== "wait_sp") {
      const sk = resolveStepSkillIcon(
        frame.activeStep.operatorName,
        frame.activeStep.kind,
        frame.activeStep.actionLabel
      );
      if (sk) urls.add(sk);
    }
    for (const ov of Object.values(frame.liveHud.battleSkillOverride)) {
      if (ov?.icon) urls.add(ov.icon);
    }
    for (const url of urls) {
      if (!imgCacheRef.current.has(url)) {
        const img = new Image();
        img.decoding = "async";
        img.onload = () => setImgTick((n) => n + 1);
        img.src = url;
        imgCacheRef.current.set(url, img);
      }
    }
  }, [squad, enemyId, frame.activeStep]);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver((entries) => {
      const cr = entries[0]?.contentRect;
      if (!cr) return;
      const w = Math.max(300, Math.round(cr.width));
      const h = w < 600 ? 248 : 254;
      setCanvasSize((prev) =>
        prev.w === w && prev.h === h ? prev : { w, h }
      );
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Main 2D Canvas Render Routine
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = Math.min(2.5, window.devicePixelRatio || 1);
    const w = canvasSize.w;
    const h = canvasSize.h;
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
    const groundY = Math.round(h * (isCompact ? 0.62 : 0.66));

    // Subtle industrial deck grid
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

    // Subtle dramatic tactical dim during Long-Press Ultimate Hold (`ult_hold`)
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

    const mainHomeX = centerX - (isCompact ? 72 : 96);
    const bossHomeX = centerX + (isCompact ? 68 : 88);
    const bossCenterY = groundY - 40;

    // 2. Tactical Field Formations Around Boss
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

    // 3. Target Boss Official Bust Sprite
    const bossKnockX =
      !reducedMotion && frame.hitPulse > 0.04
        ? frame.hitPulse * (frame.isHeavyImpactMoment ? 14 : 5)
        : 0;
    const bossBobY = reducedMotion ? 0 : Math.sin(frame.timeSec * 2.4) * 1.8;
    const bossX = bossHomeX + bossKnockX;
    const bossY = bossCenterY + bossBobY;
    const bossImg = imgCacheRef.current.get(resolveEnemyAvatar(enemyId));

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

    // 4. On-Field Squad Choreography + Live Personal Mechanism Auras (青霆剑, 低温灌注, 黄昏魔剑, 小嘀嗒)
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

    let activeCasterPos = { x: mainHomeX, y: groundY - 24 };

    offSlots.forEach(({ slot }, benchPos) => {
      const nm = slot.operatorName;
      const portraitImg = imgCacheRef.current.get(
        resolveOperatorPortraitUrl(nm)
      );
      const isDirectCaster =
        activeStep != null &&
        activeStep.kind !== "wait_sp" &&
        activeStep.operatorName === nm;
      const isAssist = followUpOp === nm;
      if (!isDirectCaster && !isAssist) return;

      const opMeta = COMBAT_CATALOG.operators[nm];
      const isMeleeTeammate =
        (opMeta?.weaponType ?? 1) !== 2 && (opMeta?.weaponType ?? 1) !== 6;
      const entryOriginX = mainHomeX - (isCompact ? 36 : 54);
      const entryOriginY = groundY - 30 - benchPos * 10;

      let drawX = entryOriginX;
      let drawY = entryOriginY;

      if (isDirectCaster) {
        if (activeBeat?.motion === "ult_hold") {
          drawX = mainHomeX + (isCompact ? 18 : 28);
          drawY = groundY - 26;
        } else {
          const dashIn = Math.sin(
            Math.min(1, frame.stepProgress * 1.15) * Math.PI
          );
          const targetX =
            activeStep.kind === "combo_skill" || isMeleeTeammate
              ? bossX - (isCompact ? 54 : 68)
              : mainHomeX + (isCompact ? 26 : 38);
          const targetY = groundY - 25;
          drawX =
            entryOriginX + (targetX - entryOriginX) * Math.min(1, dashIn * 1.5);
          drawY =
            entryOriginY + (targetY - entryOriginY) * Math.min(1, dashIn * 1.5);

          if (!reducedMotion && dashIn > 0.12) {
            drawCircularImage(
              ctx,
              portraitImg,
              drawX - 18,
              drawY,
              18,
              palette.mid,
              1,
              nm.slice(0, 1),
              0.28
            );
          }
        }
        activeCasterPos = { x: drawX, y: drawY };
      } else if (isAssist) {
        drawX = nm === "别礼" ? bossX - 48 : mainHomeX + 36;
        drawY = nm === "别礼" ? bossY - 26 : groundY - 42;
      }

      ctx.fillStyle = "rgba(0, 0, 0, 0.42)";
      ctx.beginPath();
      ctx.ellipse(drawX, groundY + 2, 18, 5, 0, 0, Math.PI * 2);
      ctx.fill();

      drawCircularImage(
        ctx,
        portraitImg,
        drawX,
        drawY,
        19,
        "#ffffff",
        2.2,
        nm.slice(0, 1),
        1
      );
    });

    if (mainSlot) {
      const mainName = mainSlot.operatorName;
      const mainImg = imgCacheRef.current.get(
        resolveOperatorPortraitUrl(mainName)
      );
      const mainIsCaster =
        activeStep != null && activeStep.operatorName === mainName;
      const mainWpn = COMBAT_CATALOG.operators[mainName]?.weaponType ?? 1;
      const isMeleeMain = mainWpn !== 2 && mainWpn !== 6;

      let mx = mainHomeX;
      let my = groundY - 24;
      let showAfterimages = false;

      if (mainIsCaster && activeBeat) {
        const engageX = isMeleeMain
          ? bossX - (isCompact ? 56 : 72)
          : mainHomeX + (isCompact ? 18 : 30);
        switch (activeBeat.motion) {
          case "light_slash": {
            const swing = Math.sin(beatP * Math.PI);
            mx =
              frame.stepProgress < 0.14
                ? mainHomeX +
                  (engageX - mainHomeX) * (frame.stepProgress / 0.14)
                : engageX + swing * (isMeleeMain ? 12 : -4);
            showAfterimages = isMeleeMain && frame.stepProgress < 0.22;
            break;
          }
          case "heavy_windup": {
            mx = engageX - 18 * beatP;
            my = groundY - 24 + 2 * beatP;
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
            my = groundY - 24 - Math.sin(beatP * Math.PI * 0.5) * 52;
            showAfterimages = true;
            break;
          }
          case "plunge_slam": {
            const drop = Math.min(1, beatP * 2.3);
            const apexX = bossX - 92;
            const landX = bossX - 58;
            mx = apexX + (landX - apexX) * drop;
            my = groundY - 76 + 54 * drop;
            showAfterimages = drop < 0.95;
            break;
          }
          case "ult_hold": {
            mx = mainHomeX + 10 * beatP;
            my = groundY - 24 - 4 * beatP;
            break;
          }
          case "skill_cast":
          case "qte_dash":
          case "ult_burst":
          case "micro_cancel": {
            const surge = Math.sin(Math.min(1, beatP * 1.15) * Math.PI);
            mx =
              mainHomeX +
              (isMeleeMain ? (bossX - 70 - mainHomeX) * surge : 22 * surge);
            showAfterimages = isMeleeMain && surge > 0.25;
            break;
          }
          case "footwork_wait": {
            if (!reducedMotion) {
              mx = mainHomeX + Math.sin(frame.timeSec * 3.1) * 14;
              my = groundY - 24 + Math.cos(frame.timeSec * 6.2) * 2.5;
            }
            break;
          }
        }
        activeCasterPos = { x: mx, y: my };
      } else if (!reducedMotion && activeStep?.kind === "wait_sp") {
        mx = mainHomeX + Math.sin(frame.timeSec * 3.1) * 14;
        my = groundY - 24 + Math.cos(frame.timeSec * 6.2) * 2.5;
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

      // Persistent On-Field Mechanism Visuals on Main Control:
      // 1) 庄方宜 青霆剑 Fan Hovering Behind Character
      const zhuangMech = frame.liveHud.mechanisms.find(
        (m) => m.operatorName === "庄方宜" && m.label === "青霆剑"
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

      // 2) 别礼 低温灌注 Orbiting Frost Blade Halo on Main Control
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

      // 3) 莱万汀 黄昏魔剑 Fiery Aura on Main Control
      if (frame.liveHud.activeUltDurations["莱万汀"]) {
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

      // 4) 伊冯 冷冻射手 Orbiting Cryo-Drone (`小嘀嗒`) on Main Control
      if (frame.liveHud.activeUltDurations["伊冯"]) {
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
        22,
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

    // 5. High-Impact Weapon, Battle Skill, Long-Press Ultimate & Jue P2 VFX
    if (activeStep && opGuide && activeBeat) {
      const wpn = opGuide.weaponType;
      const isRanged = wpn === 2 || wpn === 6;
      const hitCenterX = bossX - 8;
      const hitCenterY = bossY + 2;
      const casterName = activeStep.operatorName;

      if (activeBeat.motion === "ult_hold") {
        // LONG-PRESS ULTIMATE CHARGE FOCUS (`长按1..4 蓄力发动终结技`)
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

        // Rising golden energy rays around caster during long-press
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

        if (followUpOp === "汤汤") {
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
          followUpOp === "汤汤" ? ELEM_PALETTES.Cryst : palette,
          42
        );
      } else if (
        activeBeat.motion === "skill_cast" ||
        activeBeat.motion === "micro_cancel"
      ) {
        // SIGNATURE ENDFIELD BATTLE SKILL CHOREOGRAPHY (`战技`)
        const fade = Math.max(0, 1 - beatP * 0.72);
        const skUrl = resolveStepSkillIcon(
          casterName,
          activeStep.kind,
          activeStep.actionLabel
        );
        const skImg = imgCacheRef.current.get(skUrl);

        // 1) Crisp Elemental Skill Sigil Ring Flash Above Caster on Activation
        if (beatP < 0.58) {
          const sigAlpha = Math.max(0, 1 - beatP / 0.58);
          ctx.save();
          ctx.globalAlpha = sigAlpha * 0.92;
          ctx.strokeStyle = palette.mid;
          ctx.shadowColor = palette.glow;
          ctx.shadowBlur = 12;
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.arc(
            activeCasterPos.x,
            activeCasterPos.y - 36,
            13 + beatP * 8,
            0,
            Math.PI * 2
          );
          ctx.stroke();
          if (skImg && skImg.complete && skImg.naturalWidth > 0) {
            ctx.drawImage(
              skImg,
              activeCasterPos.x - 10,
              activeCasterPos.y - 46,
              20,
              20
            );
          }
          ctx.restore();
        }

        // 2) Operator- & Element-Specific Battle Skill Arena Effects
        if (casterName === "别礼" || casterName === "赛希") {
          // Weapon Infusion / Support Crystal Beam onto Main Control!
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
        } else if (casterName === "庄方宜" || casterName === "佩丽卡") {
          // Multi-Sword / Sky-Bolt Vertical Thunder Strikes onto Boss!
          const swordCnt =
            casterName === "庄方宜"
              ? Math.max(
                  3,
                  Math.min(
                    6,
                    frame.liveHud.mechanisms.find(
                      (m) => m.label === "青霆剑"
                    )?.stacks ?? 3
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
        } else if (casterName === "汤汤") {
          // Swirling Water Tornadoes + Point-Blank Shot!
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
        } else if (casterName === "祀" || casterName === "诀") {
          // Ink-Jade Immobilize Seal / Emerald Tactical Grid Matrix + Twin Waves!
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
          // High-Impact Elemental Cross-Cleave + Pillar Shockwave for All Other Battle Skills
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
        const fade = Math.max(0, 1 - beatP * 0.7);
        drawCrescentSlash(
          ctx,
          hitCenterX,
          hitCenterY,
          68,
          44,
          -0.38,
          -1.5,
          1.4,
          14,
          palette,
          fade
        );
        drawCrescentSlash(
          ctx,
          hitCenterX,
          hitCenterY,
          58,
          36,
          0.62,
          -1.3,
          1.2,
          10,
          palette,
          fade * 0.82
        );
        if (beatP >= 0.2) {
          drawImpactSparks(
            ctx,
            hitCenterX,
            hitCenterY,
            (beatP - 0.2) / 0.8,
            12,
            50,
            palette,
            activeStep.index
          );
        }
      } else if (activeBeat.motion === "ult_burst") {
        // COLOSSAL ULTIMATE RELEASE (`终结技` & `诀二段 破晦诀明`)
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
          // 诀 二段大招 破晦诀明: Sweeping Full-Arena Emerald Fan Laser Barrage!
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

      if (followUpOp === "别礼") {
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
      } else if (followUpOp === "诀") {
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
          rawInt >= 1_000_000 ? formatWan(rawInt) : String(rawInt);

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
  }, [
    canvasSize,
    squad,
    mainControlOp,
    enemyId,
    enemyName,
    frame,
    imgTick,
  ]);

  const activeStep = frame.activeStep;

  const statusTiles = useMemo(
    () => resolveEnemyOfficialStatusTiles(frame.liveEnemyBadges),
    [frame.liveEnemyBadges]
  );

  const effectiveMainControlOp = frame.liveMainControlOp || mainControlOp;

  // Separate primary gauges flanking the SP/HP bar (max 3 so layout stays compact and centered)
  const spFlankMechanisms = useMemo(() => {
    const list = [...frame.liveHud.mechanisms];
    list.sort(
      (a, b) =>
        Number(b.operatorName === effectiveMainControlOp) -
          Number(a.operatorName === effectiveMainControlOp) ||
        Number(Boolean(b.isPrimaryGauge)) - Number(Boolean(a.isPrimaryGauge))
    );
    return list.slice(0, 3);
  }, [frame.liveHud.mechanisms, effectiveMainControlOp]);

  const leftGauges = spFlankMechanisms.slice(0, 2);
  const rightGauges = spFlankMechanisms.slice(2, 3);

  const mechByOp = useMemo(() => {
    const map = new Map<string, OperatorMechanismBadge>();
    for (const m of frame.liveHud.mechanisms) {
      if (!map.has(m.operatorName)) map.set(m.operatorName, m);
    }
    return map;
  }, [frame.liveHud.mechanisms]);

  const showCutInBanner =
    activeStep != null &&
    (activeStep.kind === "combo_skill" ||
      activeStep.kind === "ultimate_skill" ||
      activeStep.kind === "ultimate_p2") &&
    frame.stepProgress <= 0.78;

  const cutInElem = activeStep
    ? (COMBAT_CATALOG.operators[activeStep.operatorName]?.element ?? "Physical")
    : "Physical";
  const cutInAccent = ELEM_PALETTES[cutInElem].mid;

  const ev = frame.enemyVisual;
  const activeInflictKind =
    ev.inflictElement &&
    ev.inflictElement !== "Physical" &&
    ev.inflictStacks > 0
      ? ev.inflictElement
      : null;

  const consumingInflictKind =
    !activeInflictKind &&
    frame.consumedStacksFlash &&
    frame.consumedStacksFlash.element !== "Break" &&
    frame.consumedStacksFlash.element !== "Physical"
      ? frame.consumedStacksFlash.element
      : null;

  const consumingBreak =
    ev.armorBreakStacks === 0 &&
    frame.consumedStacksFlash?.element === "Break";

  return (
    <div
      ref={wrapRef}
      data-testid="combat-action-stage"
      style={{ height: `${canvasSize.h}px` }}
      className="relative w-full overflow-hidden rounded border border-[var(--border-strong)] bg-[#16181e] select-none"
    >
      <canvas
        ref={canvasRef}
        style={{ width: "100%", height: `${canvasSize.h}px` }}
        className="block"
      />

      {/* CENTERED FOCAL HUD FRAME (max-w-[660px]) */}
      <div className="pointer-events-none absolute inset-y-0 left-1/2 z-10 flex w-full max-w-[660px] -translate-x-1/2 flex-col justify-between px-2.5 py-1.5">
        {/* TOP FOCAL CLUSTER: Dead-Center Official Boss HP/Stagger/4-Arc Infliction (Zero side flex competition!) */}
        <div className="relative flex w-full justify-center">
          {/* Official Endfield Boss HP Bar + 2-Half Stagger Bar + Right 4-Arc Infliction Ring */}
          <div
            data-testid="official-boss-hud"
            className="flex w-[240px] flex-col sm:w-[332px]"
          >
            <div className="flex items-center gap-1.5">
              <img
                src={resolveEnemyAvatar(enemyId)}
                alt=""
                className="h-5 w-5 shrink-0 rounded-xs border border-white/25 bg-black/55 object-contain"
                draggable={false}
              />
              <div className="min-w-0 flex-1">
                <div className="mb-0.5 flex items-center justify-between gap-1 text-[10.5px] leading-none">
                  <span className="truncate font-bold text-white drop-shadow-xs">
                    <span className="mr-1 font-display-num text-white/75">
                      Lv.{enemyLevel}
                    </span>
                    {enemyName}
                  </span>
                  <span className="shrink-0 font-display-num text-[10px] font-bold tabular-nums text-white/85">
                    {frame.liveHpCutPct >= 100
                      ? `击破 ${frame.liveHpCutPct.toFixed(0)}%`
                      : `${frame.liveHpRemainingPct.toFixed(1)}%`}
                  </span>
                </div>

                <div className="h-[6.5px] w-full overflow-hidden border border-white/25 bg-[#12151b]/88">
                  <div
                    style={{ width: `${frame.liveHpRemainingPct}%` }}
                    className={`h-full transition-[width] duration-75 ${
                      frame.liveHpCutPct >= 100
                        ? "bg-[#38d9a9]"
                        : "bg-[#e84a62]"
                    }`}
                  />
                </div>

                <div className="relative mt-[2px] grid h-[3px] w-full grid-cols-2 gap-[3px]">
                  {[0, 1].map((half) => {
                    const halfFill = Math.max(
                      0,
                      Math.min(100, (frame.livePoisePct - half * 50) * 2)
                    );
                    return (
                      <div
                        key={`poise-half-${half}`}
                        className="h-full overflow-hidden bg-white/22"
                      >
                        <div
                          style={{ width: `${halfFill}%` }}
                          className={`h-full ${
                            ev.isStaggered ? "bg-[#facc15]" : "bg-[#f08c7d]"
                          }`}
                        />
                      </div>
                    );
                  })}
                  <span
                    aria-hidden="true"
                    className="absolute top-1/2 left-1/2 h-[4.5px] w-[3.5px] -translate-x-1/2 -translate-y-1/2 border-x border-white/75"
                  />
                </div>
              </div>

              <div
                data-testid="official-infliction-ring"
                className="flex min-w-[30px] shrink-0 items-center gap-0.5"
              >
                {activeInflictKind && (
                  <OfficialStackArcBadge
                    kind={activeInflictKind}
                    stacks={ev.inflictStacks}
                  />
                )}
                {consumingInflictKind && frame.consumedStacksFlash && (
                  <OfficialStackArcBadge
                    kind={consumingInflictKind}
                    stacks={frame.consumedStacksFlash.count}
                    isConsuming
                  />
                )}
                {ev.armorBreakStacks > 0 && (
                  <OfficialStackArcBadge
                    kind="Break"
                    stacks={ev.armorBreakStacks}
                  />
                )}
                {consumingBreak && frame.consumedStacksFlash && (
                  <OfficialStackArcBadge
                    kind="Break"
                    stacks={frame.consumedStacksFlash.count}
                    isConsuming
                  />
                )}
              </div>
            </div>

            {statusTiles.length > 0 && (
              <div
                data-testid="official-debuff-tiles"
                className="pointer-events-auto mt-1 flex flex-wrap items-center gap-1 pl-6"
              >
                {statusTiles.map((tile) => (
                  <span
                    key={tile.id}
                    title={tile.label}
                    className="relative inline-flex h-[18px] w-[18px] items-center justify-center rounded-[3px] border border-white/35 bg-[#171b22]/90 shadow-2xs"
                  >
                    <img
                      src={tile.icon}
                      alt={tile.label}
                      className="h-3.5 w-3.5 object-contain"
                      draggable={false}
                    />
                    {tile.stackText && (
                      <span className="absolute -right-0.5 -bottom-0.5 inline-flex h-2.5 min-w-2.5 items-center justify-center rounded-[2px] bg-[#0e1015] px-0.5 font-display-num text-[8px] leading-none font-extrabold text-white ring-1 ring-white/30">
                        {tile.stackText}
                      </span>
                    )}
                  </span>
                ))}
              </div>
            )}
          </div>

          <div className="absolute top-0 right-0 hidden items-center gap-1 rounded-xs bg-black/55 px-1.5 py-0.5 text-[10.5px] tabular-nums text-white/80 backdrop-blur-xs sm:inline-flex">
            <strong className="font-display-num text-xs font-bold text-white">
              {formatWan(frame.liveCumulativeDamage)}
            </strong>
            <SlashDivider />
            <span className="font-display-num text-[11px] font-semibold text-[#ebe028]">
              {formatWan(frame.liveDps)}/s
            </span>
          </div>
        </div>

        {/* MIDDLE FOCAL BAND: Operator Cut-In + Unified Combo QTE Ring */}
        <div className="relative flex-1">
          {showCutInBanner && activeStep && (
            <div
              aria-hidden="true"
              className="absolute top-1.5 left-1 hidden sm:block"
            >
              <div
                style={{ borderColor: cutInAccent }}
                className="relative flex h-11 w-28 -skew-x-12 items-center overflow-hidden border-l-4 bg-gradient-to-r from-[#11151c]/96 via-[#1b222d]/85 to-transparent pl-1 shadow-md"
              >
                <img
                  src={resolveOperatorPortraitUrl(activeStep.operatorName)}
                  alt=""
                  className="h-14 w-24 shrink-0 skew-x-12 object-cover object-[50%_22%]"
                  draggable={false}
                />
              </div>
            </div>
          )}

          {frame.litComboPrompts.length > 0 && (
            <div
              data-testid="lit-combo-qte-overlay"
              className="pointer-events-auto absolute top-1/2 right-1 flex -translate-y-1/2 items-center gap-2.5 sm:right-3"
            >
              {frame.litComboPrompts.map((prompt) => {
                const isFiring = prompt.state === "firing";
                const elemAccent = ELEM_PALETTES[prompt.element].mid;
                const ringR = 27;
                const ringCirc = 2 * Math.PI * ringR;
                const arcOffset = isFiring
                  ? ringCirc * prompt.progress * 0.65
                  : ringCirc * (1 - Math.max(0.18, prompt.progress));

                return (
                  <button
                    key={`qte-${prompt.stepIndex}-${prompt.operatorName}`}
                    type="button"
                    onClick={() => onClickComboPrompt(prompt)}
                    aria-label={`${prompt.operatorName} 连携技 ${prompt.skillName}`}
                    title={`${prompt.operatorName}：${prompt.skillName}（${prompt.triggerSource}）`}
                    style={
                      isFiring
                        ? {
                            opacity: Math.max(0.15, 1 - prompt.progress * 0.85),
                            transform: `scale(${(1 + prompt.progress * 0.16).toFixed(3)})`,
                          }
                        : undefined
                    }
                    className="group relative inline-flex h-14 w-14 cursor-pointer items-center justify-center rounded-full focus:outline-none"
                  >
                    {isFiring && (
                      <span
                        aria-hidden="true"
                        style={{
                          borderColor: elemAccent,
                          transform: `scale(${(1 + prompt.progress * 0.45).toFixed(3)})`,
                          opacity: Math.max(0, 0.9 - prompt.progress),
                        }}
                        className="pointer-events-none absolute inset-0 rounded-full border-2"
                      />
                    )}

                    <svg
                      viewBox="0 0 60 60"
                      className="pointer-events-none absolute -inset-0.5 h-[60px] w-[60px] -rotate-90 overflow-visible"
                      aria-hidden="true"
                    >
                      <circle
                        cx="30"
                        cy="30"
                        r={ringR}
                        fill="rgba(18, 22, 28, 0.75)"
                        stroke="rgba(255, 255, 255, 0.25)"
                        strokeWidth="2.4"
                      />
                      <circle
                        cx="30"
                        cy="30"
                        r={ringR}
                        fill="none"
                        stroke={isFiring ? "#ffffff" : elemAccent}
                        strokeWidth={isFiring ? "3.2" : "2.6"}
                        strokeLinecap="round"
                        strokeDasharray={ringCirc}
                        strokeDashoffset={arcOffset}
                        style={{
                          filter: `drop-shadow(0 0 5px ${elemAccent})`,
                        }}
                      />
                    </svg>

                    <span className="relative inline-flex h-[48px] w-[48px] items-center justify-center overflow-hidden rounded-full border border-white/45 bg-[#1b2028]/90 shadow-md transition-transform group-hover:scale-104">
                      <img
                        src={resolveOperatorPortraitUrl(prompt.operatorName)}
                        alt={prompt.operatorName}
                        className="h-full w-full object-cover opacity-92"
                        draggable={false}
                      />
                      <span
                        aria-hidden="true"
                        style={{
                          background: `linear-gradient(180deg, transparent 52%, ${elemAccent}55 100%)`,
                        }}
                        className="pointer-events-none absolute inset-0"
                      />
                    </span>

                    <span className="pointer-events-none absolute -right-1 -bottom-1 inline-flex h-6 w-6 items-center justify-center rounded-full border border-white/65 bg-[#171b22]/95 shadow-md">
                      <img
                        src={prompt.skillIcon}
                        alt=""
                        className="h-4 w-4 object-contain"
                        draggable={false}
                      />
                    </span>

                    <span
                      className={`pointer-events-none absolute top-1/2 -left-2 inline-flex h-4.5 min-w-4.5 -translate-y-1/2 items-center justify-center rounded-[3px] border px-1 font-display-num text-[10px] font-extrabold shadow-sm ${
                        isFiring || prompt.isPrimaryNextE
                          ? "border-white bg-[#ebe028] text-[#141413]"
                          : "border-white/55 bg-[#14171d]/95 text-white"
                      }`}
                    >
                      E
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* BOTTOM TACTICAL CONSOLE: Squad Portraits + [Flanking Personal Gauges + Pixel-Aligned SP & HP Bar + Buff Chips] + [4 Battle Skill & Ult Rings] */}
        <div className="flex flex-col items-center gap-1.5 sm:flex-row sm:items-end sm:justify-between sm:gap-3">
          {/* Mobile-only compact SP + HP + Mechanism row above portraits/skills so narrow phones never clip */}
          <div className="flex items-center gap-2 sm:hidden">
            {leftGauges.slice(0, 1).map((g) => (
              <OperatorMechanismMedallion
                key={`m-g-${g.operatorName}-${g.label}`}
                badge={g}
              />
            ))}
            <div className="flex w-[124px] flex-col">
              <div className="grid w-full grid-cols-3 gap-[3px]">
                {[0, 1, 2].map((barIdx) => {
                  const barFill = Math.max(
                    0,
                    Math.min(100, frame.liveSp - barIdx * 100)
                  );
                  return (
                    <div
                      key={`m-sp-${barIdx}`}
                      className="h-[6px] overflow-hidden rounded-[1.5px] border border-white/25 bg-[#14171d]/88"
                    >
                      <div
                        style={{ width: `${barFill}%` }}
                        className={`h-full ${
                          barFill >= 99.5 ? "bg-[#ebe028]" : "bg-[#ebe028]/72"
                        }`}
                      />
                    </div>
                  );
                })}
              </div>
              <div className="mt-[2.5px] h-[4px] w-full overflow-hidden rounded-[1px] bg-[#36d8ea]" />
            </div>
            <span className="font-display-num text-[10px] font-extrabold tabular-nums text-[#ebe028]">
              {formatSpBars(frame.liveSp)}
            </span>
          </div>

          <div className="flex w-full items-end justify-between gap-2 sm:contents">
            {/* LEFT: 4 Squad Portraits with Per-Operator Personal Stack Mini-Badge */}
            <div
              data-testid="official-squad-hud"
              className="flex shrink-0 items-end gap-1.5"
            >
              {squad.map((slot, idx) => {
                const nm = slot.operatorName;
                const opMeta = COMBAT_CATALOG.operators[nm];
                const elemCol =
                  ELEM_PALETTES[opMeta?.element ?? "Physical"].mid;
                const isMain = nm === effectiveMainControlOp;
                const isActing =
                  activeStep != null &&
                  activeStep.kind !== "wait_sp" &&
                  activeStep.operatorName === nm;
                const personalMech = mechByOp.get(nm);

                return (
                  <div
                    key={`sq-hud-${nm}-${idx}`}
                    className="flex flex-col items-center gap-0.5"
                  >
                    <div
                      className={`relative inline-flex h-7.5 w-7.5 items-center justify-center rounded-full border transition-transform sm:h-8.5 sm:w-8.5 ${
                        isActing
                          ? "-translate-y-0.5 border-white bg-[#232832] ring-2 ring-white/80"
                          : isMain
                            ? "border-[#ebe028] bg-[#20242d] ring-1 ring-[#ebe028]/70"
                            : "border-white/35 bg-[#1a1e25]/88 opacity-90"
                      }`}
                    >
                      <OperatorAvatar
                        name={nm}
                        size="sm"
                        className="!h-full !w-full !rounded-full"
                      />
                      <span
                        style={{ backgroundColor: elemCol }}
                        className="absolute right-0 bottom-0 h-2 w-2 rounded-full ring-1 ring-[#111318]"
                      />
                      {personalMech && (
                        <span
                          style={{ borderColor: elemCol }}
                          className="absolute -bottom-0.5 -left-1 whitespace-nowrap rounded-[3px] border bg-[#11141b]/95 px-0.5 font-display-num text-[8px] leading-tight font-extrabold text-white shadow-2xs"
                        >
                          {personalMech.valueText}
                        </span>
                      )}
                    </div>
                    <span className="h-[2.5px] w-7 rounded-full bg-[#36d8ea] sm:w-8" />
                  </div>
                );
              })}
            </div>

            {/* CENTER: Personal Mechanism Gauges + Strictly Pixel-Aligned 3-Segment SP Bar & Cyan HP Bar + Active Buff Chips Underneath */}
            <div
              data-testid="official-sp-hud"
              className="hidden items-end gap-2 sm:flex"
            >
              {/* Left Flanking Mechanism Medallions (笔意真伤, 熔火, 青霆剑, 启示/猎矢, 涡流, 铁誓, etc.) */}
              {leftGauges.length > 0 && (
                <div
                  data-testid="official-mechanism-gauges"
                  className="flex items-end gap-1.5 pb-0.5"
                >
                  {leftGauges.map((g) => (
                    <OperatorMechanismMedallion
                      key={`g-l-${g.operatorName}-${g.label}`}
                      badge={g}
                    />
                  ))}
                </div>
              )}

              {/* STRICTLY PIXEL-ALIGNED SP + HP + BUFF CHIPS COLUMN (`w-[156px]`, left & right edges 100% identical!) */}
              <div className="flex w-[156px] flex-col">
                <div className="mb-0.5 flex w-full items-center justify-between text-[9px] leading-none">
                  <span className="font-bold text-white/60">技力 / 生命</span>
                  <span className="font-display-num font-extrabold tabular-nums text-[#ebe028]">
                    {formatSpBars(frame.liveSp)} / 3格
                  </span>
                </div>

                {/* 3-Segment Horizontal Yellow SP Bar (`w-full = 156px`) */}
                <div
                  data-testid="aligned-sp-track"
                  className="grid w-full grid-cols-3 gap-[3px]"
                  aria-label="实战三格技力槽"
                >
                  {[0, 1, 2].map((barIdx) => {
                    const barFill = Math.max(
                      0,
                      Math.min(100, frame.liveSp - barIdx * 100)
                    );
                    const isFullBar = barFill >= 99.5;
                    return (
                      <div
                        key={`hud-sp-${barIdx}`}
                        className="h-[6.5px] overflow-hidden rounded-[1.5px] border border-white/25 bg-[#14171d]/90"
                      >
                        <div
                          style={{ width: `${barFill}%` }}
                          className={`h-full ${
                            isFullBar ? "bg-[#ebe028]" : "bg-[#ebe028]/72"
                          }`}
                        />
                      </div>
                    );
                  })}
                </div>

                {/* Cyan-Blue Main Control HP Bar (`w-full = 156px` — exact same left & right edge as SP bar!) */}
                <div
                  data-testid="aligned-hp-track"
                  className="relative mt-[3px] h-[5px] w-full"
                >
                  <span
                    aria-hidden="true"
                    className="absolute top-1/2 -left-1.5 h-[2px] w-[2px] -translate-y-1/2 bg-white/85"
                  />
                  <div className="h-full w-full overflow-hidden rounded-[1px] border border-white/20 bg-[#13222b]/90">
                    <div className="h-full w-full bg-[#36d8ea]" />
                  </div>
                  <span
                    aria-hidden="true"
                    className="absolute top-1/2 -right-1.5 h-[2px] w-[2px] -translate-y-1/2 bg-white/85"
                  />
                </div>

                {/* Active Buff / Combo-Enhance / Amp / Suit Stack Chips Right Underneath Cyan HP Bar */}
                <div
                  data-testid="official-hud-buff-chips"
                  className="pointer-events-auto mt-1 flex min-h-[16px] w-full items-center gap-1 overflow-hidden"
                >
                  {frame.liveHud.hudBuffChips.slice(0, 7).map((chip) => {
                    const durPct = Math.max(
                      0,
                      Math.min(
                        100,
                        (chip.remainSec / Math.max(0.5, chip.totalSec)) * 100
                      )
                    );
                    return (
                      <span
                        key={chip.id}
                        title={`${chip.label} (${chip.remainSec.toFixed(1)}s)`}
                        className="relative inline-flex h-4 w-4 shrink-0 items-center justify-center overflow-hidden rounded-[2px] border border-white/30 bg-[#151920]/92"
                      >
                        <img
                          src={chip.icon}
                          alt={chip.label}
                          className="h-3 w-3 object-contain"
                          draggable={false}
                        />
                        <span
                          aria-hidden="true"
                          style={{
                            width: `${durPct}%`,
                            backgroundColor: chip.accent,
                          }}
                          className="absolute bottom-0 left-0 h-[1.5px]"
                        />
                        {chip.stackText && (
                          <span className="absolute -right-0.5 -bottom-0.5 rounded-[1.5px] bg-[#0c0e12] px-0.5 font-display-num text-[7.5px] leading-none font-extrabold text-white">
                            {chip.stackText}
                          </span>
                        )}
                      </span>
                    );
                  })}
                </div>
              </div>

              {/* Optional 3rd Overflow Mechanism Gauge on Right of SP/HP Stack */}
              {rightGauges.length > 0 && (
                <div className="flex items-end gap-1 pb-0.5">
                  {rightGauges.map((g) => (
                    <OperatorMechanismMedallion
                      key={`g-r-${g.operatorName}-${g.label}`}
                      badge={g}
                    />
                  ))}
                </div>
              )}
            </div>

            {/* RIGHT: 4 Circular Battle Skill Buttons (1..4) + 4 Ultimate Rings Above Them (Long-Press Hold, Active Duration, & Jue P2 50%->100% + Rotating White Ring!) */}
            <div
              data-testid="official-skill-rings-hud"
              className="flex shrink-0 items-end gap-1.5 sm:gap-2"
            >
              {squad.map((slot, sIdx) => {
                const nm = slot.operatorName;
                const slotNum = sIdx + 1;
                const opMeta = COMBAT_CATALOG.operators[nm];
                const elemCol =
                  ELEM_PALETTES[opMeta?.element ?? "Physical"].mid;
                const ultPct = Math.max(
                  0,
                  Math.min(100, frame.liveUltPctByOp[nm] ?? 0)
                );
                const isActing =
                  activeStep != null &&
                  activeStep.kind !== "wait_sp" &&
                  activeStep.operatorName === nm;
                const isCastingUlt =
                  isActing &&
                  (activeStep?.kind === "ultimate_skill" ||
                    activeStep?.kind === "ultimate_p2");
                const isHoldingUltKey =
                  isCastingUlt &&
                  activeStep?.kind === "ultimate_skill" &&
                  frame.ultHoldProgress > 0;
                const isReleasingUlt =
                  isCastingUlt && !isHoldingUltKey;
                const isCastingBattle =
                  isActing &&
                  (activeStep?.kind === "battle_skill" ||
                    activeStep?.kind === "stance_cancel" ||
                    activeStep?.kind === "liino_toggle");

                const jueP2State =
                  nm === "诀" && frame.liveHud.jueP2?.active && !isCastingUlt
                    ? frame.liveHud.jueP2
                    : undefined;
                const activeUltDur = !isCastingUlt
                  ? frame.liveHud.activeUltDurations[nm]
                  : undefined;
                const battleOverride = frame.liveHud.battleSkillOverride[nm];

                const isUltReady = ultPct >= 99.9 || isCastingUlt;
                const minSpRequired =
                  battleOverride?.label === "姿态中止" ||
                  battleOverride?.label === "头槌反击"
                    ? 0
                    : battleOverride?.label === "追形" ||
                        battleOverride?.label === "开天" ||
                        battleOverride?.label === "区域肃清"
                      ? 49.5
                      : nm === "梨诺" && !battleOverride
                        ? 24.5
                        : 99.5;
                const canCastBattle = frame.liveSp >= minSpRequired;

                const battleIcon =
                  battleOverride?.icon ??
                  resolveStepSkillIcon(
                    nm,
                    isCastingBattle && activeStep
                      ? activeStep.kind
                      : "battle_skill",
                    isCastingBattle ? activeStep?.actionLabel : undefined
                  );
                const ultIcon = resolveStepSkillIcon(
                  nm,
                  (activeStep?.kind === "ultimate_p2" && isActing) ||
                    jueP2State
                    ? "ultimate_p2"
                    : "ultimate_skill"
                );

                const miniR = 8;
                const miniCirc = 2 * Math.PI * miniR;

                return (
                  <div
                    key={`hud-btn-col-${nm}-${sIdx}`}
                    className="flex flex-col items-center"
                  >
                    {/* TOP: Ultimate Ring (Jue P2 50%->100%+Rotating White Circle | Long-Press Hold | Active Ult Duration | 100% Ready | 0..99% Charge) */}
                    <div className="mb-0.5 flex h-9 items-end justify-center">
                      {jueP2State ? (
                        jueP2State.p2Ready ? (
                          /* 诀 二段大招 100% 绿色满能 + 外层白色圈转动提示窗口期! */
                          <div
                            data-testid="jue-p2-ready-ring"
                            title={`诀 破晦诀明已解锁 (${jueP2State.windowRemainSec.toFixed(1)}s 窗口)`}
                            className="relative inline-flex h-8.5 w-8.5 items-center justify-center"
                          >
                            {/* Outer White Window Circle + Rotating White Orbital Arc */}
                            <svg
                              viewBox="0 0 38 38"
                              className="pointer-events-none absolute -inset-0.5 h-[38px] w-[38px] overflow-visible"
                              aria-hidden="true"
                            >
                              {/* 100% Solid Green Inner Charge Ring */}
                              <circle
                                cx="19"
                                cy="19"
                                r="13.5"
                                fill="rgba(26, 48, 16, 0.94)"
                                stroke="#8ce029"
                                strokeWidth="2.6"
                                style={{
                                  filter: "drop-shadow(0 0 6px #8ce029)",
                                }}
                              />
                              {/* Shrinking White Window Track */}
                              <circle
                                cx="19"
                                cy="19"
                                r="17"
                                fill="none"
                                stroke="rgba(255, 255, 255, 0.28)"
                                strokeWidth="1.6"
                              />
                              <circle
                                cx="19"
                                cy="19"
                                r="17"
                                fill="none"
                                stroke="#ffffff"
                                strokeWidth="2.2"
                                strokeLinecap="round"
                                strokeDasharray={2 * Math.PI * 17}
                                strokeDashoffset={
                                  2 *
                                  Math.PI *
                                  17 *
                                  (1 -
                                    Math.max(
                                      0.08,
                                      jueP2State.windowRemainSec /
                                        jueP2State.windowTotalSec
                                    ))
                                }
                                transform="rotate(-90 19 19)"
                              />
                            </svg>
                            {/* Continuously Rotating Bright White Highlight Ring Around the Green Bar */}
                            <svg
                              viewBox="0 0 38 38"
                              className="pointer-events-none absolute -inset-0.5 h-[38px] w-[38px] animate-spin overflow-visible [animation-duration:2.1s] motion-reduce:animate-none"
                              aria-hidden="true"
                            >
                              <path
                                d={describeArcPath(19, 19, 17, 0, 96)}
                                fill="none"
                                stroke="#ffffff"
                                strokeWidth="2.8"
                                strokeLinecap="round"
                                style={{
                                  filter: "drop-shadow(0 0 4px #ffffff)",
                                }}
                              />
                            </svg>

                            <img
                              src={ultIcon}
                              alt="破晦诀明"
                              className="relative z-[1] h-5 w-5 object-contain"
                              draggable={false}
                            />
                            <span className="absolute -top-2 z-[2] inline-flex h-3 min-w-3 items-center justify-center rounded-[2px] border border-white/60 bg-[#14171d]/95 px-0.5 font-display-num text-[8px] leading-none font-extrabold text-white">
                              {slotNum}
                            </span>
                          </div>
                        ) : (
                          /* 诀 一段破晦阵期间：0/2 (0%) -> 第1套重击命中直接跳 50% 半圈鲜绿充能! */
                          <div
                            data-testid="jue-p2-half-ring"
                            title={`诀 破晦阵集束打击 ${jueP2State.clusterHits}/2 (${jueP2State.clusterHits * 50}%)`}
                            className="relative inline-flex h-7 w-7 items-center justify-center"
                          >
                            <svg
                              viewBox="0 0 30 30"
                              className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
                              aria-hidden="true"
                            >
                              <circle
                                cx="15"
                                cy="15"
                                r="11"
                                fill="rgba(18, 24, 19, 0.9)"
                                stroke="rgba(140, 224, 41, 0.25)"
                                strokeWidth="2.4"
                              />
                              {jueP2State.clusterHits >= 1 && (
                                <path
                                  d={describeArcPath(15, 15, 11, 0, 180)}
                                  fill="none"
                                  stroke="#8ce029"
                                  strokeWidth="2.8"
                                  strokeLinecap="round"
                                  style={{
                                    filter: "drop-shadow(0 0 4px #8ce029)",
                                  }}
                                />
                              )}
                              {/* Outer subtle white 20s array duration ring */}
                              <circle
                                cx="15"
                                cy="15"
                                r="13.8"
                                fill="none"
                                stroke="rgba(255, 255, 255, 0.5)"
                                strokeWidth="1.3"
                                strokeDasharray={2 * Math.PI * 13.8}
                                strokeDashoffset={
                                  2 *
                                  Math.PI *
                                  13.8 *
                                  (1 -
                                    jueP2State.windowRemainSec /
                                      jueP2State.windowTotalSec)
                                }
                                transform="rotate(-90 15 15)"
                              />
                            </svg>
                            <img
                              src={ultIcon}
                              alt=""
                              className="h-4 w-4 object-contain opacity-45"
                              draggable={false}
                            />
                            {jueP2State.clusterHits === 1 && (
                              <span className="relative z-[1] font-display-num text-[8px] font-extrabold text-[#a3e635] drop-shadow-[0_1px_1px_rgba(0,0,0,0.95)]">
                                50%
                              </span>
                            )}
                          </div>
                        )
                      ) : isUltReady ? (
                        /* Normal 100% Ready OR Long-Press Holding / Unleashing Ultimate! */
                        <div
                          title={`${nm} 终结技 (长按${slotNum})`}
                          style={{
                            borderColor: isHoldingUltKey ? "#ebe028" : elemCol,
                            boxShadow: isCastingUlt
                              ? `0 0 12px ${isHoldingUltKey ? "#ebe028" : elemCol}`
                              : `0 0 8px ${elemCol}88`,
                            background: `radial-gradient(circle at 50% 65%, ${elemCol}b5 0%, rgba(22,26,33,0.95) 78%)`,
                          }}
                          className={`relative inline-flex h-7.5 w-7.5 items-center justify-center rounded-full border-2 transition-transform ${
                            isHoldingUltKey
                              ? "scale-112"
                              : isReleasingUlt
                                ? "scale-115 ring-2 ring-white"
                                : ""
                          }`}
                        >
                          {/* Long-Press Golden-White Hold-Progress Ring (`长按1..4`) */}
                          {isHoldingUltKey && (
                            <svg
                              viewBox="0 0 36 36"
                              className="pointer-events-none absolute -inset-1 h-[36px] w-[36px] -rotate-90 overflow-visible"
                              aria-hidden="true"
                            >
                              <circle
                                cx="18"
                                cy="18"
                                r="16.2"
                                fill="none"
                                stroke="#ffffff"
                                strokeWidth="2.8"
                                strokeLinecap="round"
                                strokeDasharray={2 * Math.PI * 16.2}
                                strokeDashoffset={
                                  2 *
                                  Math.PI *
                                  16.2 *
                                  (1 - frame.ultHoldProgress)
                                }
                              />
                            </svg>
                          )}

                          {/* Release Burst Shockwave Halo */}
                          {isReleasingUlt && frame.stepProgress < 0.65 && (
                            <span
                              aria-hidden="true"
                              style={{ borderColor: elemCol }}
                              className="pointer-events-none absolute -inset-1 animate-ping rounded-full border-2 opacity-80"
                            />
                          )}

                          <img
                            src={ultIcon}
                            alt=""
                            className="h-4.5 w-4.5 object-contain"
                            draggable={false}
                          />

                          <span
                            className={`absolute -top-2.5 inline-flex h-3.5 min-w-3.5 items-center justify-center rounded-[2px] border px-0.5 font-display-num text-[8px] leading-none font-extrabold whitespace-nowrap ${
                              isHoldingUltKey
                                ? "border-white bg-[#ebe028] text-[#141413]"
                                : "border-white/45 bg-[#14171d]/95 text-white"
                            }`}
                          >
                            {isHoldingUltKey ? `长按${slotNum}` : slotNum}
                          </span>
                        </div>
                      ) : activeUltDur ? (
                        /* Active Ultimate Duration Countdown Ring (`黄昏`, `天理合真`, `高歌`, `古老图形`, `墨龙增幅`, `栈溢出`, etc.) */
                        <div
                          title={`${nm} ${activeUltDur.label} 持续剩余 ${activeUltDur.remainSec.toFixed(1)}s`}
                          className="relative inline-flex h-7 w-7 items-center justify-center"
                        >
                          <svg
                            viewBox="0 0 28 28"
                            className="pointer-events-none absolute inset-0 h-full w-full -rotate-90 overflow-visible"
                            aria-hidden="true"
                          >
                            <circle
                              cx="14"
                              cy="14"
                              r="11.5"
                              fill="rgba(20, 24, 31, 0.9)"
                              stroke="rgba(255, 255, 255, 0.2)"
                              strokeWidth="2"
                            />
                            <circle
                              cx="14"
                              cy="14"
                              r="11.5"
                              fill="none"
                              stroke={elemCol}
                              strokeWidth="2.5"
                              strokeLinecap="round"
                              strokeDasharray={2 * Math.PI * 11.5}
                              strokeDashoffset={
                                2 *
                                Math.PI *
                                11.5 *
                                (1 -
                                  Math.max(
                                    0,
                                    Math.min(
                                      1,
                                      activeUltDur.remainSec /
                                        activeUltDur.totalSec
                                    )
                                  ))
                              }
                              style={{
                                filter: `drop-shadow(0 0 4px ${elemCol})`,
                              }}
                            />
                          </svg>
                          <img
                            src={ultIcon}
                            alt=""
                            className="h-4 w-4 object-contain opacity-80"
                            draggable={false}
                          />
                          <span className="absolute -bottom-1 rounded-[2px] bg-[#0e1015]/95 px-0.5 font-display-num text-[7.5px] leading-none font-extrabold tabular-nums text-white ring-1 ring-white/25">
                            {Math.ceil(activeUltDur.remainSec)}s
                          </span>
                        </div>
                      ) : (
                        /* Standard <100% Ultimate Charge Arc */
                        <div
                          title={`${nm} 终结技能量 ${Math.round(ultPct)}%`}
                          className="relative inline-flex h-5 w-5 items-center justify-center"
                        >
                          <svg
                            viewBox="0 0 20 20"
                            className="h-full w-full -rotate-90"
                            aria-hidden="true"
                          >
                            <circle
                              cx="10"
                              cy="10"
                              r={miniR}
                              fill="rgba(18, 21, 27, 0.85)"
                              stroke="rgba(255, 255, 255, 0.2)"
                              strokeWidth="2.1"
                            />
                            {ultPct > 0.5 && (
                              <circle
                                cx="10"
                                cy="10"
                                r={miniR}
                                fill="none"
                                stroke={elemCol}
                                strokeWidth="2.3"
                                strokeLinecap="round"
                                strokeDasharray={miniCirc}
                                strokeDashoffset={
                                  miniCirc * (1 - ultPct / 100)
                                }
                              />
                            )}
                          </svg>
                        </div>
                      )}
                    </div>

                    {/* MIDDLE: Official Circular Battle Skill Button (with Dynamic Transformed Icon, Radial Cast Sweep & Press Shockwave!) */}
                    <div
                      title={
                        battleOverride
                          ? `${nm} ${battleOverride.label}`
                          : `${nm} 战技`
                      }
                      style={
                        canCastBattle || isCastingBattle
                          ? {
                              background: `linear-gradient(180deg, rgba(31,36,45,0.92) 45%, ${elemCol}8a 100%)`,
                              borderColor: battleOverride?.highlight
                                ? elemCol
                                : undefined,
                            }
                          : undefined
                      }
                      className={`relative inline-flex h-8 w-8 items-center justify-center rounded-full border transition-transform sm:h-9 sm:w-9 ${
                        isCastingBattle
                          ? "scale-110 border-white shadow-[0_0_10px_rgba(235,224,40,0.65)]"
                          : battleOverride?.highlight
                            ? "border-2 shadow-[0_0_8px_rgba(255,255,255,0.22)]"
                            : canCastBattle
                              ? "border-white/55"
                              : "border-white/25 bg-[#1b1f27]/85 opacity-70"
                      }`}
                    >
                      {/* Radial Cast-Sweep Ring & Ripple when Pressing Battle Skill */}
                      {isCastingBattle && (
                        <>
                          {frame.stepProgress < 0.5 && (
                            <span
                              aria-hidden="true"
                              style={{ borderColor: elemCol }}
                              className="pointer-events-none absolute -inset-1 animate-ping rounded-full border opacity-75"
                            />
                          )}
                          <svg
                            viewBox="0 0 38 38"
                            className="pointer-events-none absolute -inset-0.5 h-[38px] w-[38px] -rotate-90 overflow-visible"
                            aria-hidden="true"
                          >
                            <circle
                              cx="19"
                              cy="19"
                              r="17.5"
                              fill="none"
                              stroke="#ebe028"
                              strokeWidth="2.4"
                              strokeLinecap="round"
                              strokeDasharray={2 * Math.PI * 17.5}
                              strokeDashoffset={
                                2 *
                                Math.PI *
                                17.5 *
                                (1 - frame.stepProgress)
                              }
                            />
                          </svg>
                        </>
                      )}

                      <img
                        src={battleIcon}
                        alt=""
                        className="h-5 w-5 object-contain"
                        draggable={false}
                      />
                    </div>

                    {/* BOTTOM: Square Keycap [1]..[4] with Live Hold-Fill / Press Highlight */}
                    <span
                      className={`relative mt-0.5 inline-flex h-3.5 min-w-3.5 items-center justify-center overflow-hidden rounded-[2px] border px-1 font-display-num text-[8.5px] leading-none font-extrabold ${
                        isCastingBattle || isReleasingUlt
                          ? "border-white bg-[#ebe028] text-[#141413]"
                          : isHoldingUltKey
                            ? "border-[#ebe028] bg-[#1a1d24] text-white"
                            : "border-white/25 bg-[#12151b]/90 text-white/85"
                      }`}
                    >
                      {isHoldingUltKey && (
                        <span
                          aria-hidden="true"
                          style={{
                            height: `${Math.round(frame.ultHoldProgress * 100)}%`,
                          }}
                          className="pointer-events-none absolute inset-x-0 bottom-0 bg-[#ebe028]"
                        />
                      )}
                      <span
                        className={`relative z-[1] ${
                          isHoldingUltKey && frame.ultHoldProgress > 0.55
                            ? "text-[#141413]"
                            : ""
                        }`}
                      >
                        {slotNum}
                      </span>
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
