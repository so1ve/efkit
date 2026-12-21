import { useEffect, useMemo, useState } from "react";
import { Check, ChevronUp, GripVertical, Layers, LayoutGrid, Plus, RotateCcw } from "lucide-react";
import type { CombatSquadPreset } from "../lib/combat";
import {
  clearEfkitDrag,
  reorderArrayByDrop,
  startEfkitDrag,
  type PlannerGoalDragPayload,
} from "../lib/dnd";
import {
  buildEssenceFarmingRoute,
  ESSENCE_CATALOG,
  getBestSpotForSingleWeapon,
  type EssencePlannerState,
} from "../lib/essence-data";
import type { MutationMeta } from "../lib/history";
import {
  createDefaultPlannerState,
  PLANNER_OPERATORS,
  sanitizeGoal,
  type GoalPresetId,
  type PlannerState,
  type PlannerSummary,
  type UpgradeGoal,
} from "../lib/planner-data";
import {
  createGoalFromRosterEntry,
  type OperatorProfileEntry,
} from "../lib/profile";
import type { GrowAllocation, MfgKind } from "../lib/types";
import { useDropZone } from "./dnd";
import { HelpTip } from "./HelpPopover";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  rarityColorVar,
  SearchInput,
  SegmentedControl,
  SlashDivider,
  WEAPON_TYPE_LABEL,
} from "./OperatorControls";
import { GOAL_PRESETS, PlannerGoalCard } from "./PlannerGoalCard";
import { PlannerMaterialsPanel } from "./PlannerMaterialsPanel";
import { SquadPresetBrowser } from "./SquadPresetBrowser";

interface UpgradePlannerProps {
  state: PlannerState;
  summary: PlannerSummary;
  inventory: Record<string, number>;
  roster: Record<string, OperatorProfileEntry>;
  currentGrow: GrowAllocation;
  essenceState: EssencePlannerState;
  onChangeState: (
    updater: (prev: PlannerState) => PlannerState,
    meta?: MutationMeta
  ) => void;
  onChangeInventory: (
    next: Record<string, number>,
    meta?: MutationMeta
  ) => void;
  onGraduateGoal: (goal: UpgradeGoal) => void;
  onToggleWeaponEssenceGraduated: (weaponId: string) => void;
  onToggleWeaponInEssenceList: (weaponId: string) => void;
  onMergeWeaponsToEssenceList: (weaponIds: string[]) => void;
  onApplyRecommendedGrow: (grow: GrowAllocation) => void;
  onApplyRecommendedMfg: (mfg: [MfgKind, MfgKind]) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
}

const RARITY_FILTER_OPTIONS = [
  { value: 0, label: "全部" },
  { value: 6, label: "6★" },
  { value: 5, label: "5★" },
  { value: 4, label: "4★" },
] as const;

export function UpgradePlanner({
  state,
  summary,
  inventory,
  roster,
  currentGrow,
  essenceState,
  onChangeState,
  onChangeInventory,
  onGraduateGoal,
  onToggleWeaponEssenceGraduated,
  onToggleWeaponInEssenceList,
  onMergeWeaponsToEssenceList,
  onApplyRecommendedGrow,
  onApplyRecommendedMfg,
  onInspectOperator,
}: UpgradePlannerProps) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [squadBrowserOpen, setSquadBrowserOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [rarityFilter, setRarityFilter] = useState<number>(0);
  const [addPreset, setAddPreset] = useState<GoalPresetId>("core_m3");
  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});

  const existingNames = useMemo(
    () => new Set(state.goals.map((g) => g.operatorName)),
    [state.goals]
  );

  const essenceGradSet = useMemo(
    () => new Set(essenceState.graduatedWeaponIds),
    [essenceState.graduatedWeaponIds]
  );

  const essenceSelectedSet = useMemo(
    () => new Set(essenceState.selectedWeaponIds),
    [essenceState.selectedWeaponIds]
  );

  const activeQueueWeapons = useMemo(() => {
    const seen = new Set<string>();
    const list: { weaponId: string; operators: string[] }[] = [];
    const byId = new Map<string, { weaponId: string; operators: string[] }>();
    for (const g of state.goals) {
      if (!g.enabled || !g.includeWeapon || !g.weaponId) continue;
      if (!ESSENCE_CATALOG.weapons[g.weaponId]) continue;
      if (!seen.has(g.weaponId)) {
        seen.add(g.weaponId);
        const item = { weaponId: g.weaponId, operators: [g.operatorName] };
        list.push(item);
        byId.set(g.weaponId, item);
      } else {
        const item = byId.get(g.weaponId)!;
        if (!item.operators.includes(g.operatorName)) {
          item.operators.push(g.operatorName);
        }
      }
    }
    return list;
  }, [state.goals]);

  const activeQueueWeaponIds = useMemo(
    () => activeQueueWeapons.map((x) => x.weaponId),
    [activeQueueWeapons]
  );

  const queueOwnersByWeapon = useMemo(
    () => new Map(activeQueueWeapons.map((x) => [x.weaponId, x.operators])),
    [activeQueueWeapons]
  );

  const queueEssenceRoute = useMemo(
    () =>
      buildEssenceFarmingRoute(
        activeQueueWeaponIds,
        essenceState.graduatedWeaponIds
      ),
    [activeQueueWeaponIds, essenceState.graduatedWeaponIds]
  );

  const missingInEssenceWeaponIds = useMemo(
    () => activeQueueWeaponIds.filter((id) => !essenceSelectedSet.has(id)),
    [activeQueueWeaponIds, essenceSelectedSet]
  );

  const filteredOperators = useMemo(() => {
    const q = search.trim().toLowerCase();
    return PLANNER_OPERATORS.filter((op) => {
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;
      if (!q) return true;
      return op.name.toLowerCase().includes(q);
    });
  }, [search, rarityFilter]);

  useEffect(() => {
    if (!pickerOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPickerOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [pickerOpen]);

  const toggleOperatorGoal = (operatorName: string) => {
    if (existingNames.has(operatorName)) {
      onChangeState(
        (prev) => ({
          ...prev,
          goals: prev.goals.filter((g) => g.operatorName !== operatorName),
        }),
        { label: `取消选择「${operatorName}」` }
      );
      return;
    }
    const newGoal = createGoalFromRosterEntry(
      operatorName,
      addPreset,
      roster[operatorName]
    );
    onChangeState(
      (prev) => ({ ...prev, goals: [newGoal, ...prev.goals] }),
      { label: `添加养成目标「${operatorName}」` }
    );
  };

  const handleImportSquadPreset = (preset: CombatSquadPreset) => {
    const missingMembers = preset.members.filter(
      (m) => !existingNames.has(m.name)
    );
    if (missingMembers.length === 0) return;
    const addedGoals = missingMembers.map((m) => {
      const baseGoal = createGoalFromRosterEntry(
        m.name,
        addPreset,
        roster[m.name]
      );
      const shouldUsePresetWeapon =
        m.weaponId && (m.isLockedWeapon || !roster[m.name]?.owned);
      return shouldUsePresetWeapon
        ? sanitizeGoal({ ...baseGoal, weaponId: m.weaponId })
        : baseGoal;
    });
    onChangeState(
      (prev) => ({ ...prev, goals: [...prev.goals, ...addedGoals] }),
      {
        label: `按配队「${preset.name}」并入 ${addedGoals.length} 名干员`,
        undoNotice: `已按「${preset.name}」并入 ${addedGoals
          .map((g) => g.operatorName)
          .join("、")}`,
      }
    );
  };

  const mutateGoal = (id: string, fn: (g: UpgradeGoal) => UpgradeGoal) => {
    const targetName =
      state.goals.find((g) => g.id === id)?.operatorName ?? "干员";
    onChangeState(
      (prev) => ({
        ...prev,
        goals: prev.goals.map((g) => (g.id === id ? sanitizeGoal(fn(g)) : g)),
      }),
      {
        label: `调整「${targetName}」养成目标`,
        coalesceKey: `goal:${id}`,
      }
    );
  };

  const removeGoal = (id: string) => {
    const targetName =
      state.goals.find((g) => g.id === id)?.operatorName ?? "干员";
    onChangeState(
      (prev) => ({
        ...prev,
        goals: prev.goals.filter((g) => g.id !== id),
      }),
      {
        label: `移除养成目标「${targetName}」`,
        undoNotice: `已从养成队列移除「${targetName}」`,
      }
    );
  };

  const handleDropGoalAt = (
    anchorIndex: number,
    payload: PlannerGoalDragPayload,
    position: "before" | "after"
  ) => {
    if (payload.mode === "reorder") {
      const reordered = reorderArrayByDrop(
        state.goals,
        payload.fromIndex,
        anchorIndex,
        position
      );
      if (!reordered) return;
      onChangeState(
        (prev) => ({
          ...prev,
          goals: reordered.next,
        }),
        {
          label: `调整「${payload.operatorName}」养成队列顺序`,
        }
      );
      return;
    }

    const opName = payload.operatorName;
    const existingIdx = state.goals.findIndex((g) => g.operatorName === opName);
    if (existingIdx >= 0) {
      const reordered = reorderArrayByDrop(
        state.goals,
        existingIdx,
        anchorIndex,
        position
      );
      if (!reordered) return;
      onChangeState(
        (prev) => ({
          ...prev,
          goals: reordered.next,
        }),
        {
          label: `调整「${opName}」养成队列顺序`,
        }
      );
      return;
    }

    const newGoal = createGoalFromRosterEntry(
      opName,
      addPreset,
      roster[opName]
    );
    onChangeState(
      (prev) => {
        const next = [...prev.goals];
        const insertAt =
          anchorIndex < 0
            ? 0
            : position === "before"
              ? Math.max(0, anchorIndex)
              : Math.min(next.length, anchorIndex + 1);
        next.splice(insertAt, 0, newGoal);
        return { ...prev, goals: next };
      },
      { label: `拖入养成目标「${opName}」` }
    );
  };

  const { isOver: isEmptyDropOver, dropProps: emptyQueueDropProps } =
    useDropZone<PlannerGoalDragPayload>({
      accept: (p): p is PlannerGoalDragPayload => p.channel === "planner-goal",
      onDrop: (p) => handleDropGoalAt(-1, p, "before"),
    });

  const allExpanded =
    state.goals.length > 0 && state.goals.every((g) => expandedIds[g.id]);

  const toggleExpandAll = () => {
    if (allExpanded) {
      setExpandedIds({});
    } else {
      const next: Record<string, boolean> = {};
      for (const g of state.goals) next[g.id] = true;
      setExpandedIds(next);
    }
  };

  const netFarmSanity = Math.max(
    0,
    Math.ceil(summary.pureFarmSanity - summary.baseSavedSanity)
  );

  return (
    <div className="space-y-4">
      {/* Top 4-column KPI Strip */}
      <section className="grid grid-cols-2 divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)] [&>*:nth-child(odd)]:border-r [&>*:nth-child(odd)]:border-[var(--border-subtle)] sm:grid-cols-4 sm:divide-x sm:divide-y-0 sm:[&>*:nth-child(odd)]:border-r-0">
        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--accent-bright)" }}
            />
            <span>协议空间毕业耗时</span>
            <HelpTip title="毕业耗时与认知载体折算">
              <p>
                按设定的每日理智刷取协议空间五级关卡（干员经验 17 万作战或 6.8 万认知/80 理智、武器经验 17 万/80 理智、钱币收集 3.4 万/80 理智、干员进阶/武器进阶/技能提升及危境再现深潜实表掉落），并可选叠加制造舱每日经验产出精确求解。
              </p>
              <p>
                61–90 级认知载体在协议空间与制造舱的等效理智单价均为作战记录的 2.5 倍，已严格按 2.5× 折算。
              </p>
            </HelpTip>
          </div>
          <div className="mt-1.5 flex items-baseline gap-1 leading-none text-[var(--ink)] sm:mt-2">
            <span className="font-display-num text-[24px] font-semibold sm:text-[28px]">
              {summary.withBaseDays.toFixed(1)}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">
              天
            </span>
          </div>
          <div className="mt-1 text-[11px] tabular-nums text-[var(--ink-muted)] sm:mt-1.5">
            纯刷本 {summary.pureFarmDays.toFixed(1)} 天
            {summary.daysSaved >= 0.05 && (
              <>
                <SlashDivider />
                <span className="text-[var(--ok)]">
                  基建省 {summary.daysSaved.toFixed(1)} 天
                </span>
              </>
            )}
          </div>
        </div>

        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--cat-grow)" }}
            />
            <span>培养舱质料周期</span>
            <HelpTip title="培养舱质料培育周期">
              <p>
                干员精阶突破需菌类、技能升级/专精需晶植、武器进阶突破需矿物。周期按当前培养舱地块分配与干员加成等效工时实时计算。
              </p>
            </HelpTip>
          </div>
          <div className="mt-1.5 flex items-baseline gap-1 leading-none text-[var(--ink)] sm:mt-2">
            {!Number.isFinite(summary.growTotalDays) ? (
              <span className="text-lg font-bold text-[var(--warn)] sm:text-xl">
                缺培养地块
              </span>
            ) : (
              <>
                <span className="font-display-num text-[24px] font-semibold sm:text-[28px]">
                  {summary.growTotalDays.toFixed(1)}
                </span>
                <span className="text-xs font-semibold text-[var(--ink-secondary)]">
                  天
                </span>
              </>
            )}
          </div>
          <div className="mt-1 flex flex-wrap items-center justify-between gap-1 text-[11px] tabular-nums text-[var(--ink-muted)] sm:mt-1.5">
            <span className="truncate">
              {summary.growMissingPlotKinds.length > 0 ? (
                <span className="font-medium text-[var(--warn)]">
                  未分配：{summary.growMissingPlotKinds.join(" / ")}
                </span>
              ) : (
                <>
                  晶植 {summary.growDaysByKind.crystal.toFixed(1)}d
                  <SlashDivider />
                  菌类 {summary.growDaysByKind.fungus.toFixed(1)}d
                  <SlashDivider />
                  矿物 {summary.growDaysByKind.mineral.toFixed(1)}d
                </>
              )}
            </span>
            {summary.recommendedGrow && (
              <button
                type="button"
                title={`就地将帝江号培养舱调为「${summary.recommendedGrowLabel}」并重算排班（不跳转页面）`}
                onClick={() => onApplyRecommendedGrow(summary.recommendedGrow!)}
                className="shrink-0 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink)] transition-colors hover:bg-[var(--accent-bright)]"
              >
                一键调地块
              </button>
            )}
          </div>
        </div>

        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--cat-op)" }}
            />
            <span>协议空间净理智</span>
          </div>
          <div className="mt-1.5 flex items-baseline gap-1 leading-none text-[var(--ink)] sm:mt-2">
            <span className="font-display-num text-[24px] font-semibold sm:text-[28px]">
              {netFarmSanity}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">
              理智
            </span>
          </div>
          <div className="mt-1 text-[11px] tabular-nums text-[var(--ink-muted)] sm:mt-1.5">
            无基建 {Math.ceil(summary.pureFarmSanity)}
            {summary.baseSavedSanity > 1 && (
              <>
                <SlashDivider />
                <span className="text-[var(--ok)]">
                  省 {Math.round(summary.baseSavedSanity)}
                </span>
              </>
            )}
          </div>
        </div>

        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--cat-clue)" }}
            />
            <span>折金票净缺口</span>
          </div>
          <div className="mt-1.5 flex items-baseline gap-1 leading-none text-[var(--ink)] sm:mt-2">
            <span className="font-display-num text-[24px] font-semibold sm:text-[28px]">
              {(summary.netTcreds / 10_000).toFixed(1)}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">
              万
            </span>
          </div>
          <div className="mt-1 truncate text-[11px] tabular-nums text-[var(--ink-muted)] sm:mt-1.5">
            经验缺 作战{formatWan(summary.netCombatExp)} / 认知
            {formatWan(summary.netCognitiveExp)} / 武
            {formatWan(summary.netWeaponExp)}
          </div>
        </div>
      </section>

      {/* Main 2-Column Workspace */}
      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-12 lg:gap-5">
        {/* Left Column: Operator & Weapon Goal Queue */}
        <div data-tour="planner-step1" className="space-y-3 lg:col-span-7">
          {/* Queue Toolbar */}
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--surface)] px-4 py-2.5">
            <div className="flex items-center gap-2">
              <span className="inline-flex h-5 w-5 items-center justify-center rounded-full bg-[var(--ink)] text-[11px] font-bold tabular-nums text-[var(--surface)]">
                1
              </span>
              <h2 className="text-sm font-semibold text-[var(--ink)]">
                选定干员与目标
              </h2>
              <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                {summary.activeGoalCount} / {state.goals.length}
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              {state.goals.length > 0 && (
                <button
                  type="button"
                  onClick={toggleExpandAll}
                  className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  <Layers className="h-3 w-3" />
                  {allExpanded ? "收起细调" : "展开全部细调"}
                </button>
              )}
              <button
                type="button"
                onClick={() =>
                  onChangeState(
                    (prev) => ({
                      ...createDefaultPlannerState(),
                      dailySanity: prev.dailySanity,
                      includeBaseOutput: prev.includeBaseOutput,
                    }),
                    {
                      label: "恢复示例队列",
                      undoNotice: "已恢复示例养成规划队列",
                    }
                  )
                }
                className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-3 w-3" />
                恢复示例
              </button>
              {state.goals.length > 0 && (
                <button
                  type="button"
                  onClick={() =>
                    onChangeState(
                      (prev) => ({ ...prev, goals: [] }),
                      {
                        label: "清空养成队列",
                        undoNotice: `已清空 ${state.goals.length} 个干员养成目标`,
                      }
                    )
                  }
                  className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-muted)] hover:border-[var(--danger)]/40 hover:text-[var(--danger)]"
                >
                  清空队列
                </button>
              )}
              <button
                type="button"
                onClick={() => {
                  setSquadBrowserOpen((v) => !v);
                  setPickerOpen(false);
                }}
                className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-semibold transition-colors ${
                  squadBrowserOpen
                    ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                    : "border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink)] hover:border-[var(--ink)]"
                }`}
              >
                <LayoutGrid className="h-3.5 w-3.5" />
                <span>按配队导入</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setPickerOpen((v) => !v);
                  setSquadBrowserOpen(false);
                }}
                className={`inline-flex h-7 items-center gap-1 rounded px-2.5 text-xs font-semibold transition-colors ${
                  pickerOpen
                    ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                    : "bg-[var(--ink)] text-[var(--surface)] hover:opacity-90"
                }`}
              >
                {pickerOpen ? (
                  <>
                    <Check className="h-3.5 w-3.5" />
                    完成点选
                  </>
                ) : (
                  <>
                    <Plus className="h-3.5 w-3.5" />
                    添加干员
                  </>
                )}
              </button>
            </div>
          </div>

          {/* Squad Preset Importer (Reuses SquadPresetBrowser & SquadLineupStrip) */}
          <SquadPresetBrowser
            open={squadBrowserOpen}
            mode="planner"
            roster={roster}
            queuedNames={existingNames}
            onSelectPreset={handleImportSquadPreset}
            onClose={() => setSquadBrowserOpen(false)}
          />

          {/* Batch Multi-Select Operator Picker Drawer */}
          {pickerOpen && (
            <section className="space-y-3 rounded-md border border-[var(--accent)] bg-[var(--surface)] p-3.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5 text-xs">
                  <span className="font-medium text-[var(--ink-muted)]">
                    添加预设：
                  </span>
                  {GOAL_PRESETS.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      title={p.hint}
                      onClick={() => setAddPreset(p.id)}
                      className={`h-7 rounded px-2 text-xs font-semibold transition-colors ${
                        addPreset === p.id
                          ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                          : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {p.label}
                    </button>
                  ))}
                </div>

                <SegmentedControl
                  value={rarityFilter}
                  options={RARITY_FILTER_OPTIONS}
                  onChange={setRarityFilter}
                  ariaLabel="按星级筛选干员"
                />
              </div>

              <div className="flex items-center gap-2">
                <SearchInput
                  value={search}
                  onChange={setSearch}
                  allowClear
                  placeholder="搜索干员（支持连续点击批量加减，按 Esc 或点右上角收起）..."
                  className="flex-1"
                />
                <button
                  type="button"
                  onClick={() => setPickerOpen(false)}
                  className="inline-flex h-7 shrink-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  <ChevronUp className="h-3.5 w-3.5" />
                  收起
                </button>
              </div>

              <div className="grid max-h-64 grid-cols-2 gap-1.5 overflow-y-auto sm:grid-cols-3 md:grid-cols-4">
                {filteredOperators.map((op) => {
                  const inList = existingNames.has(op.name);
                  return (
                    <button
                      key={op.id}
                      type="button"
                      aria-pressed={inList}
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(e, {
                          channel: "planner-goal",
                          mode: "add-operator",
                          operatorName: op.name,
                        })
                      }
                      onDragEnd={clearEfkitDrag}
                      onClick={() => toggleOperatorGoal(op.name)}
                      className={`flex h-11 cursor-grab items-center gap-2 rounded border px-2 text-left text-xs transition-colors active:cursor-grabbing ${
                        inList
                          ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                          : "border-[var(--border-subtle)] bg-[var(--surface-raised)] text-[var(--ink)] hover:border-[var(--border-strong)] hover:bg-[var(--surface-subtle)]"
                      }`}
                    >
                      <GripVertical className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)] opacity-55" />
                      <OperatorAvatar name={op.name} size="sm" />
                      <div className="min-w-0 flex-1">
                        <div className="flex h-4 items-center justify-between gap-1">
                          <span className="truncate font-semibold leading-4">
                            {op.name}
                          </span>
                          {inList && (
                            <span className="inline-flex h-4 shrink-0 items-center gap-0.5 rounded-xs bg-[var(--ink)] px-1 text-[10px] font-semibold leading-none text-[var(--surface)]">
                              <Check className="h-2.5 w-2.5" />
                              已选
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 flex h-3.5 items-center gap-1.5 text-[10px] leading-none text-[var(--ink-muted)]">
                          <span
                            className="font-semibold tabular-nums"
                            style={{ color: rarityColorVar(op.rarity) }}
                          >
                            {op.rarity}★
                          </span>
                          <span className="truncate">
                            {WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}
                          </span>
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          {/* Operator Goal Cards */}
          {state.goals.length === 0 ? (
            <div
              {...emptyQueueDropProps}
              className={`rounded-md border p-10 text-center text-xs transition-colors ${
                isEmptyDropOver
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/45 font-semibold text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)]"
              }`}
            >
              队列为空。点击或拖入「添加干员」中的干员，一键规划等级、精阶、四项技能专精与配套专武。
            </div>
          ) : (
            <div className="space-y-3">
              {state.goals.map((goal, gIdx) => {
                const essenceWeapon =
                  goal.includeWeapon && goal.weaponId
                    ? ESSENCE_CATALOG.weapons[goal.weaponId]
                    : undefined;
                const essenceStop = essenceWeapon
                  ? (queueEssenceRoute.byWeaponId[essenceWeapon.id] ??
                    getBestSpotForSingleWeapon(essenceWeapon.id))
                  : null;

                return (
                  <PlannerGoalCard
                    key={goal.id}
                    goal={goal}
                    goalIndex={gIdx}
                    expanded={Boolean(expandedIds[goal.id])}
                    essenceStop={essenceStop}
                    essenceGraduated={
                      essenceWeapon
                        ? essenceGradSet.has(essenceWeapon.id)
                        : false
                    }
                    inEssenceList={
                      essenceWeapon
                        ? essenceSelectedSet.has(essenceWeapon.id)
                        : false
                    }
                    onToggleExpand={() =>
                      setExpandedIds((prev) => ({
                        ...prev,
                        [goal.id]: !prev[goal.id],
                      }))
                    }
                    onMutate={(fn) => mutateGoal(goal.id, fn)}
                    onGraduate={() => onGraduateGoal(goal)}
                    onRemove={() => removeGoal(goal.id)}
                    onDropGoal={(payload, pos) =>
                      handleDropGoalAt(gIdx, payload, pos)
                    }
                    onToggleEssenceGraduated={onToggleWeaponEssenceGraduated}
                    onToggleInEssenceList={onToggleWeaponInEssenceList}
                    onInspectOperator={onInspectOperator}
                  />
                );
              })}
            </div>
          )}
        </div>

        {/* Right Column */}
        <PlannerMaterialsPanel
          state={state}
          summary={summary}
          inventory={inventory}
          currentGrow={currentGrow}
          activeQueueWeaponIds={activeQueueWeaponIds}
          queueOwnersByWeapon={queueOwnersByWeapon}
          queueEssenceStops={queueEssenceRoute.stops}
          essenceGradSet={essenceGradSet}
          missingInEssenceWeaponIds={missingInEssenceWeaponIds}
          onChangeState={onChangeState}
          onChangeInventory={onChangeInventory}
          onToggleWeaponEssenceGraduated={onToggleWeaponEssenceGraduated}
          onMergeWeaponsToEssenceList={onMergeWeaponsToEssenceList}
          onApplyRecommendedGrow={onApplyRecommendedGrow}
          onApplyRecommendedMfg={onApplyRecommendedMfg}
        />
      </div>
    </div>
  );
}
