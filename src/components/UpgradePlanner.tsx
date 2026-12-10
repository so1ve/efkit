import { useEffect, useMemo, useState } from "react";
import {
  ArrowRight,
  Plus,
  RotateCcw,
  Search,
  Sparkles,
  Swords,
  Trash2,
} from "lucide-react";
import { CATALOG } from "../lib/game-data";
import {
  computeGoalCost,
  computePlannerSummary,
  createDefaultPlannerState,
  LEVEL_MILESTONES,
  loadPlannerState,
  savePlannerState,
  type PlannerInventory,
  type PlannerState,
  type UpgradeGoal,
} from "../lib/planner-data";
import type { MfgKind, SolveOutput } from "../lib/types";
import { HelpTip } from "./HelpPopover";
import { OperatorAvatar } from "./OperatorAvatar";

interface UpgradePlannerProps {
  scheduleResult: SolveOutput | null;
  currentMfg: [MfgKind, MfgKind];
  solvingSchedule: boolean;
  onApplyRecommendedMfg: (nextMfg: [MfgKind, MfgKind]) => void;
  onGoToDijiang: () => void;
}

function formatWan(val: number): string {
  if (val <= 0) return "0";
  if (val < 10_000) return `${(val / 1000).toFixed(1)}千`;
  return `${(val / 10_000).toFixed(1)}万`;
}

export function UpgradePlanner({
  scheduleResult,
  currentMfg,
  solvingSchedule,
  onApplyRecommendedMfg,
  onGoToDijiang,
}: UpgradePlannerProps) {
  const [state, setState] = useState<PlannerState>(() => loadPlannerState());
  const [search, setSearch] = useState("");
  const [pickerOpen, setPickerOpen] = useState(false);

  useEffect(() => {
    savePlannerState(state);
  }, [state]);

  const baseOpExpDaily = scheduleResult?.production.op_exp_daily ?? 0;
  const baseWpExpDaily = scheduleResult?.production.wp_exp_daily ?? 0;

  const summary = useMemo(
    () => computePlannerSummary(state, baseOpExpDaily, baseWpExpDaily, currentMfg),
    [state, baseOpExpDaily, baseWpExpDaily, currentMfg]
  );

  const existingNames = useMemo(
    () => new Set(state.goals.map((g) => g.operatorName)),
    [state.goals]
  );

  const filteredCatalog = useMemo(() => {
    const q = search.trim().toLowerCase();
    return CATALOG.filter((op) => {
      if (!q) return true;
      return `${op.name} ${op.enName}`.toLowerCase().includes(q);
    });
  }, [search]);

  const addOperatorGoal = (operatorName: string) => {
    const newGoal: UpgradeGoal = {
      id: `goal-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      operatorName,
      curLevel: 1,
      targetLevel: 80,
      includeWeapon: true,
      curWeaponLevel: 1,
      targetWeaponLevel: 80,
    };
    setState((prev) => ({ ...prev, goals: [newGoal, ...prev.goals] }));
    setSearch("");
    setPickerOpen(false);
  };

  const updateGoal = (id: string, patch: Partial<UpgradeGoal>) => {
    setState((prev) => ({
      ...prev,
      goals: prev.goals.map((g) => (g.id === id ? { ...g, ...patch } : g)),
    }));
  };

  const removeGoal = (id: string) => {
    setState((prev) => ({
      ...prev,
      goals: prev.goals.filter((g) => g.id !== id),
    }));
  };

  const updateInventory = (field: keyof PlannerInventory, raw: string) => {
    const num = Math.max(0, Number(raw) || 0);
    setState((prev) => ({
      ...prev,
      inventory: { ...prev.inventory, [field]: num },
    }));
  };

  const mfgModeText =
    currentMfg[0] === currentMfg[1]
      ? currentMfg[0] === "op_exp"
        ? "双干员经验"
        : "双武器经验"
      : "干员经验 + 武器经验";

  return (
    <div className="space-y-4">
      {/* Top 4-column Editorial KPI Strip */}
      <section className="grid grid-cols-2 divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)] [&>*:nth-child(odd)]:border-r [&>*:nth-child(odd)]:border-[var(--border-subtle)] sm:grid-cols-4 sm:divide-x sm:divide-y-0 sm:[&>*:nth-child(odd)]:border-r-0">
        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--accent-bright)" }}
            />
            <span>预计毕业耗时</span>
            <HelpTip title="预计毕业耗时怎么算？">
              <p>
                按你设定的每日理智（默认 200 点）刷取协议空间，并叠加当前帝江号制造舱的每日干员/武器经验产出计算净缺口天数。
              </p>
              <p>
                参考协议空间收益：80 理智约 17 万经验或 3.4 万折金票。
              </p>
            </HelpTip>
          </div>
          <div className="mt-1.5 sm:mt-2 flex items-baseline gap-1 leading-none text-[var(--ink)]">
            <span className="font-display-num text-[24px] sm:text-[28px] font-semibold">
              {summary.withBaseDays.toFixed(1)}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">天</span>
          </div>
          <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
            纯刷本 {summary.pureFarmDays.toFixed(1)} 天
            {summary.daysSaved >= 0.05 && (
              <>
                <span className="mx-1.5 text-[var(--border-strong)]">/</span>
                <span className="text-[var(--ok)]">基建省 {summary.daysSaved.toFixed(1)} 天</span>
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
            干员经验净缺口
          </div>
          <div className="mt-1.5 sm:mt-2 flex items-baseline gap-1 leading-none text-[var(--ink)]">
            <span className="font-display-num text-[24px] sm:text-[28px] font-semibold">
              {(summary.netTotalOpExp / 10_000).toFixed(1)}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">万</span>
          </div>
          <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
            作战 {formatWan(summary.netCombatExp)}
            <span className="mx-1.5 text-[var(--border-strong)]">/</span>
            认知 {formatWan(summary.netCognitiveExp)}
          </div>
        </div>

        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--cat-wp)" }}
            />
            武器经验净缺口
          </div>
          <div className="mt-1.5 sm:mt-2 flex items-baseline gap-1 leading-none text-[var(--ink)]">
            <span className="font-display-num text-[24px] sm:text-[28px] font-semibold">
              {(summary.netWeaponExp / 10_000).toFixed(1)}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">万</span>
          </div>
          <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
            帝江号日产 {(baseWpExpDaily / 10_000).toFixed(2)}万 / 日
          </div>
        </div>

        <div className="px-3.5 py-3 sm:px-5 sm:py-4">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--ink-muted)]">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: "var(--cat-clue)" }}
            />
            折金票净缺口
          </div>
          <div className="mt-1.5 sm:mt-2 flex items-baseline gap-1 leading-none text-[var(--ink)]">
            <span className="font-display-num text-[24px] sm:text-[28px] font-semibold">
              {(summary.netTcreds / 10_000).toFixed(1)}
            </span>
            <span className="text-xs font-semibold text-[var(--ink-secondary)]">万</span>
          </div>
          <div className="mt-1 sm:mt-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
            折合 {Math.ceil(summary.pureFarmSanity)} 总理智
          </div>
        </div>
      </section>

      {/* Live Dijiang Linkage Banner */}
      <section className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-[var(--border)] bg-[var(--surface)] px-4 py-3 text-xs shadow-[inset_3px_0_0_var(--cat-op)]">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
          <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--ink)]">
            <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
            已联动当前帝江号排班（{mfgModeText}）
          </span>
          <span className="tabular-nums text-[var(--ink-muted)]">
            干员经验{" "}
            <strong className="text-[var(--ink)]">
              {(baseOpExpDaily / 10_000).toFixed(2)}万/日
            </strong>
            <span className="mx-1.5 text-[var(--border-strong)]">/</span>
            武器经验{" "}
            <strong className="text-[var(--ink)]">
              {(baseWpExpDaily / 10_000).toFixed(2)}万/日
            </strong>
          </span>
          {summary.baseSavedSanity > 1 && (
            <span className="tabular-nums text-[var(--ok)]">
              本周期累计替你省下约 {Math.round(summary.baseSavedSanity)} 理智
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {summary.recommendedMfg && summary.recommendedLabel && (
            <button
              type="button"
              disabled={solvingSchedule}
              onClick={() => onApplyRecommendedMfg(summary.recommendedMfg!)}
              className="inline-flex h-8 sm:h-7 items-center gap-1.5 rounded-md bg-[var(--accent-bright)] px-3 text-xs font-bold text-[var(--accent-ink)] transition-all hover:brightness-95 disabled:opacity-45"
            >
              <span>一键改制造舱为「{summary.recommendedLabel}」</span>
            </button>
          )}
          <button
            type="button"
            onClick={onGoToDijiang}
            className="inline-flex h-8 sm:h-7 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink)] transition-colors hover:border-[var(--border-strong)]"
          >
            <span>查看帝江号排班</span>
            <ArrowRight className="h-3 w-3" />
          </button>
        </div>
      </section>

      {/* Main 2-column Workspace */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12 lg:gap-5">
        {/* Left Control Rail: Daily Sanity + Inventory */}
        <aside className="lg:col-span-4 xl:col-span-3">
          <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)]">
            {/* Daily Sanity */}
            <section className="p-4 space-y-3">
              <div className="flex items-center justify-between">
                <h2 className="text-[11px] font-semibold uppercase tracking-wider text-[var(--ink-muted)]">
                  每日可用理智
                </h2>
                <span className="font-display-num text-base font-semibold text-[var(--ink)]">
                  {state.dailySanity}
                </span>
              </div>
              <div className="grid grid-cols-3 rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                {[
                  [200, "200 自然"],
                  [240, "240 轻氪"],
                  [320, "320 碎石"],
                ].map(([val, label]) => (
                  <button
                    key={val}
                    type="button"
                    onClick={() =>
                      setState((prev) => ({ ...prev, dailySanity: Number(val) }))
                    }
                    className={`rounded-[2px] py-1.5 sm:py-1 text-xs font-medium transition-colors ${
                      state.dailySanity === val
                        ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs"
                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </section>

            {/* Inventory Deduction */}
            <section className="p-4 space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-1.5">
                  <h2 className="text-[11px] font-semibold uppercase tracking-wider text-[var(--ink-muted)]">
                    已有库存抵扣
                  </h2>
                  <HelpTip title="库存单位说明">
                    <p>
                      所有经验书均按「1 万经验 = 1 个高级经验素材」填写（例如 25 本高级作战记录直接填 25），折金票单位为「万」。
                    </p>
                  </HelpTip>
                </div>
                <button
                  type="button"
                  onClick={() =>
                    setState((prev) => ({
                      ...prev,
                      inventory: {
                        combatExpWan: 0,
                        cognitiveExpWan: 0,
                        weaponExpWan: 0,
                        tcredsWan: 0,
                      },
                    }))
                  }
                  className="text-[11px] text-[var(--ink-muted)] hover:text-[var(--ink)] hover:underline"
                >
                  清零
                </button>
              </div>

              <div className="space-y-2.5 text-xs">
                {(
                  [
                    ["combatExpWan", "作战记录（1–60 级）", "万经验"],
                    ["cognitiveExpWan", "认知载体（61–90 级）", "万经验"],
                    ["weaponExpWan", "武器检查单元", "万经验"],
                    ["tcredsWan", "折金票", "万"],
                  ] as const
                ).map(([field, label, unit]) => (
                  <label
                    key={field}
                    className="flex items-center justify-between gap-2"
                  >
                    <span className="text-[var(--ink-secondary)]">{label}</span>
                    <div className="flex items-center gap-1.5">
                      <input
                        type="number"
                        min={0}
                        step={1}
                        value={state.inventory[field] || ""}
                        placeholder="0"
                        onChange={(e) => updateInventory(field, e.target.value)}
                        className="w-20 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 py-1 text-right text-xs font-semibold tabular-nums text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
                      />
                      <span className="w-10 text-[11px] text-[var(--ink-muted)]">
                        {unit}
                      </span>
                    </div>
                  </label>
                ))}
              </div>
            </section>

            {/* Quick Reset */}
            <section className="p-4 flex items-center justify-between text-xs">
              <span className="text-[var(--ink-muted)]">
                当前队列 {state.goals.length} 项养成目标
              </span>
              <button
                type="button"
                onClick={() => setState(createDefaultPlannerState())}
                className="inline-flex items-center gap-1 text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-3 w-3" />
                恢复示例
              </button>
            </section>
          </div>
        </aside>

        {/* Right Main Column: Upgrade Goal Cards */}
        <div className="space-y-3.5 lg:col-span-8 xl:col-span-9">
          {/* Add Operator Goal Header */}
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--surface)] px-4 py-3">
            <div className="flex items-center gap-2">
              <span
                aria-hidden="true"
                className="h-3.5 w-1 rounded-xs bg-[var(--accent-bright)]"
              />
              <h2 className="text-sm font-semibold text-[var(--ink)]">
                养成队列
              </h2>
              <span className="text-xs text-[var(--ink-muted)]">
                支持 1–90 级分段经验与配套武器同步核算
              </span>
            </div>

            <button
              type="button"
              onClick={() => setPickerOpen((v) => !v)}
              className="inline-flex h-8 sm:h-7 items-center gap-1.5 rounded-md bg-[var(--ink)] px-3 text-xs font-semibold text-[var(--surface)] transition-opacity hover:opacity-90"
            >
              <Plus className="h-3.5 w-3.5" />
              添加干员目标
            </button>
          </div>

          {/* Inline Operator Picker Drawer */}
          {pickerOpen && (
            <section className="rounded-md border border-[var(--accent)] bg-[var(--surface)] p-3.5 space-y-3">
              <div className="relative">
                <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--ink-muted)]" />
                <input
                  type="text"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="搜索干员中文或英文名..."
                  className="w-full rounded border border-[var(--border)] bg-[var(--surface-subtle)] py-1.5 pl-8 pr-3 text-xs text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
                />
              </div>
              <div className="grid max-h-56 grid-cols-2 gap-1.5 overflow-y-auto sm:grid-cols-4 md:grid-cols-5">
                {filteredCatalog.map((op) => {
                  const inList = existingNames.has(op.name);
                  return (
                    <button
                      key={op.id}
                      type="button"
                      onClick={() => addOperatorGoal(op.name)}
                      className={`flex items-center gap-2 rounded-md border px-2 py-1.5 text-left text-xs transition-colors ${
                        inList
                          ? "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:border-[var(--border-strong)]"
                          : "border-[var(--border-subtle)] bg-[var(--surface-raised)] text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                      }`}
                    >
                      <OperatorAvatar name={op.name} size="sm" />
                      <div className="min-w-0 flex-1">
                        <div className="truncate font-medium">{op.name}</div>
                        <div className="text-[10px] text-[var(--ink-muted)]">
                          {op.rarity}★{inList ? " 已在队列" : ""}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          {/* Goal Cards */}
          {state.goals.length === 0 ? (
            <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-10 text-center text-xs text-[var(--ink-muted)]">
              队列为空，点击右上角「添加干员目标」选择想培养的干员与配套武器。
            </div>
          ) : (
            <div className="space-y-3">
              {state.goals.map((goal) => {
                const cost = computeGoalCost(goal);
                return (
                  <section
                    key={goal.id}
                    className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]"
                  >
                    <header className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2.5 sm:px-5 sm:py-3">
                      <div className="flex items-center gap-2.5">
                        <OperatorAvatar name={goal.operatorName} size="md" />
                        <div>
                          <div className="flex items-center gap-2">
                            <h3 className="text-sm font-semibold text-[var(--ink)]">
                              {goal.operatorName}
                            </h3>
                            <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                              Lv.{goal.curLevel} → Lv.{goal.targetLevel}
                            </span>
                            {goal.includeWeapon && (
                              <span className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium tabular-nums text-[var(--ink-muted)]">
                                <Swords className="h-3 w-3 text-[var(--cat-wp)]" />
                                Lv.{goal.curWeaponLevel} → Lv.{goal.targetWeaponLevel}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex items-center gap-3">
                        <span className="text-xs tabular-nums text-[var(--ink-muted)]">
                          约{" "}
                          <strong className="font-display-num text-base font-semibold text-[var(--ink)]">
                            {Math.ceil(cost.sanityEquiv)}
                          </strong>{" "}
                          理智
                        </span>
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

                    <div className="divide-y divide-[var(--border-subtle)] px-3.5 py-3 sm:px-5 sm:py-3.5 space-y-3">
                      {/* Operator Level Controls */}
                      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                        <div className="flex items-center justify-between gap-2 text-xs">
                          <span className="shrink-0 font-medium text-[var(--ink-muted)]">
                            干员当前
                          </span>
                          <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                            {LEVEL_MILESTONES.map((lv) => (
                              <button
                                key={lv}
                                type="button"
                                onClick={() =>
                                  updateGoal(goal.id, {
                                    curLevel: lv,
                                    targetLevel: Math.max(goal.targetLevel, lv),
                                  })
                                }
                                className={`min-w-[30px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                                  goal.curLevel === lv
                                    ? "bg-[var(--ink)] text-[var(--surface)]"
                                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                                }`}
                              >
                                {lv}
                              </button>
                            ))}
                          </div>
                        </div>

                        <div className="flex items-center justify-between gap-2 text-xs">
                          <span className="shrink-0 font-medium text-[var(--ink-muted)]">
                            干员目标
                          </span>
                          <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                            {LEVEL_MILESTONES.map((lv) => (
                              <button
                                key={lv}
                                type="button"
                                disabled={lv < goal.curLevel}
                                onClick={() =>
                                  updateGoal(goal.id, { targetLevel: lv })
                                }
                                className={`min-w-[30px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors disabled:opacity-25 ${
                                  goal.targetLevel === lv
                                    ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                                }`}
                              >
                                {lv}
                              </button>
                            ))}
                          </div>
                        </div>
                      </div>

                      {/* Companion Weapon Controls */}
                      <div className="pt-3 space-y-2.5">
                        <div className="flex items-center justify-between text-xs">
                          <span className="inline-flex items-center gap-1.5 font-medium text-[var(--ink)]">
                            <Swords className="h-3.5 w-3.5 text-[var(--cat-wp)]" />
                            同步规划配套武器
                          </span>
                          <button
                            type="button"
                            role="switch"
                            aria-label={`同步规划 ${goal.operatorName} 的配套武器`}
                            aria-checked={goal.includeWeapon}
                            onClick={() =>
                              updateGoal(goal.id, { includeWeapon: !goal.includeWeapon })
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
                            <div className="flex items-center justify-between gap-2 text-xs">
                              <span className="shrink-0 font-medium text-[var(--ink-muted)]">
                                武器当前
                              </span>
                              <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                                {LEVEL_MILESTONES.map((lv) => (
                                  <button
                                    key={lv}
                                    type="button"
                                    onClick={() =>
                                      updateGoal(goal.id, {
                                        curWeaponLevel: lv,
                                        targetWeaponLevel: Math.max(
                                          goal.targetWeaponLevel,
                                          lv
                                        ),
                                      })
                                    }
                                    className={`min-w-[30px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                                      goal.curWeaponLevel === lv
                                        ? "bg-[var(--ink)] text-[var(--surface)]"
                                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                                    }`}
                                  >
                                    {lv}
                                  </button>
                                ))}
                              </div>
                            </div>

                            <div className="flex items-center justify-between gap-2 text-xs">
                              <span className="shrink-0 font-medium text-[var(--ink-muted)]">
                                武器目标
                              </span>
                              <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
                                {LEVEL_MILESTONES.map((lv) => (
                                  <button
                                    key={lv}
                                    type="button"
                                    disabled={lv < goal.curWeaponLevel}
                                    onClick={() =>
                                      updateGoal(goal.id, { targetWeaponLevel: lv })
                                    }
                                    className={`min-w-[30px] rounded-[2px] px-1.5 py-1 sm:py-0.5 text-[11px] font-semibold tabular-nums transition-colors disabled:opacity-25 ${
                                      goal.targetWeaponLevel === lv
                                        ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                                        : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                                    }`}
                                  >
                                    {lv}
                                  </button>
                                ))}
                              </div>
                            </div>
                          </div>
                        )}
                      </div>

                      {/* Cost Summary Row */}
                      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 pt-2.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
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
                    </div>
                  </section>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
