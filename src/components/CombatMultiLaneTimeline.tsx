import { useMemo, useRef, useState } from "react";
import { Package } from "lucide-react";
import {
  ELEMENT_COLORS,
  resolveCueSkillIcon,
  type CueInstructionReport,
  type CueSectionReport,
  type InstructionActionKind,
  type SlotLoadoutState,
  type TierSolutionReport,
} from "../lib/combat";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan } from "./OperatorControls";

type TimelineZoom = 1 | 2 | 3;

const ZOOM_OPTIONS: readonly { value: TimelineZoom; label: string }[] = [
  { value: 1, label: "全景" },
  { value: 2, label: "2x" },
  { value: 3, label: "3x" },
];

function actionPinRingClasses(
  action: InstructionActionKind,
  isOffField: boolean
): string {
  if (action === "ultimate" || action === "ultimate_p2") {
    return "border-[#d8b11e] bg-[#211f19] text-[#fae06b]";
  }
  if (action === "combo") {
    return "border-[#26966b] bg-[#172821] text-[#86efac]";
  }
  if (action === "plunge" || action === "pickup") {
    return "border-[#c2662d] bg-[#2a1d15] text-[#fdba74]";
  }
  return isOffField
    ? "border-[#4b83bd] bg-[#182636] text-[#bfdbfe]"
    : "border-[#3b6998] bg-[#1a2430] text-[#93c5fd]";
}

function actionStemColor(action: InstructionActionKind): string {
  if (action === "ultimate" || action === "ultimate_p2") {
    return "#d8b11e";
  }
  if (action === "combo") {
    return "#26966b";
  }
  if (action === "plunge" || action === "pickup") {
    return "#c2662d";
  }
  return "#4b83bd";
}

function actionDurationFillColor(action: InstructionActionKind): string {
  if (action === "ultimate" || action === "ultimate_p2") {
    return "rgba(229, 184, 0, 0.24)";
  }
  if (action === "combo") {
    return "rgba(38, 150, 107, 0.20)";
  }
  if (action === "plunge" || action === "pickup") {
    return "rgba(217, 119, 54, 0.20)";
  }
  return "rgba(75, 131, 189, 0.20)";
}

function fallbackShortActionLabel(action: InstructionActionKind): string {
  switch (action) {
    case "ultimate":
      return "终结";
    case "ultimate_p2":
      return "二段";
    case "combo":
      return "连携";
    case "plunge":
      return "下落";
    case "pickup":
      return "拾取";
    default:
      return "战技";
  }
}

function buffPriorityScore(label: string, category: string): number {
  if (/笔意|记录|真伤/.test(label)) return 100;
  if (/脆弱|减抗|无视|破防|碎甲|失衡|导电|腐蚀/.test(label)) return 85;
  if (/增幅|铁誓|连击|全队/.test(label) || category === "amp") return 70;
  if (/物伤|寒伤|冰伤|火伤|热熔|电磁|自然|法术|增伤/.test(label)) return 55;
  return 30;
}

function resolveBuffAccent(
  label: string,
  element?: string | null
): { stroke: string; fill: string } {
  if (/笔意|记录|真伤/.test(label)) {
    return { stroke: "#0284c7", fill: "rgba(2, 132, 199, 0.16)" };
  }
  if (/脆弱|减抗|破防|失衡|导电|腐蚀/.test(label)) {
    return { stroke: "#d97706", fill: "rgba(217, 119, 6, 0.16)" };
  }
  if (element && element !== "Physical" && element in ELEMENT_COLORS) {
    const hex = ELEMENT_COLORS[element as keyof typeof ELEMENT_COLORS];
    return { stroke: hex, fill: `color-mix(in srgb, ${hex} 18%, transparent)` };
  }
  if (/增幅|全队|铁誓|物伤|增伤/.test(label)) {
    return { stroke: "#2f855a", fill: "rgba(47, 133, 90, 0.15)" };
  }
  return { stroke: "#4f79ab", fill: "rgba(79, 121, 171, 0.15)" };
}

interface PhaseBandItem {
  key: string;
  title: string;
  isBurst: boolean;
  startMs: number;
  endMs: number;
}

function buildPhaseBands(
  sections: readonly CueSectionReport[],
  cueByIdx: Map<number, CueInstructionReport>
): PhaseBandItem[] {
  const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
  const totalChargeRounds = sections
    .filter((s) => s.kind === "charge_loop")
    .reduce((acc, s) => acc + Math.max(1, s.roundProgramIndices.length), 0);

  let chargeNo = 0;
  let burstNo = 0;
  const out: PhaseBandItem[] = [];

  for (const sec of sections) {
    if (sec.kind === "charge_loop" && sec.roundProgramIndices.length > 0) {
      sec.roundProgramIndices.forEach((rIndices, rIdx) => {
        chargeNo += 1;
        const first = rIndices.length > 0 ? cueByIdx.get(rIndices[0]!) : undefined;
        const last =
          rIndices.length > 0
            ? cueByIdx.get(rIndices[rIndices.length - 1]!)
            : undefined;
        out.push({
          key: `${sec.key}-b-${rIdx}`,
          title: totalChargeRounds <= 1 ? "充能铺垫" : `充能第 ${chargeNo} 轮`,
          isBurst: false,
          startMs: first?.pressElapsedMs ?? sec.startElapsedMs,
          endMs: last?.releaseElapsedMs ?? sec.endElapsedMs,
        });
      });
    } else {
      const isBurst = sec.kind === "burst_payoff";
      if (isBurst) burstNo += 1;
      out.push({
        key: sec.key,
        title: isBurst && totalBursts > 1 ? `第 ${burstNo} 轮爆发` : sec.title,
        isBurst,
        startMs: sec.startElapsedMs,
        endMs: sec.endElapsedMs,
      });
    }
  }
  // Connect adjacent phase bands seamlessly up to the next phase start (controller auto-attack transition)
  for (let i = 0; i + 1 < out.length; i++) {
    if (out[i + 1]!.startMs > out[i]!.endMs) {
      out[i]!.endMs = out[i + 1]!.startMs;
    }
  }
  return out;
}

export function CombatMultiLaneTimeline({
  solution,
  squad,
  selectedProgramIndex,
  playTimeSec,
  isPlayerOpen,
  onSelectProgramIndex,
  onSeekTime,
}: {
  solution: TierSolutionReport;
  squad: readonly SlotLoadoutState[];
  selectedProgramIndex: number | null;
  playTimeSec: number;
  isPlayerOpen: boolean;
  onSelectProgramIndex: (idx: number) => void;
  onSeekTime: (timeSec: number) => void;
}) {
  const [zoom, setZoom] = useState<TimelineZoom>(1);
  const [hoveredProgramIdx, setHoveredProgramIdx] = useState<number | null>(
    null
  );
  const trackAreaRef = useRef<HTMLDivElement>(null);
  const ml = solution.multiLane;
  const totalMs = Math.max(1000, ml.totalElapsedMs);
  const totalSec = totalMs / 1000;
  const trackMinPx = zoom === 1 ? 940 : zoom === 2 ? 1760 : 2580;

  const cueByProgramIdx = useMemo(() => {
    const map = new Map<number, CueInstructionReport>();
    for (const c of solution.cues) {
      map.set(c.programIndex, c);
    }
    return map;
  }, [solution.cues]);

  const phaseBands = useMemo(
    () => buildPhaseBands(solution.sections, cueByProgramIdx),
    [solution.sections, cueByProgramIdx]
  );

  const tickMarks = useMemo(() => {
    const baseStep = totalSec <= 20 ? 2 : totalSec <= 50 ? 5 : 10;
    const stepSec = zoom >= 2 ? Math.max(1, Math.floor(baseStep / 2)) : baseStep;
    const list: number[] = [];
    for (let s = 0; s <= totalSec + 0.01; s += stepSec) {
      list.push(s);
    }
    return list;
  }, [totalSec, zoom]);

  const pctOfMs = (ms: number) =>
    Math.max(0, Math.min(100, (ms / totalMs) * 100));

  const inspectedIdx = hoveredProgramIdx ?? selectedProgramIndex;
  const inspectedCue =
    inspectedIdx != null ? cueByProgramIdx.get(inspectedIdx) : undefined;

  const selectedCue =
    selectedProgramIndex != null
      ? cueByProgramIdx.get(selectedProgramIndex)
      : undefined;

  const cursorSec = isPlayerOpen
    ? playTimeSec
    : selectedCue
      ? selectedCue.pressElapsedMs / 1000
      : null;

  const handleRulerClick = (clientX: number) => {
    const el = trackAreaRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    onSeekTime(ratio * totalSec);
  };

  // Group & prioritize buff coverage spans so burst vulnerabilities/pools sit at the top
  const groupedBuffLanes = useMemo(() => {
    const byLabel = new Map<
      string,
      Array<(typeof ml.buffSpans)[number]>
    >();
    for (const sp of ml.buffSpans) {
      if (sp.endElapsedMs <= sp.startElapsedMs + 80) continue;
      const arr = byLabel.get(sp.label);
      if (arr) arr.push(sp);
      else byLabel.set(sp.label, [sp]);
    }
    return [...byLabel.entries()]
      .sort((a, b) => {
        const sa = buffPriorityScore(a[0], a[1][0]?.category ?? "");
        const sb = buffPriorityScore(b[0], b[1][0]?.category ?? "");
        return sb - sa;
      })
      .slice(0, 8);
  }, [ml.buffSpans]);

  const renderGridAndWash = () => (
    <>
      {/* Burst Window Subtle Highlight Wash */}
      {phaseBands
        .filter((b) => b.isBurst)
        .map((b) => {
          const l = pctOfMs(b.startMs);
          const w = Math.max(0.5, pctOfMs(b.endMs) - l);
          return (
            <span
              key={`wash-${b.key}`}
              style={{ left: `${l}%`, width: `${w}%` }}
              className="pointer-events-none absolute inset-y-0 bg-[var(--accent-bg)]/35"
            />
          );
        })}

      {/* Vertical Time Gridlines */}
      {tickMarks.map((s) => {
        if (s <= 0) return null;
        const left = Math.min(100, (s / totalSec) * 100);
        return (
          <span
            key={`grid-${s}`}
            style={{ left: `${left}%` }}
            className="pointer-events-none absolute inset-y-0 w-px bg-[var(--border-subtle)]/90"
          />
        );
      })}
    </>
  );

  return (
    <div
      data-testid="combat-multilane-timeline"
      className="mt-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/55 p-2.5"
    >
      {/* Top Header: Summary + Inspected Step Readout + Legend + Zoom Controls */}
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-[11px]">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-bold text-[var(--ink)]">
            多轨并发真实时间刻度图
          </span>
          <span className="tabular-nums text-[var(--ink-muted)]">
            现实 {(ml.totalElapsedMs / 1000).toFixed(1)}s / 战斗表{" "}
            {(ml.totalCombatMs / 1000).toFixed(1)}s
          </span>
          {inspectedCue && (
            <span className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10.5px] tabular-nums text-[var(--ink)]">
              <strong className="font-display-num font-bold">
                {inspectedCue.pressNumber != null
                  ? `#${inspectedCue.pressNumber}`
                  : "停手"}
              </strong>
              <span className="font-semibold">
                {inspectedCue.operatorName} {inspectedCue.actionLabel}
              </span>
              <span className="text-[var(--ink-muted)]">
                {(inspectedCue.pressElapsedMs / 1000).toFixed(2)}s
                {inspectedCue.totalDamage > 0
                  ? ` / ${formatWan(inspectedCue.totalDamage)}`
                  : ""}
              </span>
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2.5 text-[10px] text-[var(--ink-muted)]">
          <span className="inline-flex items-center gap-1">
            <span className="inline-flex h-3 w-3 items-center justify-center rounded-full border border-[#4b83bd] bg-[#182636]">
              <span className="h-1 w-1 rounded-full bg-[#bfdbfe]" />
            </span>
            <span>瞬发脱手拍点</span>
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="inline-flex h-3 items-center rounded-[2px] border border-[var(--accent)] bg-[var(--accent-bg)] px-0.5 text-[8.5px] leading-none font-bold text-[var(--ink)]">
              重
            </span>
            <span>驻场重击攒技</span>
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2.5 w-3.5 rounded-xs border border-[#d8b11e] bg-[#211f19]" />
            <span>终结/持续动作</span>
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2.5 w-2.5 rounded-xs border border-[#e6be20]/70 bg-[#e6be20]/22" />
            <span>特写时停</span>
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rotate-45 border border-[#181714] bg-[#f59e0b]" />
            <span>核心命中</span>
          </span>

          <div
            role="group"
            aria-label="时间轴缩放"
            className="inline-flex items-center rounded border border-[var(--border)] bg-[var(--surface)] p-0.5"
          >
            {ZOOM_OPTIONS.map((opt) => (
              <button
                key={opt.value}
                type="button"
                onClick={() => setZoom(opt.value)}
                className={`rounded-xs px-1.5 py-0.5 text-[10px] font-bold transition-colors ${
                  zoom === opt.value
                    ? "bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Scrollable Multi-Lane Viewport with Sticky Left Label Rail */}
      <div className="overflow-x-auto rounded border border-[var(--border)] bg-[var(--surface)]">
        <div style={{ minWidth: `${trackMinPx + 100}px` }}>
          {/* Row 0: Phase / Round Band Strip */}
          {phaseBands.length > 0 && (
            <div className="flex items-center border-b border-[var(--border-subtle)] bg-[var(--surface-subtle)]/50">
              <div className="sticky left-0 z-30 flex h-6 w-22 shrink-0 items-center border-r border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[10px] font-semibold text-[var(--ink-muted)] sm:w-32 sm:px-2">
                <span className="truncate">轮次与阶段</span>
              </div>
              <div
                onClick={(e) => handleRulerClick(e.clientX)}
                className="relative h-6 flex-1 cursor-pointer select-none"
              >
                {phaseBands.map((b) => {
                  const l = pctOfMs(b.startMs);
                  const w = Math.max(1.2, pctOfMs(b.endMs) - l);
                  return (
                    <span
                      key={b.key}
                      style={{ left: `${l}%`, width: `${w}%` }}
                      title={`${b.title} (${(b.startMs / 1000).toFixed(1)}s - ${(
                        b.endMs / 1000
                      ).toFixed(1)}s)`}
                      className={`absolute top-0.5 bottom-0.5 flex items-center overflow-hidden rounded-xs border px-1.5 text-[10px] whitespace-nowrap ${
                        b.isBurst
                          ? "border-[var(--accent)]/75 bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                          : "border-[var(--border)] bg-[var(--surface)] font-semibold text-[var(--ink-secondary)]"
                      }`}
                    >
                      <span className="truncate">{b.title}</span>
                    </span>
                  );
                })}
              </div>
            </div>
          )}

          {/* Row 1: Time Ruler */}
          <div className="flex items-center border-b border-[var(--border)] bg-[var(--surface-subtle)]/30">
            <div className="sticky left-0 z-30 flex h-5 w-22 shrink-0 items-center border-r border-[var(--border)] bg-[var(--surface)] px-1.5 text-[10px] font-semibold text-[var(--ink-muted)] sm:w-32 sm:px-2">
              <span className="truncate">现实时间轴</span>
            </div>
            <div
              ref={trackAreaRef}
              onClick={(e) => handleRulerClick(e.clientX)}
              title="点击任意时间位置同步实机画面与状态"
              className="relative h-5 flex-1 cursor-pointer select-none"
            >
              {tickMarks.map((s, tIdx) => {
                const left = Math.min(100, (s / totalSec) * 100);
                const isFirst = tIdx === 0;
                const isLast = left > 97;
                return (
                  <span
                    key={`tick-${s}`}
                    style={{ left: `${left}%` }}
                    className={`pointer-events-none absolute bottom-0.5 font-display-num text-[10px] tabular-nums text-[var(--ink-muted)] ${
                      isFirst
                        ? "translate-x-1"
                        : isLast
                          ? "-translate-x-full pr-1"
                          : "-translate-x-1/2"
                    }`}
                  >
                    {s.toFixed(0)}s
                  </span>
                );
              })}
            </div>
          </div>

          {/* Rows 2..5: 4 Concurrent Operator Action Lanes (On-field attack/SP baseline embedded directly in active controller lane) */}
          <div className="divide-y divide-[var(--border-subtle)]">
            {squad.map((slot, slotIdx) => {
              if (!slot.operatorName) return null;
              const opSpans = ml.actorSpans
                .filter((a) => a.slot === slotIdx)
                .slice()
                .sort((a, b) => a.startElapsedMs - b.startElapsedMs);
              const opHits = ml.hits.filter(
                (h) =>
                  h.slot === slotIdx &&
                  (h.isAnchorHit ||
                    h.missedCoverages.length > 0 ||
                    h.damage >= solution.totalDamage * 0.05)
              );
              const slotChains = ml.controllerChains.filter(
                (ch) => ch.slot === slotIdx
              );
              const slotFinalStrikes = slotChains.filter(
                (ch) => ch.isFinalStrike
              ).length;
              const isController = slotIdx === solution.mainControlSlot;
              const hasOnFieldRail = isController || slotChains.length > 0;
              const isPureOffField =
                !hasOnFieldRail &&
                opSpans.every(
                  (s) =>
                    s.isOffField ||
                    s.action === "ultimate" ||
                    s.action === "ultimate_p2"
                );

              // Merge contiguous controller swings into continuous on-field movement/SP-building bands
              const onFieldBands: Array<{
                startMs: number;
                endMs: number;
                enhanced: boolean;
              }> = [];
              for (const ch of slotChains) {
                const clampedEnd = Math.min(
                  ch.endElapsedMs,
                  ch.startElapsedMs + (ch.isFinalStrike ? 1450 : 1050)
                );
                const prev = onFieldBands[onFieldBands.length - 1];
                if (
                  prev &&
                  prev.enhanced === ch.isEnhancedForm &&
                  ch.startElapsedMs <= prev.endMs + 2200
                ) {
                  prev.endMs = Math.max(prev.endMs, clampedEnd);
                } else {
                  onFieldBands.push({
                    startMs: ch.startElapsedMs,
                    endMs: clampedEnd,
                    enhanced: ch.isEnhancedForm,
                  });
                }
              }

              return (
                <div
                  key={`lane-op-${slotIdx}`}
                  className={`flex items-stretch ${
                    isController ? "bg-[var(--accent-bg)]/10" : ""
                  }`}
                >
                  {/* Sticky Left-Aligned Operator Header */}
                  <div
                    className={`sticky left-0 z-30 flex w-22 shrink-0 flex-col justify-center border-r border-[var(--border)] bg-[var(--surface)] px-1.5 sm:w-32 sm:px-2 ${
                      hasOnFieldRail ? "h-12" : "h-8.5"
                    }`}
                  >
                    <div className="flex items-center gap-1 sm:gap-1.5">
                      <OperatorAvatar name={slot.operatorName} size="xs" />
                      <span className="min-w-0 flex-1 truncate text-xs font-bold text-[var(--ink)]">
                        {slot.operatorName}
                      </span>
                      {isController ? (
                        <span className="shrink-0 rounded border border-[var(--accent)]/60 bg-[var(--accent-bg)] px-1 py-0.2 text-[9px] font-bold text-[var(--ink)]">
                          主控
                        </span>
                      ) : hasOnFieldRail ? (
                        <span className="shrink-0 rounded border border-[#d8b11e]/55 bg-[#e6be20]/15 px-1 py-0.2 text-[9px] font-semibold text-[var(--ink-secondary)]">
                          接管
                        </span>
                      ) : isPureOffField ? (
                        <span className="hidden shrink-0 rounded bg-[var(--surface-subtle)] px-1 py-0.2 text-[9px] font-medium text-[var(--ink-muted)] sm:inline-block">
                          脱手
                        </span>
                      ) : null}
                    </div>
                    {hasOnFieldRail && (
                      <div className="mt-0.5 flex items-center justify-between text-[9.5px] leading-none text-[var(--ink-muted)]">
                        <span className="truncate">
                          {isController ? (
                            <>
                              驻场<span className="hidden sm:inline">平A/走位</span>
                            </>
                          ) : (
                            <>
                              强化<span className="hidden sm:inline">驻场平A</span>
                            </>
                          )}
                        </span>
                        {slotFinalStrikes > 0 && (
                          <span className="shrink-0 font-display-num font-semibold text-[var(--ink-secondary)]">
                            重x{slotFinalStrikes}
                          </span>
                        )}
                      </div>
                    )}
                  </div>

                  {/* Operator Timeline Track */}
                  <div
                    onClick={(e) => handleRulerClick(e.clientX)}
                    className={`relative flex-1 cursor-pointer overflow-hidden ${
                      hasOnFieldRail ? "h-12" : "h-8.5"
                    }`}
                  >
                    {renderGridAndWash()}

                    {/* Shaded Ultimate Cinematic Stop Bands */}
                    {ml.cinematicSpans.map((cin, cIdx) => {
                      const l = pctOfMs(cin.startElapsedMs);
                      const w = Math.max(
                        0.35,
                        pctOfMs(cin.endElapsedMs) - l
                      );
                      return (
                        <span
                          key={`cin-${slotIdx}-${cIdx}`}
                          style={{ left: `${l}%`, width: `${w}%` }}
                          title={`${cin.operatorName} 终结技特写时停 (${(
                            (cin.endElapsedMs - cin.startElapsedMs) /
                            1000
                          ).toFixed(2)}s 战斗表暂停)`}
                          className="pointer-events-none absolute inset-y-0 border-x border-[#e6be20]/35 bg-[#e6be20]/16"
                        />
                      );
                    })}

                    {/* Embedded Continuous On-Field Attack / Heavy-Strike / SP-Building Rail */}
                    {hasOnFieldRail && (
                      <>
                        {onFieldBands.map((band, bIdx) => {
                          const l = pctOfMs(band.startMs);
                          const w = Math.max(0.6, pctOfMs(band.endMs) - l);
                          return (
                            <span
                              key={`of-band-${slotIdx}-${bIdx}`}
                              style={{ left: `${l}%`, width: `${w}%` }}
                              title={`${slot.operatorName} ${
                                band.enhanced
                                  ? "大招接管持续攻击"
                                  : "驻场持续普攻 / 重击攒技 / 走位"
                              } (${(band.startMs / 1000).toFixed(1)}s - ${(
                                band.endMs / 1000
                              ).toFixed(1)}s)`}
                              className={`pointer-events-none absolute bottom-1 h-3.5 rounded-xs border ${
                                band.enhanced
                                  ? "border-[#d8b11e]/55 bg-[#e6be20]/18"
                                  : "border-[var(--accent)]/35 bg-[var(--accent-bg)]/45"
                              }`}
                            />
                          );
                        })}
                        {slotChains.map((ch, cIdx) => {
                          const l = pctOfMs(ch.startElapsedMs);
                          const clampedEndMs = Math.min(
                            ch.endElapsedMs,
                            ch.startElapsedMs + (ch.isFinalStrike ? 1350 : 950)
                          );
                          const w = Math.max(
                            ch.isFinalStrike ? 1.15 : 0.35,
                            pctOfMs(clampedEndMs) - l
                          );
                          return (
                            <span
                              key={`of-ch-${slotIdx}-${cIdx}`}
                              style={{ left: `${l}%`, width: `${w}%` }}
                              title={`${ch.operatorName} ${
                                ch.isFinalStrike
                                  ? `第${Math.max(1, ch.stageIndex)}段 重击回技`
                                  : `驻场普攻 A${Math.max(1, ch.stageIndex)}`
                              } (${(ch.startElapsedMs / 1000).toFixed(2)}s)`}
                              className={
                                ch.isFinalStrike
                                  ? "absolute bottom-1 z-10 flex h-3.5 min-w-[13px] items-center justify-center rounded-[2px] border border-[var(--accent)] bg-[var(--accent-bg)] px-0.5 text-[8.5px] leading-none font-bold text-[var(--ink)] shadow-2xs"
                                  : "pointer-events-none absolute bottom-1.5 h-2.5 border-r border-[var(--ink)]/18"
                              }
                            >
                              {ch.isFinalStrike ? "重" : null}
                            </span>
                          );
                        })}
                      </>
                    )}

                    {/* Operator Skills: Instant Off-Field Impulse Pins vs True Sustained Duration Bars */}
                    {(() => {
                      const rawStarts = opSpans.map((sp) =>
                        pctOfMs(sp.startElapsedMs)
                      );
                      const pinLefts = rawStarts.slice();
                      const minPinGapPct = (21 / trackMinPx) * 100;
                      for (let i = 1; i < pinLefts.length; i++) {
                        if (pinLefts[i]! < pinLefts[i - 1]! + minPinGapPct) {
                          pinLefts[i] = Math.min(
                            97.8,
                            pinLefts[i - 1]! + minPinGapPct
                          );
                        }
                      }
                      if (pinLefts.length > 0) {
                        const lastIdx = pinLefts.length - 1;
                        if (pinLefts[lastIdx]! > 96.5) {
                          pinLefts[lastIdx] = 96.5;
                        }
                      }

                      return opSpans.map((sp, aIdx) => {
                        const cue =
                          sp.programIndex != null
                            ? cueByProgramIdx.get(sp.programIndex)
                            : undefined;
                        const ownCinMs = cue?.cinematicMs ?? 0;
                        const combatDurMs = Math.max(
                          240,
                          sp.endCombatMs - sp.startCombatMs
                        );
                        const trueActiveEndMs = Math.min(
                          sp.endElapsedMs,
                          sp.startElapsedMs + ownCinMs + combatDurMs
                        );

                        const startPct = rawStarts[aIdx]!;
                        const pinLeftPct = pinLefts[aIdx]!;
                        const trueEndPct = pctOfMs(trueActiveEndMs);
                        const trueDurPct = Math.max(
                          0.5,
                          trueEndPct - startPct
                        );

                        const nextBoundPct =
                          aIdx + 1 < opSpans.length
                            ? pinLefts[aIdx + 1]!
                            : 99.6;
                        const availPct = Math.max(
                          0.6,
                          nextBoundPct - pinLeftPct
                        );
                        const availPx = (availPct / 100) * trackMinPx;

                        const iconSrc = resolveCueSkillIcon(
                          sp.operatorName,
                          sp.action,
                          cue?.formId,
                          sp.label
                        );
                        const shortKind =
                          cue?.shortLabel || fallbackShortActionLabel(sp.action);
                        const pressTag = sp.pressNumber
                          ? `#${sp.pressNumber}`
                          : "";
                        const isSustainedBar =
                          sp.action === "ultimate" ||
                          sp.action === "ultimate_p2" ||
                          (!sp.isOffField && combatDurMs >= 1450);

                        const isSel =
                          sp.programIndex != null &&
                          sp.programIndex === selectedProgramIndex;

                        const tooltip = `${
                          pressTag ? `${pressTag} ` : ""
                        }${sp.operatorName} ${sp.label}${
                          sp.isOffField ? " [后台脱手瞬发]" : ""
                        } @ ${(sp.startElapsedMs / 1000).toFixed(2)}s${
                          isSustainedBar
                            ? ` - ${(trueActiveEndMs / 1000).toFixed(2)}s`
                            : ""
                        }${
                          cue && cue.totalDamage > 0
                            ? ` / ${formatWan(cue.totalDamage)}`
                            : ""
                        }`;

                        if (!isSustainedBar) {
                          // Instant Trigger Pin: crisp vertical impulse line + 20x20 icon badge + un-boxed concise callout
                          const showShortKind = availPx >= 54;
                          const showPressOnly = !showShortKind && availPx >= 32 && Boolean(pressTag);

                          return (
                            <div key={`act-pin-${slotIdx}-${aIdx}`}>
                              <span
                                style={{
                                  left: `${startPct}%`,
                                  backgroundColor: actionStemColor(sp.action),
                                }}
                                className={`pointer-events-none absolute top-1 w-[1.5px] opacity-80 ${
                                  hasOnFieldRail ? "bottom-4" : "bottom-1"
                                }`}
                              />
                              <button
                                type="button"
                                onMouseEnter={() => {
                                  if (sp.programIndex != null) {
                                    setHoveredProgramIdx(sp.programIndex);
                                  }
                                }}
                                onMouseLeave={() => setHoveredProgramIdx(null)}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  if (sp.programIndex != null) {
                                    onSelectProgramIndex(sp.programIndex);
                                  }
                                }}
                                style={{
                                  left: `${pinLeftPct}%`,
                                  maxWidth: `calc(${availPct}% - 1px)`,
                                }}
                                title={tooltip}
                                className="group absolute top-1 z-10 inline-flex h-5 cursor-pointer items-center gap-1 overflow-hidden whitespace-nowrap focus-visible:outline-none"
                              >
                                <span
                                  className={`inline-flex h-5 w-5 shrink-0 items-center justify-center border shadow-2xs transition-transform group-hover:scale-105 group-hover:brightness-110 ${
                                    sp.isOffField ? "rounded-full" : "rounded"
                                  } ${actionPinRingClasses(
                                    sp.action,
                                    sp.isOffField
                                  )} ${
                                    isSel
                                      ? "ring-2 ring-[var(--accent-bright)]"
                                      : ""
                                  }`}
                                >
                                  {sp.action === "pickup" ? (
                                    <Package className="h-3 w-3 shrink-0" />
                                  ) : (
                                    <img
                                      src={iconSrc}
                                      alt=""
                                      draggable={false}
                                      className="h-3.5 w-3.5 shrink-0 object-contain"
                                    />
                                  )}
                                </span>
                                {showShortKind ? (
                                  <span className="truncate rounded-xs bg-[var(--surface)]/88 px-0.5 text-[10px] leading-none font-bold text-[var(--ink)]">
                                    {pressTag ? `${pressTag}` : ""}
                                    {shortKind}
                                  </span>
                                ) : showPressOnly ? (
                                  <span className="truncate rounded-xs bg-[var(--surface)]/85 px-0.5 font-display-num text-[9.5px] leading-none font-bold text-[var(--ink-secondary)]">
                                    {pressTag}
                                  </span>
                                ) : null}
                              </button>
                            </div>
                          );
                        }

                        // True Sustained Action / Ultimate Bar: width strictly matches true duration (never inflated by full prose!)
                        const barWidthPct = Math.min(
                          Math.max(trueDurPct, (22 / trackMinPx) * 100),
                          Math.max(1.2, availPct - 0.2)
                        );
                        const barWidthPx = (barWidthPct / 100) * trackMinPx;

                        return (
                          <div key={`act-bar-${slotIdx}-${aIdx}`}>
                            <span
                              style={{
                                left: `${startPct}%`,
                                width: `${trueDurPct}%`,
                                backgroundColor: actionDurationFillColor(
                                  sp.action
                                ),
                              }}
                              className={`pointer-events-none absolute top-1 rounded-xs ${
                                hasOnFieldRail ? "bottom-5" : "bottom-1.5"
                              }`}
                            />
                            <button
                              type="button"
                              onMouseEnter={() => {
                                if (sp.programIndex != null) {
                                  setHoveredProgramIdx(sp.programIndex);
                                }
                              }}
                              onMouseLeave={() => setHoveredProgramIdx(null)}
                              onClick={(e) => {
                                e.stopPropagation();
                                if (sp.programIndex != null) {
                                  onSelectProgramIndex(sp.programIndex);
                                }
                              }}
                              style={{
                                left: `${pinLeftPct}%`,
                                width: `${barWidthPct}%`,
                              }}
                              title={tooltip}
                              className={`absolute top-1 z-10 inline-flex h-5 cursor-pointer items-center gap-1 overflow-hidden rounded border px-1 text-[10px] leading-none font-bold whitespace-nowrap shadow-2xs transition-transform hover:z-20 hover:brightness-110 ${actionPinRingClasses(
                                sp.action,
                                sp.isOffField
                              )} ${
                                isSel
                                  ? "z-20 ring-2 ring-[var(--accent-bright)]"
                                  : ""
                              }`}
                            >
                              {sp.action === "pickup" ? (
                                <Package className="h-3 w-3 shrink-0" />
                              ) : (
                                <img
                                  src={iconSrc}
                                  alt=""
                                  draggable={false}
                                  className="h-3.5 w-3.5 shrink-0 object-contain"
                                />
                              )}
                              {barWidthPx >= 52 ? (
                                <span className="truncate">
                                  {pressTag ? `${pressTag} ` : ""}
                                  {shortKind}
                                </span>
                              ) : barWidthPx >= 34 && pressTag ? (
                                <span className="truncate font-display-num">
                                  {pressTag}
                                </span>
                              ) : null}
                            </button>
                            {barWidthPx < 52 && availPx >= barWidthPx + 42 && (
                              <span
                                style={{
                                  left: `calc(${pinLeftPct + barWidthPct}% + 3px)`,
                                }}
                                className="pointer-events-none absolute top-1.5 z-10 rounded-xs bg-[var(--surface)]/88 px-0.5 text-[10px] leading-none font-bold whitespace-nowrap text-[var(--ink)]"
                              >
                                {pressTag ? `${pressTag}` : ""}
                                {shortKind}
                              </span>
                            )}
                          </div>
                        );
                      });
                    })()}

                    {/* High-Contrast Payoff Hit Diamonds */}
                    {opHits.map((h, hIdx) => {
                      const l = pctOfMs(h.elapsedMs);
                      const hasMissed = h.missedCoverages.length > 0;
                      return (
                        <span
                          key={`hit-${slotIdx}-${hIdx}`}
                          style={{ left: `${l}%` }}
                          title={`${h.operatorName} ${h.label}: ${formatWan(
                            h.damage
                          )} @ ${(h.elapsedMs / 1000).toFixed(2)}s${
                            h.activeCoverages.length > 0
                              ? ` | 吃满: ${h.activeCoverages.join(", ")}`
                              : ""
                          }${
                            hasMissed
                              ? ` | 掉拐警告: ${h.missedCoverages.join(", ")}`
                              : ""
                          }`}
                          className={`absolute z-20 h-2 w-2 -translate-x-1/2 rotate-45 border ${
                            hasOnFieldRail ? "top-5" : "bottom-0.5"
                          } ${
                            hasMissed
                              ? "border-white bg-[#dc2626]"
                              : "border-[#181714] bg-[#f59e0b]"
                          }`}
                        />
                      );
                    })}

                    {cursorSec != null && (
                      <span
                        style={{
                          left: `${Math.min(100, (cursorSec / totalSec) * 100)}%`,
                        }}
                        className="pointer-events-none absolute inset-y-0 z-20 w-[1.5px] bg-[var(--accent)]"
                      />
                    )}
                  </div>
                </div>
              );
            })}

            {/* Rows 6+: Semantic High-Contrast Buff / Vulnerability / Pool Coverage Lanes */}
            {groupedBuffLanes.length > 0 && (
              <div className="divide-y divide-[var(--border-subtle)]/70 border-t border-[var(--border)]">
                {groupedBuffLanes.map(([label, spans]) => {
                  const sample = spans[0]!;
                  const accent = resolveBuffAccent(label, sample.element);
                  return (
                    <div
                      key={`buff-lane-${label}`}
                      className="flex items-stretch"
                    >
                      <div
                        title={label}
                        className="sticky left-0 z-30 flex h-5 w-22 shrink-0 items-center gap-1 border-r border-[var(--border)] bg-[var(--surface)] px-1.5 text-[10px] font-medium text-[var(--ink-secondary)] sm:w-32 sm:gap-1.5 sm:px-2"
                      >
                        <span
                          style={{ backgroundColor: accent.stroke }}
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                        />
                        <span className="truncate">{label}</span>
                      </div>
                      <div
                        onClick={(e) => handleRulerClick(e.clientX)}
                        className="relative h-5 flex-1 cursor-pointer overflow-hidden"
                      >
                        {renderGridAndWash()}
                        {spans.map((sp, sIdx) => {
                          const l = pctOfMs(sp.startElapsedMs);
                          const w = Math.max(
                            1.0,
                            pctOfMs(sp.endElapsedMs) - l
                          );
                          const wPx = (w / 100) * trackMinPx;
                          return (
                            <span
                              key={`bf-${label}-${sIdx}`}
                              style={{
                                left: `${l}%`,
                                width: `${w}%`,
                                borderColor: accent.stroke,
                                borderLeftWidth: "2.5px",
                                backgroundColor: accent.fill,
                              }}
                              title={`${sp.label} ${sp.valueLabel} (${(
                                sp.startElapsedMs / 1000
                              ).toFixed(2)}s - ${(
                                sp.endElapsedMs / 1000
                              ).toFixed(2)}s)`}
                              className="absolute top-0.5 bottom-0.5 flex items-center overflow-hidden rounded-[2px] border px-1 text-[9.5px] font-bold text-[var(--ink)]"
                            >
                              {wPx >= 34 && (
                                <span className="truncate tabular-nums">
                                  {sp.valueLabel || sp.label}
                                </span>
                              )}
                            </span>
                          );
                        })}
                        {cursorSec != null && (
                          <span
                            style={{
                              left: `${Math.min(100, (cursorSec / totalSec) * 100)}%`,
                            }}
                            className="pointer-events-none absolute inset-y-0 z-20 w-[1.5px] bg-[var(--accent)]"
                          />
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
