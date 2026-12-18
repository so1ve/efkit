import { useEffect, useMemo, useRef, useState } from "react";
import {
  COMBAT_CATALOG,
  ELEM_PALETTES,
  formatSpBars,
  OFFICIAL_INFLICTION_ICONS,
  renderCombatStageFrame,
  resolveEnemyOfficialStatusTiles,
  resolveStepSkillIcon,
  type CombatElement,
  type LitComboPrompt,
  type OperatorCombatLoadout,
  type OperatorMechanismBadge,
  type PlaybackFrameSnapshot,
} from "../lib/combat";
import { resolveOperatorPortraitUrl } from "../lib/game-data";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, SlashDivider } from "./OperatorControls";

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
      const w = Math.max(280, Math.round(cr.width));
      const h = w < 600 ? 264 : 256;
      setCanvasSize((prev) =>
        prev.w === w && prev.h === h ? prev : { w, h }
      );
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    renderCombatStageFrame({
      canvas,
      width: canvasSize.w,
      height: canvasSize.h,
      squad,
      mainControlOp,
      enemyAvatarUrl: resolveEnemyAvatar(enemyId),
      enemyName,
      frame,
      imageCache: imgCacheRef.current,
    });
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
    () => resolveEnemyOfficialStatusTiles(frame.enemyVisual),
    [frame.enemyVisual]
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
    ev.inflictElement && ev.inflictStacks > 0 ? ev.inflictElement : null;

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

  const isAnyBattleCasting =
    activeStep != null &&
    (activeStep.kind === "battle_skill" ||
      activeStep.kind === "liino_toggle" ||
      activeStep.kind === "stance_cancel") &&
    frame.stepProgress < 0.45;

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
      <div className="pointer-events-none absolute inset-y-0 left-1/2 z-10 flex w-full max-w-[660px] -translate-x-1/2 flex-col justify-between px-1.5 py-1.5 sm:px-2.5">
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
              className="pointer-events-auto absolute top-[46%] right-1.5 flex -translate-y-1/2 items-center gap-2 sm:top-1/2 sm:right-3 sm:gap-2.5"
            >
              {frame.litComboPrompts.map((prompt) => {
                const isFiring = prompt.state === "firing";
                const isPressSlam = isFiring && prompt.progress < 0.3;
                const elemAccent = ELEM_PALETTES[prompt.element].mid;
                const ringR = 27;
                const ringCirc = 2 * Math.PI * ringR;
                const arcOffset = isFiring
                  ? ringCirc * Math.max(0, prompt.progress - 0.25) * 0.75
                  : ringCirc * (1 - Math.max(0.18, prompt.progress));
                const firingScale = isPressSlam
                  ? 0.9
                  : 1 + Math.min(0.14, (prompt.progress - 0.3) * 0.28);
                const firingOpacity =
                  prompt.progress <= 0.68
                    ? 1
                    : Math.max(0.2, 1 - ((prompt.progress - 0.68) / 0.32) * 0.8);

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
                            opacity: firingOpacity,
                            transform: `scale(${firingScale.toFixed(3)})`,
                          }
                        : undefined
                    }
                    className="group relative inline-flex h-12 w-12 cursor-pointer items-center justify-center rounded-full transition-transform duration-75 focus:outline-none sm:h-14 sm:w-14"
                  >
                    {isFiring && (
                      <>
                        <span
                          aria-hidden="true"
                          style={{
                            borderColor: "#ebe028",
                            transform: `scale(${(1 + prompt.progress * 0.52).toFixed(3)})`,
                            opacity: Math.max(0, 1 - prompt.progress * 0.95),
                          }}
                          className="pointer-events-none absolute inset-0 rounded-full border-2"
                        />
                        <span
                          aria-hidden="true"
                          style={{
                            borderColor: "#4ade80",
                            transform: `scale(${(1.08 + prompt.progress * 0.72).toFixed(3)})`,
                            opacity: Math.max(0, 0.85 - prompt.progress),
                          }}
                          className="pointer-events-none absolute inset-0 rounded-full border-2"
                        />
                      </>
                    )}

                    <svg
                      viewBox="0 0 60 60"
                      className="pointer-events-none absolute -inset-0.5 h-[52px] w-[52px] -rotate-90 overflow-visible sm:h-[60px] sm:w-[60px]"
                      aria-hidden="true"
                    >
                      <circle
                        cx="30"
                        cy="30"
                        r={ringR}
                        fill="rgba(18, 22, 28, 0.82)"
                        stroke={
                          isFiring
                            ? "rgba(235, 224, 40, 0.85)"
                            : "rgba(255, 255, 255, 0.28)"
                        }
                        strokeWidth={isFiring ? "3" : "2.4"}
                      />
                      <circle
                        cx="30"
                        cy="30"
                        r={ringR}
                        fill="none"
                        stroke={isFiring ? "#4ade80" : elemAccent}
                        strokeWidth={isFiring ? "3.6" : "2.6"}
                        strokeLinecap="round"
                        strokeDasharray={ringCirc}
                        strokeDashoffset={arcOffset}
                        style={{
                          filter: `drop-shadow(0 0 ${isFiring ? "8px" : "5px"} ${
                            isFiring ? "#4ade80" : elemAccent
                          })`,
                        }}
                      />
                    </svg>

                    <span
                      className={`relative inline-flex h-[42px] w-[42px] items-center justify-center overflow-hidden rounded-full border bg-[#1b2028]/92 shadow-md transition-transform group-hover:scale-104 sm:h-[48px] sm:w-[48px] ${
                        isFiring
                          ? "border-[#ebe028] ring-2 ring-[#4ade80]"
                          : "border-white/45"
                      }`}
                    >
                      <img
                        src={resolveOperatorPortraitUrl(prompt.operatorName)}
                        alt={prompt.operatorName}
                        className="h-full w-full object-cover opacity-95"
                        draggable={false}
                      />
                      <span
                        aria-hidden="true"
                        style={{
                          background: isFiring
                            ? "linear-gradient(180deg, rgba(235,224,40,0.22) 0%, rgba(74,222,128,0.55) 100%)"
                            : `linear-gradient(180deg, transparent 52%, ${elemAccent}55 100%)`,
                        }}
                        className="pointer-events-none absolute inset-0"
                      />
                    </span>

                    <span className="pointer-events-none absolute -right-1 -bottom-1 inline-flex h-5.5 w-5.5 items-center justify-center rounded-full border border-white/75 bg-[#171b22]/95 shadow-md sm:h-6 sm:w-6">
                      <img
                        src={prompt.skillIcon}
                        alt=""
                        className="h-3.5 w-3.5 object-contain sm:h-4 sm:w-4"
                        draggable={false}
                      />
                    </span>

                    <span
                      className={`pointer-events-none absolute top-1/2 -left-2.5 inline-flex h-4.5 min-w-4.5 -translate-y-1/2 items-center justify-center rounded-[3px] border px-1 font-display-num text-[10px] font-extrabold whitespace-nowrap shadow-sm transition-transform ${
                        isFiring
                          ? "scale-115 border-white bg-[#ebe028] text-[#141413] ring-2 ring-white"
                          : prompt.isPrimaryNextE
                            ? "border-white bg-[#ebe028] text-[#141413]"
                            : "border-white/55 bg-[#14171d]/95 text-white"
                      }`}
                    >
                      {isFiring ? "E 连携" : "E"}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* BOTTOM TACTICAL CONSOLE: Squad Portraits + [Flanking Personal Gauges + Pixel-Aligned SP & HP Bar + Buff Chips] + [4 Battle Skill & Ult Rings] */}
        <div className="flex flex-col items-center gap-1 sm:flex-row sm:items-end sm:justify-between sm:gap-3">
          {/* Mobile-only compact SP + HP + Mechanism row seated strictly in the lower floor band below characters */}
          <div className="flex items-center gap-1.5 rounded bg-[#101319]/75 px-2 py-0.5 backdrop-blur-2xs sm:hidden">
            {leftGauges.slice(0, 1).map((g) => (
              <span
                key={`m-g-${g.operatorName}-${g.label}`}
                style={{ borderColor: ELEM_PALETTES[g.element].mid }}
                className="inline-flex items-center gap-1 rounded border bg-[#141820] px-1 py-0.5 font-display-num text-[9px] leading-none font-extrabold text-white"
              >
                <span>{g.label.slice(0, 2)}</span>
                <span>{g.valueText}</span>
              </span>
            ))}
            <div
              className={`flex w-[112px] flex-col rounded-xs transition-shadow ${
                isAnyBattleCasting
                  ? "ring-1 ring-[#ebe028] shadow-[0_0_8px_rgba(235,224,40,0.65)]"
                  : ""
              }`}
            >
              <div className="grid w-full grid-cols-3 gap-[2.5px]">
                {[0, 1, 2].map((barIdx) => {
                  const barFill = Math.max(
                    0,
                    Math.min(100, frame.liveSp - barIdx * 100)
                  );
                  return (
                    <div
                      key={`m-sp-${barIdx}`}
                      className="h-[5.5px] overflow-hidden rounded-[1.5px] border border-white/25 bg-[#14171d]/90"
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
              <div className="mt-[2px] h-[3.5px] w-full overflow-hidden rounded-[1px] bg-[#36d8ea]" />
            </div>
            <span className="font-display-num text-[10px] leading-none font-extrabold tabular-nums text-[#ebe028]">
              {formatSpBars(frame.liveSp)}
            </span>
          </div>

          <div className="flex w-full items-end justify-between gap-1.5 sm:contents">
            {/* LEFT: 4 Squad Portraits with Per-Operator Personal Stack Mini-Badge */}
            <div
              data-testid="official-squad-hud"
              className="flex shrink-0 items-end gap-1 sm:gap-1.5"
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
                      className={`relative inline-flex h-6.5 w-6.5 items-center justify-center rounded-full border transition-transform sm:h-8.5 sm:w-8.5 ${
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
                          className="absolute -bottom-0.5 -left-1 whitespace-nowrap rounded-[3px] border bg-[#11141b]/95 px-0.5 font-display-num text-[7.5px] leading-tight font-extrabold text-white shadow-2xs sm:text-[8px]"
                        >
                          {personalMech.valueText}
                        </span>
                      )}
                    </div>
                    <span className="h-[2.5px] w-6 rounded-full bg-[#36d8ea] sm:w-8" />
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
                  className={`grid w-full grid-cols-3 gap-[3px] rounded-xs transition-shadow ${
                    isAnyBattleCasting
                      ? "ring-1 ring-[#ebe028] shadow-[0_0_8px_rgba(235,224,40,0.65)]"
                      : ""
                  }`}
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
              className="flex shrink-0 items-end gap-1 sm:gap-2"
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
                    <div className="mb-0.5 flex h-7.5 items-end justify-center sm:h-9">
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

                    {/* MIDDLE: Official Circular Battle Skill Button (with Unmistakable Press-Down Slam, Flash Halo & Radial Cast Sweep!) */}
                    <div
                      title={
                        battleOverride
                          ? `${nm} ${battleOverride.label}`
                          : `${nm} 战技`
                      }
                      style={
                        isCastingBattle
                          ? {
                              background:
                                frame.stepProgress < 0.25
                                  ? `radial-gradient(circle, #ebe028 0%, ${elemCol} 90%)`
                                  : `linear-gradient(180deg, rgba(37,54,82,0.96) 25%, ${elemCol}cc 100%)`,
                              borderColor: "#ebe028",
                            }
                          : canCastBattle
                            ? {
                                background: `linear-gradient(180deg, rgba(31,36,45,0.92) 45%, ${elemCol}8a 100%)`,
                                borderColor: battleOverride?.highlight
                                  ? elemCol
                                  : undefined,
                              }
                            : undefined
                      }
                      className={`relative inline-flex h-7 w-7 items-center justify-center rounded-full border transition-transform duration-75 sm:h-9 sm:w-9 ${
                        isCastingBattle
                          ? frame.stepProgress < 0.25
                            ? "translate-y-0.5 scale-90 border-2 ring-2 ring-white shadow-[0_0_14px_#ebe028]"
                            : "scale-112 border-2 ring-2 ring-[#ebe028] shadow-[0_0_14px_rgba(235,224,40,0.85)]"
                          : battleOverride?.highlight
                            ? "border-2 shadow-[0_0_8px_rgba(255,255,255,0.22)]"
                            : canCastBattle
                              ? "border-white/55"
                              : "border-white/25 bg-[#1b1f27]/85 opacity-70"
                      }`}
                    >
                      {/* Unmistakable Battle-Skill Press Tag & Shockwave Ripple */}
                      {isCastingBattle && (
                        <>
                          <span
                            aria-hidden="true"
                            className="pointer-events-none absolute -top-3.5 left-1/2 z-20 -translate-x-1/2 rounded-[2px] border border-white bg-[#ebe028] px-1 py-[0.5px] text-[8px] leading-none font-black whitespace-nowrap text-[#141413] shadow-sm"
                          >
                            战技
                          </span>
                          {frame.stepProgress < 0.65 && (
                            <span
                              aria-hidden="true"
                              style={{ borderColor: "#ebe028" }}
                              className="pointer-events-none absolute -inset-1.5 animate-ping rounded-full border-2 opacity-85"
                            />
                          )}
                          <svg
                            viewBox="0 0 38 38"
                            className="pointer-events-none absolute -inset-0.5 h-full w-full -rotate-90 overflow-visible"
                            aria-hidden="true"
                          >
                            <circle
                              cx="19"
                              cy="19"
                              r="17.5"
                              fill="none"
                              stroke="#ebe028"
                              strokeWidth="2.8"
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
                        className={`h-4 w-4 object-contain sm:h-5 sm:w-5 ${
                          isCastingBattle && frame.stepProgress < 0.25
                            ? "brightness-125"
                            : ""
                        }`}
                        draggable={false}
                      />
                    </div>

                    {/* BOTTOM: Square Keycap [1]..[4] with Live Hold-Fill / Press Slam Highlight */}
                    <span
                      className={`relative mt-0.5 inline-flex h-3.5 min-w-3.5 items-center justify-center overflow-hidden rounded-[2px] border px-1 font-display-num text-[8.5px] leading-none font-extrabold transition-transform ${
                        isCastingBattle || isReleasingUlt
                          ? "scale-120 border-white bg-[#ebe028] text-[#141413] ring-1 ring-white"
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
