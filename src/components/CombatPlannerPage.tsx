import { useMemo, useState } from "react";
import { Loader2, RefreshCw, RotateCcw, Sliders, Sparkles, Zap } from "lucide-react";
import {
  analyzeSquadSynergy,
  COMBAT_CATALOG,
  COMBAT_SQUAD_PRESETS,
  createOperatorLoadout,
  isFixedUtilityOperator,
  recommendGearForRole,
  recommendRoleForOperator,
  resolveMainControlOp,
  weaponRefineFromRanks,
  type CombatPlannerState,
  type CombatRole,
  type OperatorCombatLoadout,
  type StartMode,
  type SynergySimulationSnapshot,
} from "../lib/combat-data";
import { evaluateCombatSquad } from "../lib/combat-simulator";
import { prepareWorkingSquadForTier } from "../lib/combat-wasm-bridge";
import { useCombatWorker } from "../lib/use-combat-worker";
import type { MutationMeta } from "../lib/history";
import type { OperatorProfileEntry } from "../lib/profile";
import { CombatAnalyticsPanel } from "./CombatAnalyticsPanel";
import {
  CombatHorizontalTrack,
  type AxisFilter,
} from "./CombatHorizontalTrack";
import {
  CombatFineTuneDrawer,
  CombatSquadCard,
} from "./CombatSquadCard";
import { CombatTimelinePanel } from "./CombatTimelinePanel";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  SegmentedControl,
  SlashDivider,
} from "./OperatorControls";

const START_MODE_OPTIONS: readonly { value: StartMode; label: string }[] = [
  { value: "cold", label: "冷启动 (多轮充能 → 爆发)" },
  { value: "hot", label: "热启动 (满能直入爆发)" },
];

const CHARGE_ROUNDS_OPTIONS: readonly {
  value: 0 | 1 | 2 | 3;
  label: string;
}[] = [
  { value: 0, label: "自动轮数" },
  { value: 1, label: "1轮" },
  { value: 2, label: "2轮" },
  { value: 3, label: "3轮" },
];

const HORIZON_OPTIONS: readonly { value: number; label: string }[] = [
  { value: 0, label: "单轮完整轴" },
  { value: 24, label: "24s 固定窗" },
  { value: 45, label: "45s 长线" },
];

function stripInterpunct(s: string): string {
  return s.replace(/\u00b7/g, " ");
}

export function CombatPlannerPage({
  state,
  roster,
  onChangeState,
}: {
  state: CombatPlannerState;
  roster: Record<string, OperatorProfileEntry>;
  onChangeState: (
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    meta?: MutationMeta
  ) => void;
}) {
  const [axisFilter, setAxisFilter] = useState<AxisFilter>("all");
  const [selectedStepIndex, setSelectedStepIndex] = useState<number | null>(
    null
  );
  const [fineTuneSlot, setFineTuneSlot] = useState<number | null>(null);
  const [pendingPresetId, setPendingPresetId] = useState<string | null>(null);
  const [pendingTier, setPendingTier] = useState<"0+1" | "5+6" | null>(null);
  const { solvingMode, lastStats, workerError, dispatchCombatSolve } =
    useCombatWorker();

  const isBeamSearched = useMemo(
    () =>
      Boolean(
        state.customTimeline &&
          state.customTimeline.length > 0 &&
          state.customTimeline.every((s) => s.id.startsWith("rust-"))
      ),
    [state.customTimeline]
  );

  const evaluation = useMemo(() => evaluateCombatSquad(state), [state]);
  const { primary } = evaluation;
  const activeMainControlOp = useMemo(
    () => resolveMainControlOp(state.squad, state.mainControlOp),
    [state.squad, state.mainControlOp]
  );

  const synergy = useMemo(() => {
    const comboCastsByOp: Record<string, number> = {};
    let attackCastsTotal = 0;
    let skillCastsTotal = 0;
    for (const c of primary.byOperator) {
      comboCastsByOp[c.operatorName] = c.casts.combo;
      attackCastsTotal += c.casts.attack;
      skillCastsTotal += c.casts.battle + c.casts.combo + c.casts.ult;
    }
    const snap: SynergySimulationSnapshot = {
      durationSeconds: primary.durationSeconds,
      spConsumedTotal: primary.spConsumedTotal,
      spRecoveredTotal: primary.spRecoveredTotal,
      attackCastsTotal,
      skillCastsTotal,
      comboCastsByOp,
      ultReadyTimeByOp: primary.ultReadyTimeByOp,
    };
    return analyzeSquadSynergy(state.squad, activeMainControlOp, snap);
  }, [state.squad, activeMainControlOp, primary]);
  const squadNames = useMemo(
    () => state.squad.map((s) => s.operatorName),
    [state.squad]
  );
  const burstHpCutPct =
    primary.enemyMaxHp > 0
      ? (primary.burstAxis.totalDamage / primary.enemyMaxHp) * 100
      : 0;

  const handleSelectPreset = (presetId: string) => {
    const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    setSelectedStepIndex(null);
    setAxisFilter("all");
    setPendingPresetId(preset.id);
    setPendingTier(null);

    const keep56 = state.squad.every(
      (s) =>
        (s.potential ?? 0) === 5 && weaponRefineFromRanks(s.weaponRanks) === 6
    );
    const keep01Maxed =
      !keep56 &&
      state.squad.every(
        (s) =>
          s.level === 90 &&
          s.weaponLevel === 90 &&
          s.skillLevels.every((lv) => lv === 12) &&
          (s.potential ?? 0) === 0 &&
          weaponRefineFromRanks(s.weaponRanks) === 1
      );
    const tier = keep56
      ? ("5+6" as const)
      : keep01Maxed
        ? ("0+1" as const)
        : undefined;
    const initialSquad = prepareWorkingSquadForTier(
      preset.buildSquad(roster),
      tier
    );
    const draft: CombatPlannerState = {
      ...state,
      presetId: preset.id,
      mainControlOp: preset.mainControlOp,
      squad: initialSquad,
      customTimeline: null,
    };

    // Single atomic commit when Worker finishes (~15ms) so KPI numbers & gear cards never flash an intermediate un-tuned frame
    dispatchCombatSolve(
      draft,
      { mode: "optimize_gear", presetTier: tier },
      ({ squad: tunedSquad }) => {
        setPendingPresetId(null);
        onChangeState(
          (prev) => ({
            ...prev,
            presetId: preset.id,
            mainControlOp: preset.mainControlOp,
            squad: tunedSquad,
            customTimeline: null,
          }),
          {
            label: `切换配队预设「${preset.name}」`,
            undoNotice: `已加载预设配队「${preset.name}」并按充能阈值调配最大输出装备`,
          }
        );
      },
      () => {
        setPendingPresetId(null);
        onChangeState(() => draft, {
          label: `切换配队预设「${preset.name}」`,
        });
      }
    );
  };

  const handleSyncFromRoster = () => {
    onChangeState(
      (prev) => ({
        ...prev,
        squad: prev.squad.map((slot) => {
          const entry = roster[slot.operatorName];
          if (!entry?.owned) return slot;
          const rec = recommendGearForRole(slot.operatorName, slot.role);
          const opMeta = COMBAT_CATALOG.operators[slot.operatorName];
          const keepUtilityOrSpecialWpn =
            (slot.operatorName === "小刻" && slot.role === "sub_dps") ||
            (slot.operatorName === "诀" && slot.role === "support") ||
            (isFixedUtilityOperator(slot.operatorName) &&
              rec.weaponId !==
                (opMeta?.recommendedWeapons[0] ?? opMeta?.defaultWeaponId));
          const entryWpn = COMBAT_CATALOG.weapons[entry.weaponId];
          return {
            ...slot,
            elite: entry.elite,
            level: entry.level,
            skillLevels: [...entry.skills],
            weaponId:
              !keepUtilityOrSpecialWpn && entryWpn && entryWpn.rarity >= 5
                ? entry.weaponId
                : slot.weaponId,
            weaponLevel: Math.max(80, entry.weaponLevel),
          };
        }) as CombatPlannerState["squad"],
      }),
      {
        label: "从干员名册同步练度",
        undoNotice: "已将编队干员的等级、技能与武器等级同步为干员名册当前状态",
      }
    );
  };

  const activeTierTag = useMemo(() => {
    const all01 = state.squad.every(
      (s) => (s.potential ?? 0) === 0 && weaponRefineFromRanks(s.weaponRanks) === 1
    );
    if (all01) return "0+1";
    const all56 = state.squad.every(
      (s) => (s.potential ?? 0) === 5 && weaponRefineFromRanks(s.weaponRanks) === 6
    );
    if (all56) return "5+6";
    return "custom";
  }, [state.squad]);

  const handleApplyTierAndOptimizeGear = (presetTier?: "0+1" | "5+6") => {
    setSelectedStepIndex(null);
    setPendingPresetId(null);
    setPendingTier(presetTier ?? null);
    const preparedSquad = prepareWorkingSquadForTier(state.squad, presetTier);
    const draft: CombatPlannerState = {
      ...state,
      squad: preparedSquad,
      customTimeline: null,
    };
    const label = presetTier
      ? `切换为全队 ${presetTier} 并按充能阈值调配最大输出装`
      : "按当前潜能卡充能阈值调配最大输出装";
    const undoNotice = presetTier
      ? `已将全队设为 ${presetTier}，并按 0.1% 充能阈值自动匹配最大输出装备`
      : "已按各干员当前潜能与精炼阶数，自动匹配卡充能阈值最大输出装备";

    // Single atomic commit when Worker finishes (~15ms) so KPI numbers never jump twice
    dispatchCombatSolve(
      draft,
      { mode: "optimize_gear", presetTier },
      ({ squad: tunedSquad }) => {
        setPendingTier(null);
        onChangeState(
          (prev) => ({
            ...prev,
            squad: tunedSquad,
            customTimeline: null,
          }),
          { label, undoNotice }
        );
      },
      () => {
        setPendingTier(null);
        if (presetTier) {
          onChangeState(() => draft, { label });
        }
      }
    );
  };

  const handleRunBeamSearchRotation = () => {
    setSelectedStepIndex(null);
    dispatchCombatSolve(
      state,
      { mode: "beam_search_rotation", beamWidth: 64 },
      ({ timeline, stats }) => {
        if (!timeline || timeline.length === 0) return;
        onChangeState(
          (prev) => ({
            ...prev,
            customTimeline: timeline,
          }),
          {
            label: "运行全局束搜索排轴优化",
            undoNotice: `已完成全局束搜索排轴（探索 ${stats.nodesVisited} 节点 / 耗时 ${stats.wasmElapsedMs.toFixed(1)}ms）`,
          }
        );
      }
    );
  };

  const handleResetStandardRotation = () => {
    setSelectedStepIndex(null);
    onChangeState(
      (prev) => ({
        ...prev,
        customTimeline: null,
      }),
      {
        label: "恢复标准循环排轴",
        undoNotice: "已切回标准循环排轴",
      }
    );
  };

  const handleChangeSlot = (idx: number, nextSlot: OperatorCombatLoadout) => {
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        nextSquad[idx] = nextSlot;
        return { ...prev, presetId: "custom", squad: nextSquad };
      },
      {
        label: `调整「${nextSlot.operatorName}」战斗配装`,
        coalesceKey: `combat-slot-${idx}`,
      }
    );
  };

  const handleSelectOperatorInSlot = (idx: number, nextOpName: string) => {
    setSelectedStepIndex(null);
    onChangeState(
      (prev) => {
        const prevOpName = prev.squad[idx]?.operatorName;
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const otherSlotsHaveMainDps = prev.squad.some(
          (s, i) => i !== idx && s.role === "main_dps"
        );
        // 诀除了自己当主C的队伍（01号位且队内无其他核心主C），一律默认使用「阵诀 意」辅助；其他辅助放入01号位也保留其原生辅助定位!
        let nextRole: CombatRole = recommendRoleForOperator(nextOpName);
        if (nextOpName === "诀" && idx === 0 && !otherSlotsHaveMainDps) {
          nextRole = "main_dps";
        }
        nextSquad[idx] = createOperatorLoadout(
          nextOpName,
          roster[nextOpName],
          nextRole
        );
        const preferredCtrl =
          prev.mainControlOp === prevOpName
            ? nextRole === "main_dps"
              ? nextOpName
              : undefined
            : prev.mainControlOp;
        return {
          ...prev,
          presetId: "custom",
          mainControlOp: resolveMainControlOp(nextSquad, preferredCtrl),
          squad: nextSquad,
          customTimeline: null,
        };
      },
      {
        label: `将 0${idx + 1} 号位切换为「${nextOpName}」`,
      }
    );
  };

  const handleSetMainControl = (operatorName: string) => {
    setSelectedStepIndex(null);
    onChangeState(
      (prev) => ({
        ...prev,
        mainControlOp: operatorName,
        customTimeline: null,
      }),
      {
        label: `将实战主控切换为「${operatorName}」`,
        undoNotice: `已将实战主控设为「${operatorName}」（编队 01 号位保持不变）`,
      }
    );
  };

  const handleMoveSlot = (idx: number, delta: -1 | 1) => {
    const targetIdx = idx + delta;
    if (targetIdx < 0 || targetIdx > 3) return;
    setSelectedStepIndex(null);
    setFineTuneSlot((prev) =>
      prev === idx ? targetIdx : prev === targetIdx ? idx : prev
    );
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const tmp = nextSquad[idx];
        nextSquad[idx] = nextSquad[targetIdx];
        nextSquad[targetIdx] = tmp;
        return {
          ...prev,
          presetId: "custom",
          squad: nextSquad,
          customTimeline: null,
        };
      },
      {
        label: `调整「${state.squad[idx]?.operatorName}」编队站位至 0${targetIdx + 1} 号位`,
      }
    );
  };

  const displayedPresetId =
    solvingMode !== null && pendingPresetId ? pendingPresetId : state.presetId;
  const displayedTierTag =
    solvingMode !== null && pendingTier ? pendingTier : activeTierTag;

  return (
    <div className="space-y-4">
      {/* Top Preset & Simulation Condition Toolbar */}
      <section
        data-tour="combat-presets"
        className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3 sm:p-3.5"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {COMBAT_SQUAD_PRESETS.map((preset) => {
              const active = displayedPresetId === preset.id;
              const previewOps = preset.buildSquad();
              return (
                <button
                  key={preset.id}
                  type="button"
                  title={stripInterpunct(preset.description)}
                  onClick={() => handleSelectPreset(preset.id)}
                  className={`inline-flex h-8 items-center gap-1.5 rounded border px-2.5 text-xs transition-colors ${
                    active
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                      : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                  }`}
                >
                  <span className="flex -space-x-1">
                    {previewOps.slice(0, 2).map((s) => (
                      <OperatorAvatar
                        key={s.operatorName}
                        name={s.operatorName}
                        size="xs"
                        className="ring-1 ring-[var(--surface)]"
                      />
                    ))}
                  </span>
                  <span>{preset.name}</span>
                </button>
              );
            })}
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={handleSyncFromRoster}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <RefreshCw className="h-3 w-3" />
              <span>同步名册</span>
            </button>
            <button
              type="button"
              onClick={() => handleApplyTierAndOptimizeGear("0+1")}
              title="设为全员 0潜 + 专武精1 (9/9/4)，并按 0.1% 充能阈值自动调配最大输出装备"
              className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs transition-colors ${
                displayedTierTag === "0+1"
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              }`}
            >
              <span>0+1 最优配装</span>
            </button>
            <button
              type="button"
              onClick={() => handleApplyTierAndOptimizeGear("5+6")}
              title="设为全员 5潜 + 专武满精6 (9/9/9)，并按 0.1% 充能阈值自动调配最大输出装备"
              className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs transition-colors ${
                displayedTierTag === "5+6"
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              }`}
            >
              <Sparkles className="h-3 w-3 text-[var(--accent)]" />
              <span>5+6 最优配装</span>
            </button>
            <button
              type="button"
              onClick={() => handleApplyTierAndOptimizeGear(undefined)}
              disabled={solvingMode !== null}
              title="保留卡片上自定义输入的潜能与武器精炼，按 0.1% 充能阈值重新调配最大输出装备"
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:opacity-60"
            >
              {solvingMode === "optimize_gear" ? (
                <Loader2 className="h-3 w-3 animate-spin text-[var(--accent)]" />
              ) : (
                <Sliders className="h-3 w-3" />
              )}
              <span>卡阈值配装</span>
            </button>
            <button
              type="button"
              onClick={handleRunBeamSearchRotation}
              disabled={solvingMode !== null}
              title="使用 Rust WASM 全局束搜索探索多分支技能与终结技释放时序，搜索更高秒伤的合法排轴"
              className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs transition-colors disabled:opacity-60 ${
                isBeamSearched
                  ? "border-[var(--ok)] bg-[var(--ok-bg)] font-bold text-[var(--ok)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              }`}
            >
              {solvingMode === "beam_search_rotation" ? (
                <Loader2 className="h-3 w-3 animate-spin" />
              ) : (
                <Zap className="h-3 w-3" />
              )}
              <span>全局搜轴</span>
            </button>
            {state.customTimeline !== null && (
              <button
                type="button"
                onClick={handleResetStandardRotation}
                title="切回好记易复现的标准分轮循环轴"
                className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-3 w-3" />
                <span>标准轴</span>
              </button>
            )}
          </div>
        </div>

        <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5">
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl
              value={state.startMode}
              options={START_MODE_OPTIONS}
              ariaLabel="进战启动模式"
              onChange={(startMode) => {
                setSelectedStepIndex(null);
                if (startMode === "hot" && axisFilter === "charge") {
                  setAxisFilter("all");
                }
                onChangeState((prev) => ({ ...prev, startMode }), {
                  label:
                    startMode === "hot"
                      ? "切换为热启动模式"
                      : "切换为冷启动模式",
                });
              }}
            />

            {state.startMode === "cold" && state.horizonSeconds === 0 && (
              <div className="flex items-center gap-1.5">
                <span className="text-xs text-[var(--ink-muted)]">
                  充能轮数
                </span>
                <SegmentedControl
                  value={state.chargeRounds ?? 0}
                  options={CHARGE_ROUNDS_OPTIONS}
                  ariaLabel="指定充能小循环轮数"
                  onChange={(chargeRounds) => {
                    setSelectedStepIndex(null);
                    onChangeState(
                      (prev) => ({
                        ...prev,
                        chargeRounds,
                        customTimeline: null,
                      }),
                      {
                        label:
                          chargeRounds === 0
                            ? "切换为自动最优充能轮数"
                            : `指定 ${chargeRounds} 轮充能循环`,
                      }
                    );
                  }}
                />
              </div>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div
              aria-live="polite"
              className="inline-flex h-6 min-w-[7.5rem] items-center justify-end gap-1 rounded bg-[var(--surface-subtle)] px-2 text-[11px] tabular-nums text-[var(--ink-muted)]"
            >
              {workerError ? (
                <span className="text-[var(--danger)]">{workerError}</span>
              ) : solvingMode !== null ? (
                <>
                  <Loader2 className="h-3 w-3 animate-spin text-[var(--accent)]" />
                  <span>WASM 求解中</span>
                </>
              ) : lastStats ? (
                <span>
                  {lastStats.backend === "rust-wasm" ? "WASM" : "Worker"}{" "}
                  {lastStats.wasmElapsedMs.toFixed(1)}ms
                </span>
              ) : (
                <span>WASM 已就绪</span>
              )}
            </div>
            <div className="flex items-center gap-1.5">
              <span className="text-xs text-[var(--ink-muted)]">排轴范围</span>
              <SegmentedControl
                value={state.horizonSeconds}
                options={HORIZON_OPTIONS}
                ariaLabel="排轴模拟时长"
                onChange={(horizonSeconds) => {
                  setSelectedStepIndex(null);
                  onChangeState(
                    (prev) => ({
                      ...prev,
                      horizonSeconds,
                      customTimeline: null,
                    }),
                    {
                      label:
                        horizonSeconds === 0
                          ? "切换为单轮完整轴"
                          : `切换排轴时长为 ${horizonSeconds} 秒`,
                    }
                  );
                }}
              />
            </div>
          </div>
        </div>
      </section>

      {/* 4-KPI Dual-Axis Summary Strip */}
      <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
          <div className="text-xs font-medium text-[var(--ink-muted)]">
            单轮循环总伤 ({primary.durationSeconds.toFixed(1)}s)
          </div>
          <div className="mt-1 font-display-num text-2xl font-bold text-[var(--ink)] sm:text-3xl">
            {formatWan(primary.totalDamage)}
          </div>
          <div className="mt-1 text-[11px] tabular-nums text-[var(--ink-muted)]">
            充能轴 {formatWan(primary.chargeAxis.totalDamage)}
            <SlashDivider />
            爆发轴 {formatWan(primary.burstAxis.totalDamage)}
          </div>
        </div>

        <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
          <div className="text-xs font-medium text-[var(--ink-muted)]">
            全程与爆发轴秒伤
          </div>
          <div className="mt-1 flex items-baseline gap-2">
            <span className="font-display-num text-2xl font-bold text-[var(--ink)] sm:text-3xl">
              {formatWan(primary.dps)}/秒
            </span>
            {evaluation.microTechGainPct > 0.2 && (
              <span className="rounded bg-[var(--ok-bg)] px-1.5 py-0.5 text-[11px] font-bold tabular-nums text-[var(--ok)]">
                手法 +{evaluation.microTechGainPct.toFixed(1)}%
              </span>
            )}
          </div>
          <div className="mt-1 text-[11px] tabular-nums text-[var(--ink-muted)]">
            充能期 {formatWan(primary.chargeAxis.dps)}/s
            <SlashDivider />
            <span className="font-semibold text-[var(--ok)]">
              爆发期 {formatWan(primary.burstAxis.dps)}/s
            </span>
          </div>
        </div>

        <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
          <div className="text-xs font-medium text-[var(--ink-muted)]">
            充能轴耗时与循环回转
          </div>
          <div className="mt-1 font-display-num text-2xl font-bold text-[var(--ink)] sm:text-3xl">
            {state.startMode === "hot"
              ? "0.0s 满能直发"
              : primary.burstTransitionTime != null
                ? `${primary.burstTransitionTime.toFixed(1)}s 进爆发`
                : `${primary.chargeAxis.durationSeconds.toFixed(1)}s 蓄能`}
          </div>
          <div className="mt-1 text-[11px] tabular-nums text-[var(--ink-muted)]">
            耗技力 {primary.spConsumedTotal}
            <SlashDivider />
            连携 {primary.comboTriggerCount} 次
            <SlashDivider />
            自洽度 {synergy.closedLoopScore}%
          </div>
        </div>

        <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
          <div className="text-xs font-medium text-[var(--ink-muted)]">
            Lv.{state.target.level} 首领削血与预计击杀
          </div>
          <div className="mt-1 font-display-num text-2xl font-bold text-[var(--ink)] sm:text-3xl">
            {primary.hpCutPct.toFixed(1)}%
          </div>
          <div className="mt-1 text-[11px] tabular-nums text-[var(--ink-muted)]">
            爆发轴削血 {burstHpCutPct.toFixed(1)}%
            <SlashDivider />
            预计 TTK{" "}
            {Number.isFinite(primary.estimatedTtkSeconds)
              ? `${primary.estimatedTtkSeconds.toFixed(1)}s`
              : "—"}
          </div>
        </div>
      </section>

      {/* 4-Operator Squad Loadout Cards */}
      <section
        data-tour="combat-squad"
        className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4"
      >
        {state.squad.map((slot, idx) => (
          <CombatSquadCard
            key={`slot-${idx}`}
            slotIndex={idx}
            loadout={slot}
            panel={evaluation.panelByOp[slot.operatorName]}
            startMode={state.startMode}
            requiredChargeEff={
              state.startMode === "cold"
                ? primary.requiredChargeEffByOp[slot.operatorName]
                : undefined
            }
            squadNames={squadNames}
            isMainControl={slot.operatorName === activeMainControlOp}
            isFineTuning={fineTuneSlot === idx}
            onChangeSlot={(nextSlot) => handleChangeSlot(idx, nextSlot)}
            onSelectOperator={(nextOp) => handleSelectOperatorInSlot(idx, nextOp)}
            onSetMainControl={() => handleSetMainControl(slot.operatorName)}
            onMoveSlot={(delta) => handleMoveSlot(idx, delta)}
            onToggleFineTune={() =>
              setFineTuneSlot((prev) => (prev === idx ? null : idx))
            }
          />
        ))}
      </section>

      {fineTuneSlot !== null && (
        <CombatFineTuneDrawer
          squad={state.squad}
          activeSlotIndex={fineTuneSlot}
          roster={roster}
          onSelectSlot={setFineTuneSlot}
          onChangeSlot={handleChangeSlot}
          onClose={() => setFineTuneSlot(null)}
        />
      )}

      {/* Full-Width Horizontal 4-Operator Rotation Chart (`充能轴` -> `爆发轴`) */}
      <CombatHorizontalTrack
        squad={state.squad}
        mainControlOp={activeMainControlOp}
        simResult={primary}
        axisFilter={axisFilter}
        selectedStepIndex={selectedStepIndex}
        isCustom={state.customTimeline !== null}
        isBeamSearched={isBeamSearched}
        onChangeAxisFilter={setAxisFilter}
        onSelectStep={(idx) =>
          setSelectedStepIndex((prev) => (prev === idx ? null : idx))
        }
      />

      {/* Detailed Walkthrough & Analytics Workspace: Left 7 Cols Vertical Walkthrough | Right 5 Cols Multi-Dim Analytics */}
      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-12">
        <div data-tour="combat-timeline" className="lg:col-span-7">
          <CombatTimelinePanel
            squad={state.squad}
            simResult={primary}
            axisFilter={axisFilter}
            selectedStepIndex={selectedStepIndex}
            onSelectStep={setSelectedStepIndex}
            autoTimeline={evaluation.autoTimeline}
            customTimeline={state.customTimeline}
            microTechs={state.microTechs}
            microTechGainPct={evaluation.microTechGainPct}
            onChangeMicroTechs={(microTechs) =>
              onChangeState(
                (prev) => ({
                  ...prev,
                  microTechs,
                  customTimeline: null,
                }),
                { label: "切换进阶细节手法开关" }
              )
            }
            onChangeCustomTimeline={(customTimeline) =>
              onChangeState((prev) => ({ ...prev, customTimeline }), {
                label: customTimeline ? "微调排轴动作序列" : "恢复自动排轴",
              })
            }
          />
        </div>

        <div className="lg:col-span-5">
          <CombatAnalyticsPanel
            state={state}
            evaluation={evaluation}
            synergy={synergy}
            onChangeTarget={(target) =>
              onChangeState((prev) => ({ ...prev, target }), {
                label: "修改靶场首领与抗性",
                coalesceKey: "combat-target",
              })
            }
            onChangeStartMode={(startMode) => {
              setSelectedStepIndex(null);
              onChangeState((prev) => ({ ...prev, startMode }), {
                label:
                  startMode === "hot" ? "切换为热启动模式" : "切换为冷启动模式",
              });
            }}
            onApplySquadPatch={(nextSquad, label) =>
              onChangeState(
                (prev) => ({
                  ...prev,
                  presetId: "custom",
                  mainControlOp: resolveMainControlOp(
                    nextSquad,
                    prev.mainControlOp
                  ),
                  squad: nextSquad,
                  customTimeline: null,
                }),
                {
                  label: `应用构筑「${label}」`,
                  undoNotice: `已应用「${label}」并重算充能轴与爆发轴`,
                }
              )
            }
          />
        </div>
      </div>
    </div>
  );
}
