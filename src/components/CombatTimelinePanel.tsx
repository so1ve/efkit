import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronUp,
  Flame,
  Plus,
  RotateCcw,
  Sliders,
  Trash2,
  Zap,
} from "lucide-react";
import {
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  MICRO_TECH_ITEMS,
  resolveStepSkillIcon,
  TIMELINE_ACTION_LABELS,
  type CombatMicroTechConfig,
  type OperatorCombatLoadout,
  type RotationStepSpec,
  type TimelineActionKind,
} from "../lib/combat-data";
import {
  PHASE_LABELS,
  type DamageMultiplierBreakdown,
  type RotationPhase,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
} from "../lib/combat-simulator";
import type { AxisFilter } from "./CombatHorizontalTrack";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  SelectMenu,
  SlashDivider,
  SwitchToggle,
} from "./OperatorControls";

const PHASE_STYLES: Record<
  RotationPhase,
  { badge: string; border: string; short: string }
> = {
  charge: {
    badge: "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]",
    border: "border-l-[var(--cat-op)]",
    short: "蓄能",
  },
  ready: {
    badge: "bg-[var(--ok-bg)] text-[var(--ok)]",
    border: "border-l-[var(--ok)]",
    short: "满能",
  },
  setup: {
    badge: "bg-[var(--warn-bg)] text-[var(--warn)]",
    border: "border-l-[var(--warn)]",
    short: "铺垫",
  },
  burst: {
    badge: "bg-[var(--accent-bright)] text-[var(--accent-ink)]",
    border: "border-l-[var(--accent)]",
    short: "爆发",
  },
};

function actionKindBadge(kind: TimelineActionKind): {
  label: string;
  cls: string;
} {
  if (kind === "ultimate_skill" || kind === "ultimate_p2") {
    return {
      label: kind === "ultimate_p2" ? "二段终结" : "终结技",
      cls: "bg-[var(--accent-bright)] text-[var(--accent-ink)]",
    };
  }
  if (kind === "combo_skill") {
    return {
      label: "连携技",
      cls: "bg-[var(--ok-bg)] text-[var(--ok)]",
    };
  }
  if (kind === "battle_skill") {
    return {
      label: "战技",
      cls: "bg-[var(--cat-op)]/16 text-[var(--cat-op)]",
    };
  }
  if (kind === "plunging_attack" || kind === "finisher") {
    return {
      label: kind === "finisher" ? "处决" : "下落",
      cls: "bg-[var(--warn-bg)] text-[var(--warn)]",
    };
  }
  return {
    label: "重击",
    cls: "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]",
  };
}

function stripInterpunct(s: string): string {
  return s.replace(/\u00b7/g, " ");
}

function BreakdownCard({
  title,
  brk,
}: {
  title: string;
  brk: DamageMultiplierBreakdown;
}) {
  return (
    <div className="rounded border border-[var(--border)] bg-[var(--surface)] p-2.5 text-xs space-y-1.5">
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1.5">
        <span className="font-semibold text-[var(--ink)]">
          {title}：{stripInterpunct(brk.hitLabel)}
        </span>
        <span
          className="font-display-num text-sm font-bold"
          style={{ color: ELEMENT_COLORS[brk.element] }}
        >
          {Math.round(brk.expectedDamage).toLocaleString()} (
          {ELEMENT_LABELS[brk.element]})
        </span>
      </div>

      <div className="grid grid-cols-2 gap-x-3 gap-y-1 text-[11px] tabular-nums sm:grid-cols-4">
        <div>
          <span className="text-[var(--ink-muted)]">1 实战攻击 </span>
          <span className="font-semibold text-[var(--ink)]">
            {brk.runtimeAtk.toLocaleString()}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">2 倍率区 </span>
          <span className="font-semibold text-[var(--ink)]">
            {(brk.skillMultiplier * 100).toFixed(0)}%
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">3 暴击期望 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.critMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">4 增伤乘区 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.dmgBonusMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">5 增幅乘区 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.ampMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">6 脆弱易伤 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.vulnMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">7 失衡×防御 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.staggerMult.toFixed(2)} × {brk.defMult.toFixed(3)}
          </span>
        </div>
        <div>
          <span className="text-[var(--ink-muted)]">8 抗性乘区 </span>
          <span className="font-semibold text-[var(--ink)]">
            ×{brk.resMult.toFixed(3)} ({brk.baseRes}→{brk.effectiveRes})
          </span>
        </div>
      </div>

      {brk.isReaction && (
        <div className="text-[11px] tabular-nums text-[var(--ink-secondary)]">
          异常/法术爆发区：等级系数 ×{brk.levelCoeff.toFixed(3)}
          <SlashDivider />
          源石技艺系数 ×{brk.artsIntensityMult.toFixed(3)}
        </div>
      )}

      <div className="text-[11px] text-[var(--ink-muted)]">
        攻击公式：{brk.atkFormulaNote}
      </div>

      {(brk.dmgBonusSources.length > 0 ||
        brk.ampSources.length > 0 ||
        brk.vulnSources.length > 0 ||
        brk.resSources.length > 0) && (
        <div className="flex flex-wrap gap-1 pt-0.5">
          {brk.dmgBonusSources.map((s) => (
            <span
              key={`dmg-${s}`}
              className="rounded-xs bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)]"
            >
              {stripInterpunct(s)}
            </span>
          ))}
          {brk.ampSources.map((s) => (
            <span
              key={`amp-${s}`}
              className="rounded-xs bg-[var(--accent-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink)]"
            >
              {stripInterpunct(s)}
            </span>
          ))}
          {brk.vulnSources.map((s) => (
            <span
              key={`vul-${s}`}
              className="rounded-xs bg-[var(--warn-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--warn)]"
            >
              {stripInterpunct(s)}
            </span>
          ))}
          {brk.resSources.map((s) => (
            <span
              key={`res-${s}`}
              className="rounded-xs bg-[var(--ok-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ok)]"
            >
              {stripInterpunct(s)}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

export function CombatTimelinePanel({
  squad,
  simResult,
  axisFilter,
  selectedStepIndex,
  onSelectStep,
  autoTimeline,
  customTimeline,
  microTechs,
  microTechGainPct,
  onChangeMicroTechs,
  onChangeCustomTimeline,
}: {
  squad: readonly OperatorCombatLoadout[];
  simResult: SingleModeSimulationResult;
  axisFilter: AxisFilter;
  selectedStepIndex: number | null;
  onSelectStep: (idx: number | null) => void;
  autoTimeline: RotationStepSpec[];
  customTimeline: RotationStepSpec[] | null;
  microTechs: CombatMicroTechConfig;
  microTechGainPct: number;
  onChangeMicroTechs: (next: CombatMicroTechConfig) => void;
  onChangeCustomTimeline: (next: RotationStepSpec[] | null) => void;
}) {
  const [showMicroDrawer, setShowMicroDrawer] = useState(false);
  const [showInsertBar, setShowInsertBar] = useState(false);
  const rowRefs = useRef<Record<number, HTMLDivElement | null>>({});

  useEffect(() => {
    if (selectedStepIndex == null) return;
    const el = rowRefs.current[selectedStepIndex];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  }, [selectedStepIndex]);

  const squadNames = useMemo(
    () => squad.map((s) => s.operatorName).filter(Boolean),
    [squad]
  );

  const [insertOp, setInsertOp] = useState<string>(squadNames[0] ?? "提弗洛斯");
  const [insertKind, setInsertKind] =
    useState<TimelineActionKind>("battle_skill");

  const effectiveInsertOp = squadNames.includes(insertOp)
    ? insertOp
    : (squadNames[0] ?? "");

  const opSelectOptions = useMemo(
    () => squadNames.map((n) => ({ value: n, label: n })),
    [squadNames]
  );

  const actionSelectOptions = useMemo(
    () =>
      (Object.keys(TIMELINE_ACTION_LABELS) as TimelineActionKind[])
        .filter((k) => k !== "finisher")
        .map((k) => ({
          value: k,
          label: TIMELINE_ACTION_LABELS[k],
        })),
    []
  );

  const phaseCounts = useMemo(() => {
    const counts: Record<RotationPhase, number> = {
      charge: 0,
      ready: 0,
      setup: 0,
      burst: 0,
    };
    for (const s of simResult.steps) {
      counts[s.phase] += 1;
    }
    return counts;
  }, [simResult.steps]);

  const visibleSteps = useMemo(() => {
    if (axisFilter === "all") return simResult.steps;
    return simResult.steps.filter((s) => s.axis === axisFilter);
  }, [simResult.steps, axisFilter]);

  const isCustom = customTimeline !== null;

  const ensureEditableList = (): RotationStepSpec[] =>
    customTimeline ? [...customTimeline] : autoTimeline.map((x) => ({ ...x }));

  const handleMoveStep = (idx: number, dir: -1 | 1) => {
    const list = ensureEditableList();
    const targetIdx = idx + dir;
    if (targetIdx < 0 || targetIdx >= list.length) return;
    const tmp = list[idx];
    list[idx] = list[targetIdx];
    list[targetIdx] = tmp;
    onChangeCustomTimeline(list);
  };

  const handleDeleteStep = (idx: number) => {
    const list = ensureEditableList();
    list.splice(idx, 1);
    onChangeCustomTimeline(list.length > 0 ? list : null);
  };

  const handleInsertStep = () => {
    if (!effectiveInsertOp) return;
    const list = ensureEditableList();
    list.push({
      id: `user-${Date.now()}-${list.length}`,
      operatorName: effectiveInsertOp,
      kind: insertKind,
      ...(insertKind === "wait_sp" ? { waitSeconds: 1.5 } : {}),
    });
    onChangeCustomTimeline(list);
  };

  return (
    <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-sm font-bold text-[var(--ink)]">
            分步详细演示与乘区验算
          </h2>
          <span className="text-xs tabular-nums text-[var(--ink-muted)]">
            按轮次展示技力、四人能量%与附着状态（共 {visibleSteps.length} 步）
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => setShowMicroDrawer((v) => !v)}
            className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-medium transition-colors ${
              showMicroDrawer
                ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <Zap className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>细节手法开关 ({simResult.microTechCount})</span>
            {microTechGainPct > 0.2 && (
              <span className="font-semibold tabular-nums text-[var(--ok)]">
                +{microTechGainPct.toFixed(1)}%
              </span>
            )}
          </button>

          <button
            type="button"
            onClick={() => setShowInsertBar((v) => !v)}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>插入动作</span>
          </button>

          {!isCustom ? (
            <button
              type="button"
              onClick={() => onChangeCustomTimeline(ensureEditableList())}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Sliders className="h-3 w-3" />
              <span>手动改轴</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => onChangeCustomTimeline(null)}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--ok)]/40 bg-[var(--ok-bg)] px-2 text-xs font-semibold text-[var(--ok)] transition-colors hover:brightness-95"
            >
              <RotateCcw className="h-3 w-3" />
              <span>恢复自动排轴</span>
            </button>
          )}
        </div>
      </div>

      {/* 4-Phase Sub-stage Pills */}
      <div className="mt-2.5 flex flex-wrap items-center gap-1.5 text-[11px]">
        {(["charge", "ready", "setup", "burst"] as const).map((ph) => (
          <span
            key={ph}
            className={`inline-flex items-center gap-1 rounded px-2 py-0.5 font-semibold tabular-nums ${PHASE_STYLES[ph].badge}`}
          >
            <span>{PHASE_LABELS[ph]}</span>
            <span className="opacity-75">({phaseCounts[ph]})</span>
          </span>
        ))}
      </div>

      {/* Micro-Tech Toggles Drawer */}
      {showMicroDrawer && (
        <div
          data-tour="combat-microtech"
          className="mt-3 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2.5"
        >
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-xs">
            <span className="font-semibold text-[var(--ink)]">
              进阶细节手法自动穿插开关
            </span>
            <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
              已穿插 {simResult.microTechCount} 处
              {microTechGainPct > 0.1
                ? ` / 综合提伤 +${microTechGainPct.toFixed(1)}%`
                : ""}
            </span>
          </div>
          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {MICRO_TECH_ITEMS.map((item) => {
              const checked = microTechs[item.key];
              const inCurrentSquad = item.operatorHint
                .split("/")
                .some((h) => squadNames.includes(h.trim()));
              return (
                <div
                  key={item.key}
                  className={`flex items-start justify-between gap-2 rounded border p-2 text-xs transition-colors ${
                    inCurrentSquad
                      ? "border-[var(--border)] bg-[var(--surface)]"
                      : "border-[var(--border-subtle)] bg-[var(--surface)]/55 opacity-80"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="font-semibold text-[var(--ink)]">
                        {item.title}
                      </span>
                      {inCurrentSquad && (
                        <span className="shrink-0 rounded-xs bg-[var(--accent-bg)] px-1 py-0.5 text-[10px] font-semibold text-[var(--ink)]">
                          在队生效
                        </span>
                      )}
                    </div>
                    <p className="mt-0.5 text-[11px] leading-relaxed text-[var(--ink-muted)]">
                      {item.detail}
                    </p>
                  </div>
                  <SwitchToggle
                    checked={checked}
                    ariaLabel={item.title}
                    onChange={(next) =>
                      onChangeMicroTechs({
                        ...microTechs,
                        [item.key]: next,
                      })
                    }
                  />
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* Custom Step Insertion Composer */}
      {showInsertBar && (
        <div className="mt-3 flex flex-wrap items-center gap-2 rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-2">
          <SelectMenu
            value={effectiveInsertOp}
            options={opSelectOptions}
            ariaLabel="插入动作干员"
            className="w-28"
            onChange={setInsertOp}
          />
          <SelectMenu
            value={insertKind}
            options={actionSelectOptions}
            ariaLabel="插入动作类型"
            className="min-w-[210px] flex-1"
            onChange={setInsertKind}
          />
          <button
            type="button"
            onClick={handleInsertStep}
            className="inline-flex h-7 items-center gap-1 rounded bg-[var(--accent-bright)] px-3 text-xs font-bold text-[var(--accent-ink)] transition-all hover:brightness-95"
          >
            <Plus className="h-3.5 w-3.5" />
            追加到轴尾
          </button>
        </div>
      )}

      {/* Vertical Step-by-Step Walkthrough grouped by Multi-Round Charge Cycles & Burst Axis */}
      <div className="mt-3 space-y-1.5">
        {visibleSteps.map((step: SimulatedTimelineStep, listPos) => {
          const prevStep = listPos > 0 ? visibleSteps[listPos - 1] : null;
          const showSectionHeader =
            !prevStep || prevStep.roundKey !== step.roundKey;
          const roundSummary = showSectionHeader
            ? simResult.rounds.find((r) => r.roundKey === step.roundKey)
            : undefined;
          const isOpen = selectedStepIndex === step.index;
          const phStyle = PHASE_STYLES[step.phase];
          const kindMeta = actionKindBadge(step.kind);
          const spBars = Math.min(100, Math.max(0, (step.spAfter / 300) * 100));

          return (
            <div key={`${step.specId}-${step.index}`} className="space-y-1.5">
              {showSectionHeader && (
                <div
                  className={`mt-2 flex flex-wrap items-center justify-between gap-2 rounded border px-3 py-1.5 text-xs font-bold ${
                    step.axis === "burst"
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                      : "border-[var(--cat-op)]/45 bg-[var(--cat-op)]/10 text-[var(--ink)]"
                  }`}
                >
                  <span className="inline-flex items-center gap-1.5">
                    {step.axis === "burst" ? (
                      <Flame className="h-3.5 w-3.5 text-[var(--accent)]" />
                    ) : (
                      <Zap className="h-3.5 w-3.5 text-[var(--cat-op)]" />
                    )}
                    <span>{step.roundLabel}</span>
                  </span>
                  <span className="font-normal tabular-nums text-[var(--ink-secondary)]">
                    {roundSummary ? (
                      <>
                        {roundSummary.startTime.toFixed(1)}s–
                        {roundSummary.endTime.toFixed(1)}s（
                        {roundSummary.stepCount}步 / 本轮{" "}
                        {formatWan(roundSummary.totalDamage)}）
                      </>
                    ) : step.axis === "burst" ? (
                      `窗口 ${simResult.burstAxis.durationSeconds.toFixed(1)}s`
                    ) : (
                      `耗时 ${simResult.chargeAxis.durationSeconds.toFixed(1)}s`
                    )}
                  </span>
                </div>
              )}

              <div
                ref={(el) => {
                  rowRefs.current[step.index] = el;
                }}
                className={`rounded border border-l-4 ${phStyle.border} transition-colors ${
                  isOpen
                    ? "border-[var(--ink)] bg-[var(--surface)] shadow-xs"
                    : "border-[var(--border)] bg-[var(--surface-raised)] hover:border-[var(--border-strong)]"
                }`}
              >
                <div
                  role="button"
                  tabIndex={0}
                  onClick={() => onSelectStep(isOpen ? null : step.index)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onSelectStep(isOpen ? null : step.index);
                    }
                  }}
                  className="flex flex-wrap items-center justify-between gap-2 px-2.5 py-2 cursor-pointer"
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <span className="w-14 shrink-0 font-display-num text-xs font-semibold tabular-nums text-[var(--ink-muted)]">
                      #{step.index + 1} {step.timeStart.toFixed(1)}s
                    </span>
                    <OperatorAvatar name={step.operatorName} size="sm" />
                    <span className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-[#383631]">
                      <img
                        src={resolveStepSkillIcon(
                          step.operatorName,
                          step.kind,
                          step.actionLabel
                        )}
                        alt=""
                        loading="lazy"
                        className="h-4 w-4 object-contain"
                      />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-bold text-[var(--ink)]">
                          {step.operatorName}
                        </span>
                        <span
                          className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold ${kindMeta.cls}`}
                        >
                          {kindMeta.label}
                        </span>
                        <span className="truncate text-xs font-medium text-[var(--ink-secondary)]">
                          {stripInterpunct(step.actionLabel)}
                        </span>
                        {step.warning && (
                          <span className="shrink-0 rounded-xs bg-[var(--danger-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--danger)]">
                            {step.warning}
                          </span>
                        )}
                      </div>

                      {/* Merged Telemetry Row: SP Bar + All 4 Operators' 0.1%-accurate Ult% + Enemy/Stack Badges */}
                      <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[10px] tabular-nums text-[var(--ink-muted)]">
                        <span className="inline-flex items-center gap-1">
                          <span>技力 {step.spAfter}/300</span>
                          <span className="inline-block h-1.5 w-11 overflow-hidden rounded-full bg-[var(--border)]">
                            <span
                              className="block h-full bg-[var(--accent-bright)]"
                              style={{ width: `${spBars}%` }}
                            />
                          </span>
                          <span>({step.spDeltaNote})</span>
                        </span>

                        <span className="inline-flex flex-wrap items-center gap-1">
                          {squadNames.map((nm) => {
                            const pctVal = step.ultPctAfter[nm] ?? 0;
                            const full = pctVal >= 100;
                            return (
                              <span
                                key={nm}
                                className={`rounded-xs px-1 ${
                                  full
                                    ? "bg-[var(--ok-bg)] font-semibold text-[var(--ok)]"
                                    : "bg-[var(--surface-subtle)]"
                                }`}
                              >
                                {nm.slice(0, 1)}
                                {full ? "100%" : `${pctVal.toFixed(1)}%`}
                              </span>
                            );
                          })}
                        </span>

                        {step.enemyBadges.slice(0, 4).map((b) => (
                          <span
                            key={b}
                            className="rounded-xs border border-[var(--border-subtle)] bg-[var(--surface)] px-1 text-[10px] text-[var(--ink-secondary)]"
                          >
                            {stripInterpunct(b)}
                          </span>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    <div className="text-right tabular-nums">
                      <div className="font-display-num text-sm font-bold text-[var(--ink)]">
                        {step.totalDamage > 0
                          ? formatWan(step.totalDamage)
                          : "功能步"}
                      </div>
                      {step.reactionDamage > 0 && (
                        <div className="text-[10px] text-[var(--ok)]">
                          含反应 {formatWan(step.reactionDamage)}
                        </div>
                      )}
                      {step.creditedFollowUpOperator &&
                        (step.creditedFollowUpDamage ?? 0) > 0 && (
                          <div className="text-[10px] text-[var(--cat-op)]">
                            含{step.creditedFollowUpOperator}{" "}
                            {formatWan(step.creditedFollowUpDamage ?? 0)}
                          </div>
                        )}
                    </div>

                    {isCustom && (
                      <div
                        className="flex items-center gap-0.5"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          type="button"
                          aria-label="上移此步骤"
                          disabled={step.index === 0}
                          onClick={() => handleMoveStep(step.index, -1)}
                          className="flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)] disabled:opacity-30"
                        >
                          <ArrowUp className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          aria-label="下移此步骤"
                          disabled={step.index === simResult.steps.length - 1}
                          onClick={() => handleMoveStep(step.index, 1)}
                          className="flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)] disabled:opacity-30"
                        >
                          <ArrowDown className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          aria-label="删除此步骤"
                          onClick={() => handleDeleteStep(step.index)}
                          className="flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--danger)]"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      </div>
                    )}

                    {isOpen ? (
                      <ChevronUp className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                    ) : (
                      <ChevronDown className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                    )}
                  </div>
                </div>

                {isOpen && (
                  <div className="space-y-2 border-t border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 p-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--ink-muted)]">
                      <span>
                        所属轮次：{step.roundLabel}
                        <SlashDivider />
                        触发判定：{stripInterpunct(step.triggerSource)}
                        <SlashDivider />
                        时段：{step.timeStart.toFixed(2)}s →{" "}
                        {step.timeEnd.toFixed(2)}s
                      </span>
                      <span>
                        累计总伤：{Math.round(step.cumulativeDamage).toLocaleString()}
                      </span>
                    </div>
                    {step.primaryBreakdown && (
                      <BreakdownCard
                        title="技能直伤 8大乘区"
                        brk={step.primaryBreakdown}
                      />
                    )}
                    {step.reactionBreakdown && (
                      <BreakdownCard
                        title="法术爆发/异常反应乘区"
                        brk={step.reactionBreakdown}
                      />
                    )}
                    {!step.primaryBreakdown && !step.reactionBreakdown && (
                      <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface)] px-3 py-2 text-xs text-[var(--ink-muted)]">
                        该步骤为增益/拾取/姿态切换或自然回转功能步，不直接产生伤害结算。
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
