import { useMemo } from "react";
import {
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  formatSpBars,
  RESISTANCE_GRADES,
  resistanceToGrade,
  type CombatElement,
  type CombatPlannerState,
  type EnemyTargetConfig,
  type TierSolutionReport,
} from "../lib/combat";
import { EnemyAvatar, resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  LevelInput,
  SelectMenu,
} from "./OperatorControls";

const ELEMENTS: readonly CombatElement[] = [
  "Physical",
  "Fire",
  "Pulse",
  "Cryst",
  "Natural",
];

export function CombatAnalyticsPanel({
  state,
  solution,
  onChangeTarget,
}: {
  state: CombatPlannerState;
  solution: TierSolutionReport;
  onChangeTarget: (nextTarget: EnemyTargetConfig) => void;
}) {
  const enemyOptions = useMemo(
    () =>
      COMBAT_CATALOG.enemies.map((e) => ({
        value: e.id,
        label: `${
          e.tier === "boss"
            ? "[首领] "
            : e.tier === "dummy"
              ? "[木桩] "
              : "[精英] "
        }${e.name}`,
        icon: resolveEnemyAvatar(e.id),
      })),
    []
  );

  const selectedEnemy = useMemo(
    () =>
      COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId) ??
      COMBAT_CATALOG.enemies[0],
    [state.target.enemyId]
  );

  const enemyMaxHp = useMemo(() => {
    const lvIdx = Math.max(
      0,
      Math.min(selectedEnemy.hpByLevel.length - 1, Math.round(state.target.level) - 1)
    );
    return selectedEnemy.hpByLevel[lvIdx] ?? 1_500_000;
  }, [selectedEnemy, state.target.level]);

  const handleSelectEnemy = (enemyId: string) => {
    const found =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ??
      COMBAT_CATALOG.enemies[0];
    onChangeTarget({
      ...state.target,
      enemyId: found.id,
      def: found.def,
      poise: found.poise,
      res: { ...found.res },
    });
  };

  const handleApplyUniformGrade = (resVal: number) => {
    onChangeTarget({
      ...state.target,
      res: {
        Physical: resVal,
        Fire: resVal,
        Pulse: resVal,
        Cryst: resVal,
        Natural: resVal,
      },
    });
  };

  return (
    <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-2">
      {/* 1. Target Boss, Level & 5-Element Resistance Panel */}
      <section
        data-tour="combat-target"
        className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4"
      >
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          <div className="flex items-center gap-2">
            <EnemyAvatar
              enemyId={selectedEnemy.id}
              name={selectedEnemy.name}
              size="sm"
            />
            <h2 className="text-sm font-bold text-[var(--ink)]">
              靶场首领与抗性配置
            </h2>
          </div>
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs tabular-nums text-[var(--ink-muted)]">
            <span className="whitespace-nowrap">
              生命 {formatWan(enemyMaxHp)}
            </span>
            <span className="whitespace-nowrap">
              防御 {state.target.def}
            </span>
          </div>
        </div>

        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          <SelectMenu
            value={state.target.enemyId}
            options={enemyOptions}
            ariaLabel="选择测试首领或靶桩"
            surface="subtle"
            className="min-w-[180px] flex-1"
            onChange={handleSelectEnemy}
          />
          <LevelInput
            value={state.target.level}
            min={1}
            max={90}
            surface="subtle"
            ariaLabel="敌方等级"
            onChange={(level) => onChangeTarget({ ...state.target, level })}
          />
          <button
            type="button"
            onClick={() =>
              onChangeTarget({
                ...state.target,
                def: selectedEnemy.def,
                poise: selectedEnemy.poise,
                res: { ...selectedEnemy.res },
              })
            }
            className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            原生抗性
          </button>
        </div>

        <div className="mt-2 flex flex-wrap items-center gap-1">
          <span className="mr-1 text-[11px] text-[var(--ink-muted)]">
            抗性档位：
          </span>
          {RESISTANCE_GRADES.map((g) => {
            const isUniform = ELEMENTS.every(
              (el) => state.target.res[el] === g.value
            );
            return (
              <button
                key={g.grade}
                type="button"
                onClick={() => handleApplyUniformGrade(g.value)}
                className={`rounded border px-1.5 py-0.5 text-[11px] font-semibold transition-colors ${
                  isUniform
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                {g.label}
              </button>
            );
          })}
        </div>

        <div className="mt-2.5 grid grid-cols-3 gap-1.5 text-xs tabular-nums sm:grid-cols-5">
          {ELEMENTS.map((el) => {
            const val = state.target.res[el];
            const grade = resistanceToGrade(val);
            return (
              <label
                key={el}
                className="flex flex-col gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-1.5"
              >
                <div className="flex items-center justify-between text-[10.5px] sm:text-[10px]">
                  <span
                    className="font-bold"
                    style={{ color: ELEMENT_COLORS[el] }}
                  >
                    {ELEMENT_LABELS[el]}
                  </span>
                  <span className="text-[var(--ink-muted)]">{grade}</span>
                </div>
                <input
                  type="number"
                  min={-80}
                  max={90}
                  step={5}
                  value={val}
                  aria-label={`${ELEMENT_LABELS[el]}抗性`}
                  onChange={(e) =>
                    onChangeTarget({
                      ...state.target,
                      res: {
                        ...state.target.res,
                        [el]: Math.max(
                          -80,
                          Math.min(90, Number(e.target.value) || 0)
                        ),
                      },
                    })
                  }
                  className="h-7 w-full rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-right font-display-num text-xs font-bold text-[var(--ink)] focus:outline-none sm:h-6 sm:px-1"
                />
              </label>
            );
          })}
        </div>

        {solution.resistanceCurve.length > 0 && (
          <div className="mt-3 border-t border-[var(--border-subtle)] pt-2.5">
            <div className="mb-1.5 text-xs font-bold text-[var(--ink)]">
              跨抗性秒伤曲线
            </div>
            <div className="grid grid-cols-3 gap-1.5 text-[11px] tabular-nums sm:grid-cols-6">
              {solution.resistanceCurve.map((r) => (
                <div
                  key={r.grade}
                  className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-1.5 text-center"
                >
                  <div className="text-[10px] font-semibold text-[var(--ink-muted)]">
                    {r.grade} ({r.resValue > 0 ? `+${r.resValue}` : r.resValue})
                  </div>
                  <div className="mt-0.5 font-display-num text-xs font-bold text-[var(--ink)]">
                    {formatWan(r.elapsedDps)}/s
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </section>

      {/* 2. Squad Contribution & Resource Economy Breakdown */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          <h2 className="text-sm font-bold text-[var(--ink)]">
            干员输出占比与资源循环统计
          </h2>
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs tabular-nums text-[var(--ink-muted)]">
            <span className="whitespace-nowrap">
              总耗技 {formatSpBars(solution.spConsumedTotal)}
            </span>
            <span className="whitespace-nowrap">
              总回技 {formatSpBars(solution.spRecoveredTotal)}
            </span>
            {solution.spOverflowTotal > 5 && (
              <span className="whitespace-nowrap">
                溢出 {formatSpBars(solution.spOverflowTotal)}
              </span>
            )}
          </div>
        </div>

        <div className="mt-3 space-y-2.5 text-xs tabular-nums">
          {solution.byOperator.map((opRow) => (
            <div
              key={`contrib-${opRow.slot}-${opRow.operatorName}`}
              className="space-y-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2"
            >
              <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5">
                <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                  <OperatorAvatar name={opRow.operatorName} size="xs" />
                  <span className="font-bold text-[var(--ink)]">
                    {opRow.operatorName}
                  </span>
                  <span className="text-[10px] text-[var(--ink-muted)]">
                    重击 {opRow.attackChains} / 战技 {opRow.battleCasts} / 连携{" "}
                    {opRow.comboCasts} / 终结 {opRow.ultCasts}
                  </span>
                </div>
                <div className="flex shrink-0 items-baseline gap-1.5">
                  <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                    {formatWan(opRow.totalDamage)}
                  </span>
                  <span className="font-display-num text-xs font-semibold text-[var(--ink-secondary)]">
                    ({opRow.sharePct.toFixed(1)}%)
                  </span>
                </div>
              </div>

              <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--surface)]">
                <div
                  style={{
                    width: `${Math.max(2, Math.min(100, opRow.sharePct))}%`,
                    backgroundColor: ELEMENT_COLORS[opRow.element],
                  }}
                  className="h-full rounded-full"
                />
              </div>

              <div className="flex flex-wrap gap-3 text-[10px] text-[var(--ink-muted)]">
                <span>直伤 {formatWan(opRow.directDamage)}</span>
                {opRow.reactionDamage > 0 && (
                  <span>反应/异常 {formatWan(opRow.reactionDamage)}</span>
                )}
                {opRow.trueDamage > 0 && (
                  <span>记录真伤 {formatWan(opRow.trueDamage)}</span>
                )}
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
