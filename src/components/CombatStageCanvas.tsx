import { useEffect, useMemo, useRef, useState } from "react";
import {
  getCombatOperator,
  ELEM_PALETTES,
  formatSpBars,
  renderCombatStageFrame,
  resolveStepSkillIcon,
  type LitComboPrompt,
  type OperatorCombatLoadout,
  type OperatorMechanismBadge,
  type PlaybackFrameSnapshot,
} from "../lib/combat";
import { resolveOperatorPortraitUrl } from "../lib/game-data";
import { CombatStageBossHud, describeArcPath } from "./CombatStageBossHud";
import { CombatStageSkillRings } from "./CombatStageSkillRings";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";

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
  const progressRatio = hasStacks
    ? Math.max(0, Math.min(1, (badge.stacks ?? 0) / badge.maxStacks!))
    : hasTimer
      ? Math.max(0, Math.min(1, badge.remainSec! / badge.totalSec!))
      : null;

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
          ) : progressRatio != null ? (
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
                strokeDashoffset={circ * (1 - progressRatio)}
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

function SpBarSegments({
  liveSp,
  barHeightClass,
  keyPrefix,
}: {
  liveSp: number;
  barHeightClass: string;
  keyPrefix: string;
}) {
  return (
    <>
      {[0, 1, 2].map((barIdx) => {
        const barFill = Math.max(0, Math.min(100, liveSp - barIdx * 100));
        return (
          <div
            key={`${keyPrefix}-${barIdx}`}
            className={`${barHeightClass} overflow-hidden rounded-[1.5px] border border-white/25 bg-[#14171d]/90`}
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
    </>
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
  }, [squad, enemyId, frame.activeStep, frame.liveHud.battleSkillOverride]);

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
    ? (getCombatOperator(activeStep.operatorName)?.element ?? "Physical")
    : "Physical";
  const cutInAccent = ELEM_PALETTES[cutInElem].mid;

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
        <CombatStageBossHud
          enemyId={enemyId}
          enemyName={enemyName}
          enemyLevel={enemyLevel}
          frame={frame}
        />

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

        {/* BOTTOM TACTICAL CONSOLE */}
        <div className="flex flex-col items-center gap-1 sm:flex-row sm:items-end sm:justify-between sm:gap-3">
          {/* Mobile-only compact SP + HP + Mechanism row */}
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
                <SpBarSegments
                  liveSp={frame.liveSp}
                  barHeightClass="h-[5.5px]"
                  keyPrefix="m-sp"
                />
              </div>
              <div className="mt-[2px] h-[3.5px] w-full overflow-hidden rounded-[1px] bg-[#36d8ea]" />
            </div>
            <span className="font-display-num text-[10px] leading-none font-extrabold tabular-nums text-[#ebe028]">
              {formatSpBars(frame.liveSp)}
            </span>
          </div>

          <div className="flex w-full items-end justify-between gap-1.5 sm:contents">
            {/* LEFT: 4 Squad Portraits */}
            <div
              data-testid="official-squad-hud"
              className="flex shrink-0 items-end gap-1 sm:gap-1.5"
            >
              {squad.map((slot, idx) => {
                const nm = slot.operatorName;
                const opMeta = getCombatOperator(slot.operatorId || nm);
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

            {/* CENTER: Personal Mechanism Gauges + Aligned SP/HP Bar + Buff Chips */}
            <div
              data-testid="official-sp-hud"
              className="hidden items-end gap-2 sm:flex"
            >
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

              <div className="flex w-[156px] flex-col">
                <div className="mb-0.5 flex w-full items-center justify-between text-[9px] leading-none">
                  <span className="font-bold text-white/60">技力 / 生命</span>
                  <span className="font-display-num font-extrabold tabular-nums text-[#ebe028]">
                    {formatSpBars(frame.liveSp)} / 3格
                  </span>
                </div>

                <div
                  data-testid="aligned-sp-track"
                  className={`grid w-full grid-cols-3 gap-[3px] rounded-xs transition-shadow ${
                    isAnyBattleCasting
                      ? "ring-1 ring-[#ebe028] shadow-[0_0_8px_rgba(235,224,40,0.65)]"
                      : ""
                  }`}
                  aria-label="实战三格技力槽"
                >
                  <SpBarSegments
                    liveSp={frame.liveSp}
                    barHeightClass="h-[6.5px]"
                    keyPrefix="hud-sp"
                  />
                </div>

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

            <CombatStageSkillRings squad={squad} frame={frame} />
          </div>
        </div>
      </div>
    </div>
  );
}
