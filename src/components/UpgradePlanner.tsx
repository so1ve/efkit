import { useMemo, useState } from "react";
import {
  Check,
  CheckCheck,
  ChevronDown,
  ChevronUp,
  Layers,
  Plus,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Swords,
  Trash2,
} from "lucide-react";
import {
  applyGoalPreset,
  computeGoalCost,
  createDefaultPlannerState,
  ELITE_MIN_LEVEL,
  formatSkillLevel,
  maxSkillForElite,
  PLANNER_CATALOG,
  PLANNER_OPERATORS,
  sanitizeGoal,
  type GoalPresetId,
  type MaterialRequirementRow,
  type PlannerState,
  type PlannerSummary,
  type UpgradeGoal,
} from "../lib/planner-data";
import {
  createGoalFromRosterEntry,
  type OperatorProfileEntry,
} from "../lib/profile";
import type { GrowAllocation } from "../lib/types";
import { HelpTip } from "./HelpPopover";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  BREAK_LABELS,
  ELITE_LABELS,
  formatWan,
  ItemIconBox,
  rarityColorVar,
  SegmentedControl,
  SkillLevelSelect,
  SlashDivider,
  StageLevelControl,
  WEAPON_TYPE_LABEL,
  WeaponPicker,
} from "./OperatorControls";

interface UpgradePlannerProps {
  state: PlannerState;
  summary: PlannerSummary;
  inventory: Record<string, number>;
  roster: Record<string, OperatorProfileEntry>;
  currentGrow: GrowAllocation;
  onChangeState: (updater: (prev: PlannerState) => PlannerState) => void;
  onChangeInventory: (next: Record<string, number>) => void;
  onGraduateGoal: (goal: UpgradeGoal) => void;
}

const GOAL_PRESETS: readonly { id: GoalPresetId; label: string; hint: string }[] = [
  { id: "combat_80", label: "主力 80", hint: "精三 Lv.80 / 四技能 Lv.9 / 武器 Lv.80" },
  { id: "core_m3", label: "80 精四专三", hint: "精四 Lv.80 / 战技+终结专三 / 武器突四 Lv.80" },
  { id: "grad_90", label: "90 满配", hint: "精四 Lv.90 / 四技能全专三 / 武器 Lv.90" },
  { id: "base_e4", label: "基建精四", hint: "精四 Lv.80 + 基建技能节点（不升战技与武器）" },
];

const RARITY_FILTER_OPTIONS = [
  { value: 0, label: "全部" },
  { value: 6, label: "6★" },
  { value: 5, label: "5★" },
  { value: 4, label: "4★" },
] as const;

const SANITY_PRESET_OPTIONS = [
  { value: 200, label: "200 自然" },
  { value: 240, label: "240 月卡" },
  { value: 320, label: "320 碎石" },
] as const;

const CURRENCY_STAGE_LABEL: Record<string, string> = {
  item_expcard_stage1_high: "协议空间 作战记录 V",
  item_expcard_stage2_high: "协议空间 认知载体 V",
  item_weapon_expcard_high: "协议空间 武器经验 V",
  item_gold: "协议空间 折金票 V",
};

function detectMatchingPreset(goal: UpgradeGoal): GoalPresetId | null {
  for (const p of GOAL_PRESETS) {
    const cand = sanitizeGoal(applyGoalPreset(goal, p.id));
    const sameSkills =
      cand.targetSkills[0] === goal.targetSkills[0] &&
      cand.targetSkills[1] === goal.targetSkills[1] &&
      cand.targetSkills[2] === goal.targetSkills[2] &&
      cand.targetSkills[3] === goal.targetSkills[3];
    const sameWeapon =
      cand.includeWeapon === goal.includeWeapon &&
      (!cand.includeWeapon ||
        (cand.targetWeaponLevel === goal.targetWeaponLevel &&
          cand.targetWeaponBreak === goal.targetWeaponBreak));
    if (
      cand.targetLevel === goal.targetLevel &&
      cand.targetElite === goal.targetElite &&
      sameSkills &&
      cand.includeTalents === goal.includeTalents &&
      cand.includeAttributes === goal.includeAttributes &&
      cand.includeBaseSkills === goal.includeBaseSkills &&
      sameWeapon
    ) {
      return p.id;
    }
  }
  return null;
}

function MaterialRow({
  row,
  onChangeOwned,
}: {
  row: MaterialRequirementRow;
  onChangeOwned: (itemId: string, val: number) => void;
}) {
  const { item, gross, owned, net, unit, runs, sanity, growDays } = row;
  const done = net <= 0;

  let subText = item.sourceHint ?? "";
  if (item.category === "currency_exp") {
    const stageName = CURRENCY_STAGE_LABEL[item.id] ?? "协议空间";
    const unitNote = item.id === "item_gold" ? "单位：万" : "1 本 = 1 万经验";
    if (!done && runs != null && runs > 0 && sanity != null) {
      subText = `${stageName} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智) / ${unitNote}`;
    } else {
      subText = `${stageName} / ${unitNote}`;
    }
  } else if (item.category === "grow_cabin" && item.grow) {
    const kindName =
      item.grow.kind === "crystal"
        ? "培养舱 晶植"
        : item.grow.kind === "fungus"
          ? "培养舱 菌类"
          : "培养舱 矿物";
    if (done) {
      subText = kindName;
    } else if (growDays != null && !Number.isFinite(growDays)) {
      subText = `${kindName} / 未分配地块`;
    } else if (growDays != null) {
      subText = `${kindName} / 约 ${growDays.toFixed(1)} 天`;
    }
  } else if (runs != null && runs > 0 && sanity != null) {
    const stageName = item.dungeon?.dungeon ?? "危境首领";
    subText = `${stageName} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智)`;
  } else if (item.category === "dungeon" && item.dungeon) {
    subText = item.dungeon.dungeon;
  }

  const warnUnassigned =
    !done &&
    item.category === "grow_cabin" &&
    growDays != null &&
    !Number.isFinite(growDays);

  return (
    <div
      className={`flex items-center gap-2.5 px-3.5 py-2 transition-colors ${
        done ? "opacity-60" : ""
      }`}
    >
      <ItemIconBox icon={item.icon} name={item.name} rarity={item.rarity} />

      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="truncate text-xs font-semibold text-[var(--ink)]">
            {item.name}
          </span>
          {done ? (
            <span className="shrink-0 rounded-xs bg-[var(--ok-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ok)]">
              已齐
            </span>
          ) : (
            <span className="shrink-0 text-[11px] font-semibold tabular-nums text-[var(--ink)]">
              缺 {net}
              {unit}
            </span>
          )}
          <span className="shrink-0 text-[11px] tabular-nums text-[var(--ink-muted)]">
            / 需 {gross}
            {unit}
          </span>
        </div>
        {subText && (
          <div
            className={`truncate text-[11px] tabular-nums ${
              warnUnassigned
                ? "font-medium text-[var(--warn)]"
                : "text-[var(--ink-muted)]"
            }`}
          >
            {subText}
          </div>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        <input
          type="number"
          min={0}
          step={1}
          aria-label={`已有 ${item.name} (${unit})`}
          value={owned > 0 ? owned : ""}
          placeholder="0"
          onChange={(e) => {
            const v = Math.max(0, Number(e.target.value) || 0);
            onChangeOwned(item.id, v);
          }}
          className="h-7 w-16 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-right text-xs font-semibold tabular-nums text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
        />
        <button
          type="button"
          title={done ? "清零此项库存" : `一键标为已齐（填入 ${Math.ceil(gross)}）`}
          aria-label={done ? `清零 ${item.name} 库存` : `将 ${item.name} 标为已齐`}
          onClick={() => onChangeOwned(item.id, done ? 0 : Math.ceil(gross))}
          className={`flex h-7 w-7 items-center justify-center rounded border text-[11px] font-semibold transition-colors ${
            done
              ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
              : "border-[var(--border)] bg-[var(--surface-raised)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          <Check className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}

export function UpgradePlanner({
  state,
  summary,
  inventory,
  roster,
  currentGrow,
  onChangeState,
  onChangeInventory,
  onGraduateGoal,
}: UpgradePlannerProps) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [rarityFilter, setRarityFilter] = useState<number>(0);
  const [addPreset, setAddPreset] = useState<GoalPresetId>("core_m3");
  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});
  const [rightTab, setRightTab] = useState<"materials" | "dungeons">("materials");
  const [onlyMissing, setOnlyMissing] = useState(false);

  const existingNames = useMemo(
    () => new Set(state.goals.map((g) => g.operatorName)),
    [state.goals]
  );

  const filteredOperators = useMemo(() => {
    const q = search.trim().toLowerCase();
    return PLANNER_OPERATORS.filter((op) => {
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;
      if (!q) return true;
      return op.name.toLowerCase().includes(q);
    });
  }, [search, rarityFilter]);

  const addOperatorGoal = (operatorName: string) => {
    const newGoal = createGoalFromRosterEntry(
      operatorName,
      addPreset,
      roster[operatorName]
    );
    onChangeState((prev) => ({ ...prev, goals: [newGoal, ...prev.goals] }));
    setExpandedIds((prev) => ({ ...prev, [newGoal.id]: true }));
    setSearch("");
    setPickerOpen(false);
  };

  const mutateGoal = (id: string, fn: (g: UpgradeGoal) => UpgradeGoal) => {
    onChangeState((prev) => ({
      ...prev,
      goals: prev.goals.map((g) => (g.id === id ? sanitizeGoal(fn(g)) : g)),
    }));
  };

  const removeGoal = (id: string) => {
    onChangeState((prev) => ({
      ...prev,
      goals: prev.goals.filter((g) => g.id !== id),
    }));
  };

  const updateOwned = (itemId: string, val: number) => {
    const nextInv = { ...inventory };
    if (val <= 0) {
      delete nextInv[itemId];
    } else {
      nextInv[itemId] = val;
    }
    onChangeInventory(nextInv);
  };

  const allMaterialRows = useMemo(
    () => [
      ...summary.materials.currencyExp,
      ...summary.materials.growCabin,
      ...summary.materials.dungeon,
      ...summary.materials.rare,
    ],
    [summary.materials]
  );
  const missingCount = useMemo(
    () => allMaterialRows.filter((r) => r.net > 0).length,
    [allMaterialRows]
  );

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

  const filterRows = (rows: MaterialRequirementRow[]) =>
    onlyMissing ? rows.filter((r) => r.net > 0) : rows;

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
                按设定的每日理智刷取协议空间第 V 阶（作战记录 17 万/80 理智、认知载体 6.8 万/80 理智、武器经验 17 万/80 理智、折金票 3.4 万/80 理智、晋升/技能/危境首领实表掉落），并可选叠加制造舱每日经验产出精确求解。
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
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">天</span>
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
                干员精阶突破需菌类、技能升级/专精需晶植、武器调校突破需矿物。周期按当前培养舱地块分配与干员加成等效工时实时计算。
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
          <div className="mt-1 truncate text-[11px] tabular-nums text-[var(--ink-muted)] sm:mt-1.5">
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
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">万</span>
          </div>
          <div className="mt-1 truncate text-[11px] tabular-nums text-[var(--ink-muted)] sm:mt-1.5">
            经验缺 作战{formatWan(summary.netCombatExp)} / 认知
            {formatWan(summary.netCognitiveExp)} / 武{formatWan(summary.netWeaponExp)}
          </div>
        </div>
      </section>

      {/* Main 2-Column Workspace: Left Goal Queue (7 cols) + Right Material/Farming Checklist (5 cols) */}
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
                  onChangeState((prev) => ({
                    ...createDefaultPlannerState(),
                    dailySanity: prev.dailySanity,
                    includeBaseOutput: prev.includeBaseOutput,
                  }))
                }
                className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-3 w-3" />
                恢复示例
              </button>
              {state.goals.length > 0 && (
                <button
                  type="button"
                  onClick={() => onChangeState((prev) => ({ ...prev, goals: [] }))}
                  className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-muted)] hover:border-[var(--danger)]/40 hover:text-[var(--danger)]"
                >
                  清空队列
                </button>
              )}
              <button
                type="button"
                onClick={() => setPickerOpen((v) => !v)}
                className="inline-flex h-7 items-center gap-1 rounded bg-[var(--ink)] px-2.5 text-xs font-semibold text-[var(--surface)] transition-opacity hover:opacity-90"
              >
                <Plus className="h-3.5 w-3.5" />
                添加干员
              </button>
            </div>
          </div>

          {/* Add Operator Drawer with Portraits & Preset Choice */}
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

              <div className="relative">
                <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--ink-muted)]" />
                <input
                  type="text"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="搜索干员名称（共 36 名，含管理员、米米诺、小刻）..."
                  className="h-8 w-full rounded border border-[var(--border)] bg-[var(--surface-subtle)] pl-8 pr-3 text-xs text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
                />
              </div>

              <div className="grid max-h-64 grid-cols-2 gap-1.5 overflow-y-auto sm:grid-cols-3 md:grid-cols-4">
                {filteredOperators.map((op) => {
                  const inList = existingNames.has(op.name);
                  return (
                    <button
                      key={op.id}
                      type="button"
                      onClick={() => addOperatorGoal(op.name)}
                      className={`flex items-center gap-2 rounded border px-2 py-1.5 text-left text-xs transition-colors ${
                        inList
                          ? "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:border-[var(--border-strong)]"
                          : "border-[var(--border-subtle)] bg-[var(--surface-raised)] text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                      }`}
                    >
                      <OperatorAvatar name={op.name} size="sm" />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center justify-between gap-1">
                          <span className="truncate font-semibold">{op.name}</span>
                          {inList && (
                            <span className="shrink-0 text-[10px] text-[var(--ink-muted)]">
                              已加
                            </span>
                          )}
                        </div>
                        <div className="flex items-center gap-1.5 text-[10px] text-[var(--ink-muted)]">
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
            <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-10 text-center text-xs text-[var(--ink-muted)]">
              队列为空。点击右上角「添加干员」，一键规划等级、精阶、四项技能专精与配套专武。
            </div>
          ) : (
            <div className="space-y-3">
              {state.goals.map((goal) => {
                const op = PLANNER_CATALOG.operators[goal.operatorName];
                const cost = computeGoalCost(goal);
                const activePreset = detectMatchingPreset(goal);
                const expanded = Boolean(expandedIds[goal.id]);
                const curMaxSk = maxSkillForElite(goal.curElite);
                const tgtMaxSk = maxSkillForElite(goal.targetElite);
                const itemEntries = Object.entries(cost.items)
                  .filter(([, cnt]) => cnt > 0)
                  .sort((a, b) => {
                    const ia = PLANNER_CATALOG.items[a[0]];
                    const ib = PLANNER_CATALOG.items[b[0]];
                    return (ib?.rarity ?? 0) - (ia?.rarity ?? 0) || b[1] - a[1];
                  });
                const selectedWeapon = goal.weaponId
                  ? PLANNER_CATALOG.weapons[goal.weaponId]
                  : undefined;
                const anySkillUp = goal.targetSkills.some(
                  (t, i) => t > goal.curSkills[i]
                );
                const nodeParts = [
                  goal.includeTalents ? "天赋" : "",
                  goal.includeAttributes ? "属性" : "",
                  goal.includeBaseSkills ? "基建" : "",
                ].filter(Boolean);

                return (
                  <section
                    key={goal.id}
                    className={`rounded-md border border-[var(--border)] bg-[var(--surface)] transition-opacity ${
                      goal.enabled ? "" : "opacity-55"
                    }`}
                  >
                    {/* Card Header */}
                    <header className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2.5">
                      <div className="flex min-w-0 items-center gap-2.5">
                        <input
                          type="checkbox"
                          checked={goal.enabled}
                          aria-label={`计入 ${goal.operatorName} 养成目标`}
                          title={goal.enabled ? "点击暂停计入总表" : "点击恢复计入总表"}
                          onChange={(e) =>
                            mutateGoal(goal.id, (g) => ({
                              ...g,
                              enabled: e.target.checked,
                            }))
                          }
                          className="h-4 w-4 shrink-0 accent-[var(--ink)]"
                        />
                        <OperatorAvatar name={goal.operatorName} size="md" />
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <h3 className="text-sm font-semibold text-[var(--ink)]">
                              {goal.operatorName}
                            </h3>
                            {op && (
                              <span
                                className="text-[11px] font-bold tabular-nums"
                                style={{ color: rarityColorVar(op.rarity) }}
                              >
                                {op.rarity}★
                              </span>
                            )}
                            <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                              E{goal.curElite} Lv.{goal.curLevel} → E{goal.targetElite} Lv.
                              {goal.targetLevel}
                            </span>
                            {goal.includeWeapon && selectedWeapon && (
                              <span className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium tabular-nums text-[var(--ink-muted)]">
                                <img
                                  src={selectedWeapon.icon}
                                  alt={selectedWeapon.name}
                                  className="h-3.5 w-3.5 object-contain"
                                />
                                <span className="max-w-24 truncate">
                                  {selectedWeapon.name}
                                </span>
                                <span>
                                  Lv.{goal.curWeaponLevel}→{goal.targetWeaponLevel}
                                </span>
                              </span>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex flex-wrap items-center gap-1.5">
                        {/* 1-Click Presets */}
                        <div className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                          {GOAL_PRESETS.map((p) => (
                            <button
                              key={p.id}
                              type="button"
                              title={p.hint}
                              onClick={() =>
                                mutateGoal(goal.id, (g) => applyGoalPreset(g, p.id))
                              }
                              className={`h-full rounded-xs px-1.5 text-[11px] font-semibold transition-colors ${
                                activePreset === p.id
                                  ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                                  : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                              }`}
                            >
                              {p.label}
                            </button>
                          ))}
                        </div>

                        <span className="ml-1 text-xs tabular-nums text-[var(--ink-muted)]">
                          约{" "}
                          <strong className="font-display-num text-base font-semibold text-[var(--ink)]">
                            {Math.ceil(cost.sanityEquiv)}
                          </strong>{" "}
                          理智
                        </span>

                        <button
                          type="button"
                          onClick={() =>
                            setExpandedIds((prev) => ({
                              ...prev,
                              [goal.id]: !prev[goal.id],
                            }))
                          }
                          className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-[11px] font-medium transition-colors ${
                            expanded
                              ? "border-[var(--border-strong)] bg-[var(--surface)] font-semibold text-[var(--ink)]"
                              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                          }`}
                        >
                          <SlidersHorizontal className="h-3 w-3" />
                          <span>{expanded ? "收起" : "细调"}</span>
                          {expanded ? (
                            <ChevronUp className="h-3 w-3" />
                          ) : (
                            <ChevronDown className="h-3 w-3" />
                          )}
                        </button>

                        <button
                          type="button"
                          title="达成归档：将目标状态写入干员名册，并从材料仓库扣减消耗"
                          aria-label={`达成并归档 ${goal.operatorName}`}
                          onClick={() => onGraduateGoal(goal)}
                          className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--ok)]/50 hover:bg-[var(--ok-bg)] hover:text-[var(--ok)]"
                        >
                          <CheckCheck className="h-3.5 w-3.5" />
                          <span>达成</span>
                        </button>

                        <button
                          type="button"
                          aria-label={`删除 ${goal.operatorName} 养成目标`}
                          onClick={() => removeGoal(goal.id)}
                          className="flex h-7 w-7 items-center justify-center rounded text-[var(--ink-muted)] transition-colors hover:bg-[var(--danger-bg)] hover:text-[var(--danger)]"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </header>

                    {/* Compact Summary Footer (shown when fine-tune drawer is collapsed) */}
                    {!expanded && (
                      <div className="px-3.5 py-2.5 space-y-2 text-xs">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                            <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 font-medium tabular-nums text-[var(--ink-secondary)]">
                              {anySkillUp
                                ? `技能目标 ${goal.targetSkills
                                    .map((lv) => formatSkillLevel(lv))
                                    .join(" / ")}`
                                : "不升战斗技能"}
                            </span>
                            {nodeParts.length > 0 && (
                              <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[var(--ink-muted)]">
                                节点：{nodeParts.join("+")}
                              </span>
                            )}
                            {!goal.includeWeapon && (
                              <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[var(--ink-muted)]">
                                不含武器
                              </span>
                            )}
                          </div>

                          <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
                            {cost.combatExp > 0 && (
                              <span>
                                作战 <strong className="text-[var(--ink)]">{formatWan(cost.combatExp)}</strong>
                              </span>
                            )}
                            {cost.cognitiveExp > 0 && (
                              <span>
                                认知 <strong className="text-[var(--ink)]">{formatWan(cost.cognitiveExp)}</strong>
                              </span>
                            )}
                            {goal.includeWeapon && cost.weaponExp > 0 && (
                              <span>
                                武经 <strong className="text-[var(--ink)]">{formatWan(cost.weaponExp)}</strong>
                              </span>
                            )}
                            <span>
                              折金票 <strong className="text-[var(--ink)]">{formatWan(cost.tcreds)}</strong>
                            </span>
                          </div>
                        </div>

                        {itemEntries.length > 0 && (
                          <div className="flex flex-wrap items-center gap-1.5">
                            {itemEntries.slice(0, 7).map(([iid, cnt]) => {
                              const meta = PLANNER_CATALOG.items[iid];
                              if (!meta) return null;
                              return (
                                <span
                                  key={iid}
                                  title={meta.name}
                                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 text-[11px] tabular-nums text-[var(--ink-secondary)]"
                                >
                                  <img
                                    src={meta.icon}
                                    alt={meta.name}
                                    className="h-4 w-4 object-contain"
                                  />
                                  <span className="max-w-20 truncate">{meta.name}</span>
                                  <strong className="text-[var(--ink)]">×{cnt}</strong>
                                </span>
                              );
                            })}
                            {itemEntries.length > 7 && (
                              <button
                                type="button"
                                onClick={() =>
                                  setExpandedIds((prev) => ({
                                    ...prev,
                                    [goal.id]: true,
                                  }))
                                }
                                className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-raised)] px-2 text-[11px] font-medium text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                              >
                                +{itemEntries.length - 7} 项材料
                              </button>
                            )}
                          </div>
                        )}
                      </div>
                    )}

                    {expanded && (
                      <div className="px-3.5 py-3 space-y-3">
                        {/* 1. Operator Level & Elite Breakthrough (shared StageLevelControl) */}
                        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                          <StageLevelControl
                            title="干员当前"
                            stageLabels={ELITE_LABELS}
                            stage={goal.curElite}
                            level={goal.curLevel}
                            tone="current"
                            ariaLabelPrefix={`${goal.operatorName} 当前`}
                            onChange={(nextElite, nextLv) =>
                              mutateGoal(goal.id, (g) => ({
                                ...g,
                                curElite: nextElite,
                                curLevel: nextLv,
                                targetElite: Math.max(g.targetElite, nextElite),
                                targetLevel: Math.max(g.targetLevel, nextLv),
                              }))
                            }
                          />

                          <StageLevelControl
                            title="干员目标"
                            stageLabels={ELITE_LABELS}
                            stage={goal.targetElite}
                            minStage={goal.curElite}
                            level={goal.targetLevel}
                            minLevel={goal.curLevel}
                            tone="target"
                            ariaLabelPrefix={`${goal.operatorName} 目标`}
                            onChange={(nextElite, nextLv) =>
                              mutateGoal(goal.id, (g) => ({
                                ...g,
                                targetElite: nextElite,
                                targetLevel: nextLv,
                              }))
                            }
                          />
                        </div>

                        {/* 2. Four Battle Skills & Growth Nodes (shared SkillLevelSelect) */}
                        {op && (
                          <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2.5">
                            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                              <div className="flex flex-wrap items-center gap-1">
                                <span className="mr-1 font-semibold text-[var(--ink)]">
                                  技能与天赋节点
                                </span>
                                {(
                                  [
                                    ["不升", [1, 1, 1, 1], false],
                                    ["全 Lv.6", [6, 6, 6, 6], false],
                                    ["全 Lv.9", [9, 9, 9, 9], false],
                                    ["战技+终结专三", [9, 12, 9, 12], true],
                                    ["全专三", [12, 12, 12, 12], true],
                                  ] as const
                                ).map(([label, targets, needsE4]) => (
                                  <button
                                    key={label}
                                    type="button"
                                    onClick={() =>
                                      mutateGoal(goal.id, (g) => {
                                        const te = needsE4
                                          ? 4
                                          : Math.max(
                                              g.targetElite,
                                              targets[0] > 6
                                                ? 3
                                                : targets[0] > 3
                                                  ? 2
                                                  : g.targetElite
                                            );
                                        const tl = Math.max(
                                          g.targetLevel,
                                          ELITE_MIN_LEVEL[te]
                                        );
                                        const cap = maxSkillForElite(te);
                                        return {
                                          ...g,
                                          targetElite: te,
                                          targetLevel: tl,
                                          targetSkills: [
                                            Math.max(
                                              g.curSkills[0],
                                              Math.min(cap, targets[0])
                                            ),
                                            Math.max(
                                              g.curSkills[1],
                                              Math.min(cap, targets[1])
                                            ),
                                            Math.max(
                                              g.curSkills[2],
                                              Math.min(cap, targets[2])
                                            ),
                                            Math.max(
                                              g.curSkills[3],
                                              Math.min(cap, targets[3])
                                            ),
                                          ],
                                        };
                                      })
                                    }
                                    className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                                  >
                                    {label}
                                  </button>
                                ))}
                              </div>

                              <div className="flex flex-wrap items-center gap-2.5 text-[11px]">
                                {(
                                  [
                                    ["includeTalents", "战斗天赋"],
                                    ["includeAttributes", "属性节点"],
                                    ["includeBaseSkills", "基建技能"],
                                  ] as const
                                ).map(([field, label]) => (
                                  <label
                                    key={field}
                                    className="inline-flex cursor-pointer items-center gap-1 text-[var(--ink-secondary)]"
                                  >
                                    <input
                                      type="checkbox"
                                      checked={goal[field]}
                                      onChange={(e) =>
                                        mutateGoal(goal.id, (g) => ({
                                          ...g,
                                          [field]: e.target.checked,
                                        }))
                                      }
                                      className="h-3.5 w-3.5 accent-[var(--ink)]"
                                    />
                                    <span>{label}</span>
                                  </label>
                                ))}
                              </div>
                            </div>

                            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                              {op.skills.slice(0, 4).map((sk, idx) => (
                                <div
                                  key={`${sk.type}-${idx}`}
                                  className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 px-2.5 py-1.5 text-xs"
                                >
                                  <div className="flex min-w-0 flex-1 items-center gap-1.5">
                                    <span className="shrink-0 rounded-xs border border-[var(--border-subtle)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-muted)]">
                                      {sk.type}
                                    </span>
                                    <span className="truncate font-medium text-[var(--ink)]">
                                      {sk.name}
                                    </span>
                                  </div>

                                  <div className="flex shrink-0 items-center gap-1">
                                    <SkillLevelSelect
                                      value={goal.curSkills[idx]}
                                      maxLevel={curMaxSk}
                                      className="w-[64px]"
                                      ariaLabel={`${sk.type} ${sk.name} 当前等级`}
                                      onChange={(val) =>
                                        mutateGoal(goal.id, (g) => {
                                          const nextCur = [...g.curSkills] as [
                                            number,
                                            number,
                                            number,
                                            number,
                                          ];
                                          const nextTgt = [...g.targetSkills] as [
                                            number,
                                            number,
                                            number,
                                            number,
                                          ];
                                          nextCur[idx] = val;
                                          nextTgt[idx] = Math.max(nextTgt[idx], val);
                                          return {
                                            ...g,
                                            curSkills: nextCur,
                                            targetSkills: nextTgt,
                                          };
                                        })
                                      }
                                    />
                                    <span className="text-[11px] text-[var(--ink-muted)]">
                                      →
                                    </span>
                                    <SkillLevelSelect
                                      value={goal.targetSkills[idx]}
                                      minLevel={goal.curSkills[idx]}
                                      maxLevel={tgtMaxSk}
                                      highlightMastery
                                      className="w-[64px]"
                                      ariaLabel={`${sk.type} ${sk.name} 目标等级`}
                                      onChange={(val) =>
                                        mutateGoal(goal.id, (g) => {
                                          const nextTgt = [...g.targetSkills] as [
                                            number,
                                            number,
                                            number,
                                            number,
                                          ];
                                          nextTgt[idx] = val;
                                          return { ...g, targetSkills: nextTgt };
                                        })
                                      }
                                    />
                                  </div>
                                </div>
                              ))}
                            </div>
                          </div>
                        )}

                        {/* 3. Companion Weapon Picker & Tuning Breakthroughs (shared WeaponPicker & StageLevelControl) */}
                        <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2.5">
                          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--ink)]">
                                <Swords className="h-3.5 w-3.5 text-[var(--cat-wp)]" />
                                配套武器
                              </span>
                              {goal.includeWeapon && (
                                <WeaponPicker
                                  operatorName={goal.operatorName}
                                  weaponId={goal.weaponId}
                                  onChange={(wid) =>
                                    mutateGoal(goal.id, (g) => ({
                                      ...g,
                                      weaponId: wid,
                                    }))
                                  }
                                />
                              )}
                            </div>

                            <button
                              type="button"
                              role="switch"
                              aria-label={`同步规划 ${goal.operatorName} 的配套武器`}
                              aria-checked={goal.includeWeapon}
                              onClick={() =>
                                mutateGoal(goal.id, (g) => ({
                                  ...g,
                                  includeWeapon: !g.includeWeapon,
                                }))
                              }
                              className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors ${
                                goal.includeWeapon
                                  ? "bg-[var(--accent-bright)]"
                                  : "bg-[var(--border-strong)]/60"
                              }`}
                            >
                              <span
                                className={`inline-block h-3.5 w-3.5 rounded-full bg-[var(--surface)] shadow-xs transition-transform ${
                                  goal.includeWeapon
                                    ? "translate-x-[18px]"
                                    : "translate-x-[3px]"
                                }`}
                              />
                            </button>
                          </div>

                          {goal.includeWeapon && (
                            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                              <StageLevelControl
                                title="武器当前"
                                stageLabels={BREAK_LABELS}
                                stage={goal.curWeaponBreak}
                                level={goal.curWeaponLevel}
                                tone="current"
                                ariaLabelPrefix={`${goal.operatorName} 武器当前`}
                                onChange={(nextBrk, nextLv) =>
                                  mutateGoal(goal.id, (g) => ({
                                    ...g,
                                    curWeaponBreak: nextBrk,
                                    curWeaponLevel: nextLv,
                                    targetWeaponBreak: Math.max(
                                      g.targetWeaponBreak,
                                      nextBrk
                                    ),
                                    targetWeaponLevel: Math.max(
                                      g.targetWeaponLevel,
                                      nextLv
                                    ),
                                  }))
                                }
                              />

                              <StageLevelControl
                                title="武器目标"
                                stageLabels={BREAK_LABELS}
                                stage={goal.targetWeaponBreak}
                                minStage={goal.curWeaponBreak}
                                level={goal.targetWeaponLevel}
                                minLevel={goal.curWeaponLevel}
                                tone="target"
                                ariaLabelPrefix={`${goal.operatorName} 武器目标`}
                                onChange={(nextBrk, nextLv) =>
                                  mutateGoal(goal.id, (g) => ({
                                    ...g,
                                    targetWeaponBreak: nextBrk,
                                    targetWeaponLevel: nextLv,
                                  }))
                                }
                              />
                            </div>
                          )}
                        </div>

                        {/* 4. Per-Operator Exact Cost & Material Strip */}
                        <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2">
                          <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[11px] tabular-nums text-[var(--ink-muted)]">
                            <span>
                              作战记录{" "}
                              <strong className="text-[var(--ink)]">
                                {formatWan(cost.combatExp)}
                              </strong>
                            </span>
                            <span>
                              认知载体{" "}
                              <strong className="text-[var(--ink)]">
                                {formatWan(cost.cognitiveExp)}
                              </strong>
                            </span>
                            {goal.includeWeapon && (
                              <span>
                                武器经验{" "}
                                <strong className="text-[var(--ink)]">
                                  {formatWan(cost.weaponExp)}
                                </strong>
                              </span>
                            )}
                            <span>
                              折金票{" "}
                              <strong className="text-[var(--ink)]">
                                {formatWan(cost.tcreds)}
                              </strong>
                            </span>
                          </div>

                          {itemEntries.length > 0 && (
                            <div className="flex flex-wrap items-center gap-1.5">
                              {itemEntries.map(([iid, cnt]) => {
                                const meta = PLANNER_CATALOG.items[iid];
                                if (!meta) return null;
                                return (
                                  <span
                                    key={iid}
                                    title={meta.name}
                                    className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 text-[11px] tabular-nums text-[var(--ink-secondary)]"
                                  >
                                    <img
                                      src={meta.icon}
                                      alt={meta.name}
                                      className="h-4 w-4 object-contain"
                                    />
                                    <span className="max-w-20 truncate">{meta.name}</span>
                                    <strong className="text-[var(--ink)]">×{cnt}</strong>
                                  </span>
                                );
                              })}
                            </div>
                          )}
                        </div>
                      </div>
                    )}
                  </section>
                );
              })}
            </div>
          )}
        </div>

        {/* Right Column: Interactive Material Checklist, Inventory Deduction & Dungeon Plan */}
        <aside data-tour="planner-step2" className="lg:col-span-5">
          <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)]">
            {/* Step 2 Header */}
            <header className="flex items-center justify-between gap-2 px-3.5 py-2.5">
              <div className="flex items-center gap-2">
                <span className="inline-flex h-5 w-5 items-center justify-center rounded-full bg-[var(--ink)] text-[11px] font-bold tabular-nums text-[var(--surface)]">
                  2
                </span>
                <h2 className="text-sm font-semibold text-[var(--ink)]">
                  扣减库存与刷本路线
                </h2>
              </div>
              <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                待刷 {missingCount} / {allMaterialRows.length} 项
              </span>
            </header>

            {/* Daily Sanity & Base Output Parameter Bar */}
            <section className="px-3.5 py-2.5 text-xs space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-semibold text-[var(--ink-secondary)]">
                  每日投入理智
                </span>
                <div className="flex items-center gap-1.5">
                  <SegmentedControl
                    value={state.dailySanity}
                    options={SANITY_PRESET_OPTIONS}
                    ariaLabel="每日理智档位"
                    onChange={(val) =>
                      onChangeState((prev) => ({
                        ...prev,
                        dailySanity: Number(val),
                      }))
                    }
                  />
                  <input
                    type="number"
                    min={40}
                    max={2000}
                    step={10}
                    aria-label="自定义每日可用理智"
                    value={state.dailySanity}
                    onChange={(e) =>
                      onChangeState((prev) => ({
                        ...prev,
                        dailySanity: Math.max(40, Number(e.target.value) || 200),
                      }))
                    }
                    className="h-7 w-16 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-right text-xs font-semibold tabular-nums text-[var(--ink)]"
                  />
                </div>
              </div>

              <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-[var(--ink-muted)]">
                <input
                  type="checkbox"
                  checked={state.includeBaseOutput !== false}
                  onChange={(e) =>
                    onChangeState((prev) => ({
                      ...prev,
                      includeBaseOutput: e.target.checked,
                    }))
                  }
                  className="h-3.5 w-3.5 accent-[var(--ink)]"
                />
                <span>毕业耗时计入制造舱经验日产</span>
              </label>
            </section>

            {/* View Switcher & Inventory Actions */}
            <section
              data-tour="planner-views"
              className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5"
            >
              <SegmentedControl
                value={rightTab}
                ariaLabel="清单视图切换"
                options={[
                  {
                    value: "materials",
                    label: `材料与库存 (${missingCount}/${allMaterialRows.length})`,
                  },
                  {
                    value: "dungeons",
                    label: `刷本路线 (${summary.dungeonPlan.length})`,
                  },
                ]}
                onChange={setRightTab}
              />

              {rightTab === "materials" && (
                <div className="flex items-center gap-2.5 text-xs">
                  <label className="inline-flex cursor-pointer items-center gap-1 text-[11px] text-[var(--ink-secondary)]">
                    <input
                      type="checkbox"
                      checked={onlyMissing}
                      onChange={(e) => setOnlyMissing(e.target.checked)}
                      className="h-3.5 w-3.5 accent-[var(--ink)]"
                    />
                    <span>只看未齐</span>
                  </label>
                  {Object.keys(inventory).length > 0 && (
                    <button
                      type="button"
                      onClick={() => onChangeInventory({})}
                      className="text-[11px] text-[var(--ink-muted)] hover:text-[var(--danger)] hover:underline"
                    >
                      清空库存
                    </button>
                  )}
                </div>
              )}
            </section>

            {/* Tab 1: Grouped Material Checklist with Inline Inventory Deduction */}
            {rightTab === "materials" ? (
              allMaterialRows.length === 0 ? (
                <div className="p-8 text-center text-xs text-[var(--ink-muted)]">
                  当前队列暂无材料需求。
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)]">
                  {(
                    [
                      ["经验与折金票", filterRows(summary.materials.currencyExp)],
                      ["帝江号培养舱质料", filterRows(summary.materials.growCabin)],
                      ["协议空间常规素材", filterRows(summary.materials.dungeon)],
                      ["危境首领与专精核心", filterRows(summary.materials.rare)],
                    ] as const
                  ).map(([groupTitle, rows]) => {
                    if (rows.length === 0) return null;
                    return (
                      <div key={groupTitle}>
                        <div className="flex items-center justify-between bg-[var(--surface-subtle)]/75 px-3.5 py-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                          <span>{groupTitle}</span>
                          <span>已有库存</span>
                        </div>
                        <div className="divide-y divide-[var(--border-subtle)]">
                          {rows.map((row) => (
                            <MaterialRow
                              key={row.item.id}
                              row={row}
                              onChangeOwned={updateOwned}
                            />
                          ))}
                        </div>
                      </div>
                    );
                  })}
                  {onlyMissing && missingCount === 0 && (
                    <div className="p-8 text-center text-xs font-medium text-[var(--ok)]">
                      所有目标所需材料均已齐备！
                    </div>
                  )}
                </div>
              )
            ) : (
              /* Tab 2: Actionable Dungeon Farming & Growth Cabin Schedule */
              <div className="divide-y divide-[var(--border-subtle)]">
                {summary.dungeonPlan.length === 0 ? (
                  <div className="p-8 text-center text-xs text-[var(--ink-muted)]">
                    无需刷取任何协议空间或危境首领副本。
                  </div>
                ) : (
                  <div>
                    <div className="grid grid-cols-12 bg-[var(--surface-subtle)]/75 px-3.5 py-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                      <span className="col-span-6">副本名称 / 缺口明细</span>
                      <span className="col-span-3 text-right">推荐把数</span>
                      <span className="col-span-3 text-right">消耗理智</span>
                    </div>
                    <div className="divide-y divide-[var(--border-subtle)]">
                      {summary.dungeonPlan.map((d) => (
                        <div
                          key={d.name}
                          className="grid grid-cols-12 items-center gap-2 px-3.5 py-2.5 text-xs"
                        >
                          <div className="col-span-6 min-w-0">
                            <div className="truncate font-semibold text-[var(--ink)]">
                              {d.name}
                            </div>
                            <div className="truncate text-[11px] text-[var(--ink-muted)]">
                              {d.detail}
                            </div>
                          </div>
                          <div className="col-span-3 text-right font-semibold tabular-nums text-[var(--ink)]">
                            {d.runs} 把
                          </div>
                          <div className="col-span-3 text-right tabular-nums text-[var(--ink-secondary)]">
                            {d.sanity}
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {/* Growth Cabin Summary inside Farming Tab */}
                <div className="p-3.5 space-y-2 text-xs">
                  <div className="flex items-center justify-between font-semibold text-[var(--ink)]">
                    <span>培养舱并行排期</span>
                    <span className="text-[11px] font-normal text-[var(--ink-muted)]">
                      不耗理智 / 随基建并行产出
                    </span>
                  </div>
                  <div className="grid grid-cols-3 gap-2">
                    {(
                      [
                        ["晶植", "crystal", currentGrow.crystal],
                        ["菌类", "fungus", currentGrow.fungus],
                        ["矿物", "mineral", currentGrow.mineral],
                      ] as const
                    ).map(([label, key, plots]) => {
                      const hrs = summary.growBaseHoursByKind[key];
                      const days = summary.growDaysByKind[key];
                      return (
                        <div
                          key={key}
                          className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 px-2.5 py-2"
                        >
                          <div className="flex items-center justify-between text-[11px] text-[var(--ink-muted)]">
                            <span>{label}</span>
                            <span>{plots} 地块</span>
                          </div>
                          <div className="mt-1 font-display-num text-base font-semibold text-[var(--ink)]">
                            {hrs <= 0
                              ? "0 天"
                              : !Number.isFinite(days)
                                ? "未排地块"
                                : `${days.toFixed(1)} 天`}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              </div>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}
