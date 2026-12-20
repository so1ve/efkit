import { useMemo, useRef } from "react";
import {
  ELEMENT_COLORS,
  type SlotLoadoutState,
  type TierSolutionReport,
} from "../lib/combat";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan } from "./OperatorControls";

function actionBarColor(action: string, isOffField: boolean): string {
  if (action === "ultimate" || action === "ultimate_p2") {
    return "border-[#e6be20] bg-[#2a2515] text-[#fae06b]";
  }
  if (action === "combo") {
    return "border-[#2fb880] bg-[#163026] text-[#86efac]";
  }
  if (action === "plunge" || action === "pickup") {
    return "border-[#d97736] bg-[#301e14] text-[#fdba74]";
  }
  return isOffField
    ? "border-[#4b83bd] bg-[#182636] text-[#bfdbfe]"
    : "border-[#3c6ea3] bg-[#1d2b3a] text-[#93c5fd]";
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
  const trackAreaRef = useRef<HTMLDivElement>(null);
  const ml = solution.multiLane;
  const totalMs = Math.max(1000, ml.totalElapsedMs);
  const totalSec = totalMs / 1000;

  const tickMarks = useMemo(() => {
    const stepSec = totalSec <= 20 ? 2 : totalSec <= 50 ? 5 : 10;
    const list: number[] = [];
    for (let s = 0; s <= totalSec + 0.01; s += stepSec) {
      list.push(s);
    }
    return list;
  }, [totalSec]);

  const pctOfMs = (ms: number) =>
    Math.max(0, Math.min(100, (ms / totalMs) * 100));

  const selectedCue =
    selectedProgramIndex != null
      ? solution.cues.find((c) => c.programIndex === selectedProgramIndex)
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

  // Deduplicate/group buff coverage spans by label (up to 6 most relevant team buffs/debuffs)
  const groupedBuffLanes = useMemo(() => {
    const byLabel = new Map<
      string,
      Array<(typeof ml.buffSpans)[number]>
    >();
    for (const sp of ml.buffSpans) {
      if (sp.endElapsedMs <= sp.startElapsedMs + 80) continue;
      const key = sp.label;
      const arr = byLabel.get(key);
      if (arr) arr.push(sp);
      else byLabel.set(key, [sp]);
    }
    return [...byLabel.entries()].slice(0, 7);
  }, [ml.buffSpans]);

  return (
    <div
      data-testid="combat-multilane-timeline"
      className="mt-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/55 p-2.5"
    >
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-[11px]">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-bold text-[var(--ink)]">
            多轨并发真实时间刻度图
          </span>
          <span className="text-[var(--ink-muted)]">
            现实总长 {(ml.totalElapsedMs / 1000).toFixed(1)}s / 游戏内战斗表{" "}
            {(ml.totalCombatMs / 1000).toFixed(1)}s
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2.5 text-[10px] text-[var(--ink-muted)]">
          <span className="inline-flex items-center gap-1">
            <span className="h-2.5 w-2.5 rounded-xs border border-[#e6be20]/70 bg-[#e6be20]/20" />
            <span>大招特写时停</span>
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2.5 w-2.5 rounded-xs border border-[#4b83bd] bg-[#182636]" />
            <span>后台脱手并发</span>
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rotate-45 bg-[var(--accent-bright)]" />
            <span>出伤命中帧</span>
          </span>
        </div>
      </div>

      <div className="overflow-x-auto">
        <div className="min-w-[880px]">
          {/* Header Time Ruler */}
          <div className="flex items-center">
            <div className="w-24 shrink-0 pr-2 text-right text-[10px] font-semibold text-[var(--ink-muted)]">
              现实时间轴
            </div>
            <div
              ref={trackAreaRef}
              onClick={(e) => handleRulerClick(e.clientX)}
              title="点击任意时间位置同步实机画面与状态"
              className="relative h-5 flex-1 cursor-pointer select-none border-b border-[var(--border)]"
            >
              {tickMarks.map((s) => {
                const left = Math.min(100, (s / totalSec) * 100);
                return (
                  <span
                    key={`tick-${s}`}
                    style={{ left: `${left}%` }}
                    className="pointer-events-none absolute bottom-0 -translate-x-1/2 font-display-num text-[10px] tabular-nums text-[var(--ink-muted)]"
                  >
                    {s.toFixed(0)}s
                  </span>
                );
              })}
            </div>
          </div>

          {/* 4 Concurrent Operator Action Lanes (01..04) */}
          <div className="divide-y divide-[var(--border-subtle)]">
            {squad.map((slot, slotIdx) => {
              const opSpans = ml.actorSpans.filter((a) => a.slot === slotIdx);
              const opHits = ml.hits.filter(
                (h) => h.slot === slotIdx && (h.isAnchorHit || h.damage > 0)
              );
              const isController = slotIdx === solution.mainControlSlot;

              return (
                <div
                  key={`lane-op-${slotIdx}`}
                  className="flex items-center py-1"
                >
                  <div className="flex w-24 shrink-0 items-center justify-end gap-1 pr-2">
                    <OperatorAvatar name={slot.operatorName} size="xs" />
                    <span className="truncate text-[11px] font-bold text-[var(--ink)]">
                      {slot.operatorName}
                    </span>
                    {isController && (
                      <span className="rounded bg-[var(--accent-bg)] px-1 text-[9px] font-bold text-[var(--ink)]">
                        主
                      </span>
                    )}
                  </div>

                  <div
                    onClick={(e) => handleRulerClick(e.clientX)}
                    className="relative h-7 flex-1 cursor-pointer rounded-xs bg-[var(--surface)]/85"
                  >
                    {/* Shaded Ultimate Cinematic Stop Bands */}
                    {ml.cinematicSpans.map((cin, cIdx) => {
                      const l = pctOfMs(cin.startElapsedMs);
                      const w = Math.max(
                        0.4,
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
                          className="pointer-events-none absolute inset-y-0 bg-[#e6be20]/14"
                        />
                      );
                    })}

                    {/* Action Spans */}
                    {opSpans.map((sp, aIdx) => {
                      const l = pctOfMs(sp.startElapsedMs);
                      const w = Math.max(
                        1.1,
                        pctOfMs(sp.endElapsedMs) - l
                      );
                      const isSel =
                        sp.programIndex != null &&
                        sp.programIndex === selectedProgramIndex;
                      return (
                        <button
                          key={`act-${slotIdx}-${aIdx}`}
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            if (sp.programIndex != null) {
                              onSelectProgramIndex(sp.programIndex);
                            }
                          }}
                          style={{ left: `${l}%`, width: `${w}%` }}
                          title={`${
                            sp.pressNumber ? `#${sp.pressNumber} ` : ""
                          }${sp.operatorName} ${sp.label}${
                            sp.isOffField ? " [后台脱手]" : ""
                          } (${(sp.startElapsedMs / 1000).toFixed(2)}s - ${(
                            sp.endElapsedMs / 1000
                          ).toFixed(2)}s)`}
                          className={`absolute top-1 bottom-1 flex items-center overflow-hidden rounded-xs border ${
                            w >= 7.5
                              ? "px-1"
                              : w >= 3.2
                                ? "justify-center px-0.5"
                                : "px-0"
                          } text-[10px] font-bold whitespace-nowrap transition-shadow ${actionBarColor(
                            sp.action,
                            sp.isOffField
                          )} ${
                            isSel
                              ? "z-10 ring-2 ring-[var(--accent-bright)]"
                              : ""
                          }`}
                        >
                          {w >= 7.5 ? (
                            <span className="truncate">
                              {sp.pressNumber ? `#${sp.pressNumber} ` : ""}
                              {sp.label}
                            </span>
                          ) : w >= 3.2 ? (
                            <span className="truncate">
                              {sp.pressNumber ? `#${sp.pressNumber}` : ""}
                            </span>
                          ) : null}
                        </button>
                      );
                    })}

                    {/* Multi-Hit Tick Diamonds */}
                    {opHits.map((h, hIdx) => {
                      if (!h.isAnchorHit && h.damage < solution.totalDamage * 0.015) {
                        return null;
                      }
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
                          className={`absolute bottom-0.5 z-20 h-2 w-2 -translate-x-1/2 rotate-45 border ${
                            hasMissed
                              ? "border-white bg-[var(--danger)]"
                              : h.isAnchorHit
                                ? "border-[#141413] bg-[var(--accent-bright)]"
                                : "border-[#141413]/70 bg-white/85"
                          }`}
                        />
                      );
                    })}

                    {cursorSec != null && (
                      <span
                        style={{
                          left: `${Math.min(100, (cursorSec / totalSec) * 100)}%`,
                        }}
                        className="pointer-events-none absolute inset-y-0 z-30 w-[1.5px] bg-[var(--accent-bright)]"
                      />
                    )}
                  </div>
                </div>
              );
            })}

            {/* Continuous Controller Normal-Attack Chain Bottom Lane */}
            <div className="flex items-center py-1">
              <div className="w-24 shrink-0 pr-2 text-right text-[10px] font-bold text-[var(--ink-secondary)]">
                主控平A底轨
              </div>
              <div
                onClick={(e) => handleRulerClick(e.clientX)}
                className="relative h-5 flex-1 cursor-pointer rounded-xs bg-[var(--surface)]/85"
              >
                {ml.controllerChains.map((ch, idx) => {
                  const l = pctOfMs(ch.startElapsedMs);
                  const w = Math.max(0.5, pctOfMs(ch.endElapsedMs) - l);
                  return (
                    <span
                      key={`ch-${idx}`}
                      style={{ left: `${l}%`, width: `${w}%` }}
                      title={`${ch.operatorName} ${
                        ch.isFinalStrike
                          ? `第${Math.max(1, ch.stageIndex)}段 重击`
                          : `普攻 A${Math.max(1, ch.stageIndex)}`
                      } (${(ch.startElapsedMs / 1000).toFixed(2)}s - ${(
                        ch.endElapsedMs / 1000
                      ).toFixed(2)}s)`}
                      className={`absolute top-0.5 bottom-0.5 flex items-center justify-center overflow-hidden rounded-[2px] border text-[9px] font-display-num font-bold ${
                        ch.isFinalStrike
                          ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                          : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)]"
                      }`}
                    >
                      {w >= 1.6
                        ? ch.isFinalStrike
                          ? "重"
                          : `A${Math.max(1, ch.stageIndex)}`
                        : ""}
                    </span>
                  );
                })}
                {cursorSec != null && (
                  <span
                    style={{
                      left: `${Math.min(100, (cursorSec / totalSec) * 100)}%`,
                    }}
                    className="pointer-events-none absolute inset-y-0 z-30 w-[1.5px] bg-[var(--accent-bright)]"
                  />
                )}
              </div>
            </div>

            {/* Key Buff / Vulnerability / Ink Pool Coverage Bars */}
            {groupedBuffLanes.length > 0 && (
              <div className="pt-1">
                {groupedBuffLanes.map(([label, spans]) => {
                  const sample = spans[0];
                  const elemColor =
                    sample.element && sample.element !== "Physical"
                      ? ELEMENT_COLORS[sample.element]
                      : "var(--cat-op)";
                  return (
                    <div
                      key={`buff-lane-${label}`}
                      className="flex items-center py-0.5"
                    >
                      <div className="w-24 shrink-0 truncate pr-2 text-right text-[10px] font-medium text-[var(--ink-muted)]">
                        {label}
                      </div>
                      <div
                        onClick={(e) => handleRulerClick(e.clientX)}
                        className="relative h-4 flex-1 cursor-pointer rounded-xs bg-[var(--surface)]/65"
                      >
                        {spans.map((sp, sIdx) => {
                          const l = pctOfMs(sp.startElapsedMs);
                          const w = Math.max(
                            0.8,
                            pctOfMs(sp.endElapsedMs) - l
                          );
                          return (
                            <span
                              key={`bf-${label}-${sIdx}`}
                              style={{
                                left: `${l}%`,
                                width: `${w}%`,
                                borderColor: elemColor,
                              }}
                              title={`${sp.label} ${sp.valueLabel} (${(
                                sp.startElapsedMs / 1000
                              ).toFixed(2)}s - ${(
                                sp.endElapsedMs / 1000
                              ).toFixed(2)}s)`}
                              className="absolute top-0.5 bottom-0.5 flex items-center overflow-hidden rounded-[2px] border bg-[var(--surface-subtle)] px-1 text-[9px] font-semibold text-[var(--ink)]"
                            >
                              {w >= 4 && (
                                <span className="truncate">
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
                            className="pointer-events-none absolute inset-y-0 z-30 w-[1.5px] bg-[var(--accent-bright)]"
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
