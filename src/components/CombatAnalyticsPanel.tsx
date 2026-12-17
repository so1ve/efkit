import { useMemo } from "react";
import { AlertTriangle, ArrowRight, CheckCircle2, Shield, Sparkles } from "lucide-react";
import {
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  RESISTANCE_GRADES,
  resistanceToGrade,
  resolvePrimaryCarryLoadout,
  type CombatElement,
  type CombatPlannerState,
  type EnemyTargetConfig,
  type SquadSynergyReport,
  type StartMode,
} from "../lib/combat-data";
import type { FullCombatEvaluation } from "../lib/combat-simulator";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  LevelInput,
  SelectMenu,
  SlashDivider,
} from "./OperatorControls";

const ELEMENTS: readonly CombatElement[] = [
  "Physical",
  "Fire",
  "Pulse",
  "Cryst",
  "Natural",
];

function stripInterpunct(s: string): string {
  return s.replace(/\u00b7/g, " ");
}

export function CombatAnalyticsPanel({
  state,
  evaluation,
  synergy,
  onChangeTarget,
  onChangeStartMode,
  onApplySquadPatch,
}: {
  state: CombatPlannerState;
  evaluation: FullCombatEvaluation;
  synergy: SquadSynergyReport;
  onChangeTarget: (nextTarget: EnemyTargetConfig) => void;
  onChangeStartMode: (nextMode: StartMode) => void;
  onApplySquadPatch: (
    nextSquad: CombatPlannerState["squad"],
    label: string
  ) => void;
}) {
  const enemyOptions = useMemo(
    () =>
      COMBAT_CATALOG.enemies.map((e) => ({
        value: e.id,
        label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${stripInterpunct(e.name)}`,
      })),
    []
  );

  const selectedEnemy = useMemo(
    () =>
      COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId) ??
      COMBAT_CATALOG.enemies[0],
    [state.target.enemyId]
  );

  const { primary, coldResult, hotResult, resistanceMatrix } = evaluation;
  const mainOpName = resolvePrimaryCarryLoadout(state.squad).operatorName;

  const handleSelectEnemy = (enemyId: string) => {
    const found =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ??
      COMBAT_CATALOG.enemies[0];
    onChangeTarget({
      ...state.target,
      enemyId: found.id,
      def: found.def,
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
    <div className="space-y-4">
      {/* 1. Target Boss, Level & 5-Element Resistance Panel */}
      <section
        data-tour="combat-target"
        className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4"
      >
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          <div className="flex items-center gap-1.5">
            <Shield className="h-4 w-4 text-[var(--ink-muted)]" />
            <h2 className="text-sm font-bold text-[var(--ink)]">
              靶场首领与抗性配置
            </h2>
          </div>
          <span className="text-xs tabular-nums text-[var(--ink-muted)]">
            生命 {formatWan(primary.enemyMaxHp)}
            <SlashDivider />
            防御 {state.target.def}
          </span>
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
                res: { ...selectedEnemy.res },
              })
            }
            className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            原生抗性
          </button>
        </div>

        {/* Quick 1-Click Uniform Resistance Grade Pills */}
        <div className="mt-2 flex flex-wrap items-center gap-1">
          <span className="mr-1 text-[11px] text-[var(--ink-muted)]">
            抗性档位：
          </span>
          {RESISTANCE_GRADES.map((g) => {
            const allMatch = ELEMENTS.every(
              (el) => state.target.res[el] === g.value
            );
            return (
              <button
                key={g.grade}
                type="button"
                onClick={() => handleApplyUniformGrade(g.value)}
                className={`rounded border px-1.5 py-0.5 text-[11px] font-semibold tabular-nums transition-colors ${
                  allMatch
                    ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                {g.grade} ({g.value})
              </button>
            );
          })}
        </div>

        {/* 5-Element Individual Resistance Inputs */}
        <div className="mt-2.5 grid grid-cols-5 gap-1.5">
          {ELEMENTS.map((el) => {
            const val = state.target.res[el];
            const grade = resistanceToGrade(val);
            const multPct = Math.round(
              Math.max(0.1, 1 - Math.min(90, val) / 100) * 100
            );
            return (
              <div
                key={el}
                className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/70 p-1.5 text-center"
              >
                <div
                  className="text-[11px] font-bold"
                  style={{ color: ELEMENT_COLORS[el] }}
                >
                  {ELEMENT_LABELS[el]}
                </div>
                <input
                  type="number"
                  min={-80}
                  max={90}
                  value={val}
                  aria-label={`${ELEMENT_LABELS[el]}抗性`}
                  onChange={(e) => {
                    const nextVal = Math.max(
                      -80,
                      Math.min(90, Number(e.target.value) || 0)
                    );
                    onChangeTarget({
                      ...state.target,
                      res: { ...state.target.res, [el]: nextVal },
                    });
                  }}
                  className="mt-0.5 w-full rounded border border-[var(--border)] bg-[var(--surface)] py-0.5 text-center text-xs font-bold tabular-nums text-[var(--ink)]"
                />
                <div className="mt-0.5 text-[10px] tabular-nums text-[var(--ink-muted)]">
                  {grade} / {multPct}%
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* 2. Cold Start vs Hot Start & Per-Operator 5-Dimension Breakdown */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          <h2 className="text-sm font-bold text-[var(--ink)]">
            多维输出评估（冷启动 vs 热启动）
          </h2>
          <span className="text-[11px] text-[var(--ink-muted)]">
            点击行可切换主视角
          </span>
        </div>

        {/* Dual-Axis (Charge vs Burst) & Cold vs Hot Comparison Table */}
        <div className="mt-2.5 overflow-x-auto">
          <table className="w-full border-collapse text-xs tabular-nums">
            <thead>
              <tr className="border-b border-[var(--border-subtle)] text-left text-[11px] text-[var(--ink-muted)]">
                <th className="py-1.5 font-medium">工况 / 轴段拆解</th>
                <th className="py-1.5 text-right font-medium">轴段时长</th>
                <th className="py-1.5 text-right font-medium">轴段总伤</th>
                <th className="py-1.5 text-right font-medium">轴段 DPS</th>
                <th className="py-1.5 text-right font-medium">满能/击杀</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              <tr
                onClick={() => onChangeStartMode("cold")}
                className={`cursor-pointer transition-colors ${
                  state.startMode === "cold"
                    ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                    : "text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <td className="py-1.5 pr-2">冷启动 全轮 (充能+爆发)</td>
                <td className="py-1.5 text-right">
                  {coldResult.durationSeconds.toFixed(1)}s
                </td>
                <td className="py-1.5 text-right font-display-num text-sm font-bold">
                  {formatWan(coldResult.totalDamage)}
                </td>
                <td className="py-1.5 text-right font-display-num text-sm font-bold">
                  {formatWan(coldResult.dps)}/s
                </td>
                <td className="py-1.5 text-right">
                  {coldResult.ultReadyTimeByOp[mainOpName] != null
                    ? `${coldResult.ultReadyTimeByOp[mainOpName]!.toFixed(1)}s满`
                    : "未满"}
                </td>
              </tr>
              <tr className="text-[11px] text-[var(--ink-secondary)]">
                <td className="py-1.5 pl-3 text-[var(--cat-op)]">
                  └ 充能轴 (蓄能循环)
                </td>
                <td className="py-1.5 text-right">
                  {coldResult.chargeAxis.durationSeconds.toFixed(1)}s
                </td>
                <td className="py-1.5 text-right">
                  {formatWan(coldResult.chargeAxis.totalDamage)}
                </td>
                <td className="py-1.5 text-right font-semibold">
                  {formatWan(coldResult.chargeAxis.dps)}/s
                </td>
                <td className="py-1.5 text-right">
                  占比 {coldResult.chargeAxis.damageSharePct.toFixed(0)}%
                </td>
              </tr>
              <tr className="text-[11px] text-[var(--ink-secondary)]">
                <td className="py-1.5 pl-3 font-semibold text-[var(--warn)]">
                  └ 爆发轴 (铺垫+倾泻)
                </td>
                <td className="py-1.5 text-right">
                  {coldResult.burstAxis.durationSeconds.toFixed(1)}s
                </td>
                <td className="py-1.5 text-right font-semibold text-[var(--ink)]">
                  {formatWan(coldResult.burstAxis.totalDamage)}
                </td>
                <td className="py-1.5 text-right font-bold text-[var(--ok)]">
                  {formatWan(coldResult.burstAxis.dps)}/s
                </td>
                <td className="py-1.5 text-right font-semibold text-[var(--ok)]">
                  占比 {coldResult.burstAxis.damageSharePct.toFixed(0)}%
                </td>
              </tr>
              <tr
                onClick={() => onChangeStartMode("hot")}
                className={`cursor-pointer transition-colors ${
                  state.startMode === "hot"
                    ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                    : "text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <td className="py-1.5 pr-2">热启动 (满能直入爆发轴)</td>
                <td className="py-1.5 text-right">
                  {hotResult.durationSeconds.toFixed(1)}s
                </td>
                <td className="py-1.5 text-right font-display-num text-sm font-bold">
                  {formatWan(hotResult.totalDamage)}
                </td>
                <td className="py-1.5 text-right font-display-num text-sm font-bold">
                  {formatWan(hotResult.dps)}/s
                </td>
                <td className="py-1.5 text-right">
                  {Number.isFinite(hotResult.estimatedTtkSeconds)
                    ? `TTK ${hotResult.estimatedTtkSeconds.toFixed(1)}s`
                    : "—"}
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        {/* Per-Operator 5-Part Stacked Damage Contribution */}
        <div className="mt-3.5 space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
            <span className="font-semibold text-[var(--ink-secondary)]">
              干员五维伤害拆解（当前：
              {state.startMode === "hot" ? "热启动" : "冷启动"}）
            </span>
            <div className="flex flex-wrap items-center gap-2 text-[10px] text-[var(--ink-muted)]">
              <span className="inline-flex items-center gap-1">
                <span className="h-2 w-2 rounded-xs bg-[var(--ink-muted)]" />
                普攻/下落
              </span>
              <span className="inline-flex items-center gap-1">
                <span className="h-2 w-2 rounded-xs bg-[var(--cat-op)]" />
                战技
              </span>
              <span className="inline-flex items-center gap-1">
                <span className="h-2 w-2 rounded-xs bg-[var(--cat-grow)]" />
                连携
              </span>
              <span className="inline-flex items-center gap-1">
                <span className="h-2 w-2 rounded-xs bg-[var(--accent)]" />
                终结/二段
              </span>
              <span className="inline-flex items-center gap-1">
                <span className="h-2 w-2 rounded-xs bg-[var(--cat-wp)]" />
                爆发/异常
              </span>
            </div>
          </div>

          {primary.byOperator.map((c) => {
            const tot = Math.max(1, c.totalDamage);
            const pAtk = (c.attackAndFinisherDmg / tot) * 100;
            const pBat = (c.battleSkillDmg / tot) * 100;
            const pCmb = (c.comboSkillDmg / tot) * 100;
            const pUlt = (c.ultSkillDmg / tot) * 100;
            const pRxn = (c.reactionDmg / tot) * 100;
            const readyAt = primary.ultReadyTimeByOp[c.operatorName];
            const overflow = primary.ultOverflowPctByOp[c.operatorName] ?? 0;

            return (
              <div
                key={c.operatorName}
                className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 p-2 text-xs"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <OperatorAvatar name={c.operatorName} size="sm" />
                    <span className="font-bold text-[var(--ink)]">
                      {c.operatorName}
                    </span>
                    <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                      战{c.casts.battle} / 连{c.casts.combo} / 终{c.casts.ult}
                    </span>
                  </div>
                  <div className="text-right tabular-nums">
                    <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                      {formatWan(c.totalDamage)}
                    </span>
                    <span className="ml-1.5 text-[11px] font-semibold text-[var(--ink-secondary)]">
                      ({c.sharePct.toFixed(1)}%)
                    </span>
                  </div>
                </div>

                {/* 5-Segment Stacked Bar */}
                <div className="mt-1.5 flex h-2 w-full overflow-hidden rounded-full bg-[var(--border)]">
                  {pAtk > 0 && (
                    <div
                      style={{ width: `${pAtk}%` }}
                      className="bg-[var(--ink-muted)]"
                      title={`普攻/下落/处决 ${formatWan(c.attackAndFinisherDmg)}`}
                    />
                  )}
                  {pBat > 0 && (
                    <div
                      style={{ width: `${pBat}%` }}
                      className="bg-[var(--cat-op)]"
                      title={`战技 ${formatWan(c.battleSkillDmg)}`}
                    />
                  )}
                  {pCmb > 0 && (
                    <div
                      style={{ width: `${pCmb}%` }}
                      className="bg-[var(--cat-grow)]"
                      title={`连携技 ${formatWan(c.comboSkillDmg)}`}
                    />
                  )}
                  {pUlt > 0 && (
                    <div
                      style={{ width: `${pUlt}%` }}
                      className="bg-[var(--accent)]"
                      title={`终结技与二段结算 ${formatWan(c.ultSkillDmg)}`}
                    />
                  )}
                  {pRxn > 0 && (
                    <div
                      style={{ width: `${pRxn}%` }}
                      className="bg-[var(--cat-wp)]"
                      title={`法术爆发与异常反应 ${formatWan(c.reactionDmg)}`}
                    />
                  )}
                </div>

                <div className="mt-1 flex flex-wrap items-center justify-between gap-2 text-[10px] tabular-nums text-[var(--ink-muted)]">
                  <span>
                    个人秒伤 {formatWan(c.personalDps)}/s
                    <SlashDivider />
                    充能 {(c.ultChargeEff * 100).toFixed(1)}%
                    {state.startMode === "cold" && (
                      <>
                        {" "}
                        (阈值{" "}
                        {(
                          (primary.requiredChargeEffByOp[c.operatorName] ??
                            1.0) * 100
                        ).toFixed(1)}
                        %)
                      </>
                    )}
                  </span>
                  <span>
                    {state.startMode === "cold"
                      ? readyAt != null
                        ? `满能 ${readyAt.toFixed(1)}s (溢出 ${overflow.toFixed(1)}%)`
                        : "本轮未满能"
                      : "满能进战"}
                  </span>
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* 3. Synergy Closed-Loop Topology, Anti-Synergy Diagnostics & Build Predictor */}
      <section
        data-tour="combat-synergy"
        className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4"
      >
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          <h2 className="text-sm font-bold text-[var(--ink)]">
            循环自洽度与站位/进阶玩法预测
          </h2>
          <span
            className={`rounded px-2 py-0.5 text-xs font-bold tabular-nums ${
              synergy.closedLoopScore >= 82 && synergy.conflicts.length === 0
                ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                : "bg-[var(--warn-bg)] text-[var(--warn)]"
            }`}
          >
            自洽度 {synergy.closedLoopScore}%
          </span>
        </div>

        <p className="mt-2 text-xs text-[var(--ink-secondary)]">
          {stripInterpunct(synergy.loopSummary)}
        </p>

        {/* 4-Dimension Sub-Score Breakdown */}
        <div className="mt-2 grid grid-cols-2 gap-1.5 sm:grid-cols-4">
          {synergy.dimensionScores.map((dim) => {
            const pct = Math.round((dim.score / Math.max(1, dim.max)) * 100);
            return (
              <div
                key={dim.label}
                className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/70 px-2 py-1.5 text-[11px]"
              >
                <div className="flex items-center justify-between tabular-nums">
                  <span className="text-[var(--ink-muted)]">{dim.label}</span>
                  <span className="font-bold text-[var(--ink)]">
                    {dim.score}/{dim.max}
                  </span>
                </div>
                <div className="mt-1 h-1 w-full overflow-hidden rounded-full bg-[var(--border)]">
                  <div
                    className={`h-full ${
                      pct >= 78
                        ? "bg-[var(--ok)]"
                        : pct >= 50
                          ? "bg-[var(--accent-bright)]"
                          : "bg-[var(--warn)]"
                    }`}
                    style={{ width: `${pct}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>

        {/* Station / Element Pollution Conflict Diagnostics */}
        {synergy.conflicts.length > 0 && (
          <div className="mt-2.5 space-y-1.5">
            {synergy.conflicts.map((conf) => (
              <div
                key={conf.title}
                className="rounded border border-[var(--warn)]/45 bg-[var(--warn-bg)] px-2.5 py-2 text-xs text-[var(--warn)]"
              >
                <div className="flex items-center gap-1.5 font-bold">
                  <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                  <span>{stripInterpunct(conf.title)}</span>
                </div>
                <p className="mt-1 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
                  {stripInterpunct(conf.detail)}
                </p>
              </div>
            ))}
          </div>
        )}

        {/* Unmet Combo Warnings */}
        {synergy.unmetTriggers.length > 0 && (
          <div className="mt-2 space-y-1">
            {synergy.unmetTriggers.map((u) => (
              <div
                key={u.operatorName}
                className="flex items-start gap-2 rounded border border-[var(--warn)]/35 bg-[var(--warn-bg)] px-2.5 py-1.5 text-xs text-[var(--warn)]"
              >
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span>
                  <strong>{u.operatorName}</strong> 连携断链：
                  {stripInterpunct(u.reason)}
                </span>
              </div>
            ))}
          </div>
        )}

        {/* Directed Trigger Edges */}
        <div className="mt-2.5 max-h-44 space-y-1 overflow-y-auto pr-0.5">
          {synergy.edges.map((edge, idx) => (
            <div
              key={`${edge.from}-${edge.to}-${idx}`}
              className="flex items-center gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 px-2 py-1 text-[11px]"
            >
              <OperatorAvatar name={edge.from} size="xs" />
              <span className="shrink-0 font-semibold text-[var(--ink)]">
                {edge.from}
              </span>
              <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
              <OperatorAvatar name={edge.to} size="xs" />
              <span className="shrink-0 font-semibold text-[var(--ink)]">
                {edge.to}
              </span>
              <SlashDivider />
              <span className="min-w-0 truncate text-[var(--ink-secondary)]">
                {stripInterpunct(edge.via)}
              </span>
            </div>
          ))}
        </div>

        {/* Off-Meta & Emergent Build Cards */}
        {synergy.predictions.length > 0 && (
          <div className="mt-3 space-y-2 border-t border-[var(--border-subtle)] pt-3">
            {synergy.predictions.map((pred) => (
              <div
                key={pred.id}
                className={`rounded border p-2.5 text-xs ${
                  pred.active
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/45"
                    : "border-[var(--border)] bg-[var(--surface-subtle)]/55"
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <OperatorAvatar name={pred.operatorName} size="xs" />
                    <span className="font-bold text-[var(--ink)]">
                      {stripInterpunct(pred.title)}
                    </span>
                  </div>
                  <span
                    className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-bold ${
                      pred.active
                        ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                        : "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                    }`}
                  >
                    {pred.active ? (
                      <CheckCircle2 className="h-3 w-3" />
                    ) : (
                      <Sparkles className="h-3 w-3" />
                    )}
                    {pred.badge}
                  </span>
                </div>
                <p className="mt-1.5 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
                  {stripInterpunct(pred.summary)}
                </p>
                {(!pred.active || Boolean(pred.actionLabel)) && (
                  <div className="mt-2 flex justify-end">
                    <button
                      type="button"
                      onClick={() =>
                        onApplySquadPatch(
                          pred.applyPatch(state.squad),
                          stripInterpunct(pred.title)
                        )
                      }
                      className="inline-flex h-7 items-center gap-1 rounded bg-[var(--ink)] px-2.5 text-[11px] font-semibold text-[var(--surface)] transition-opacity hover:opacity-90"
                    >
                      <Sparkles className="h-3 w-3 text-[var(--accent-bright)]" />
                      {pred.actionLabel ?? "一键应用此构筑"}
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      {/* 4. 6-Tier Resistance Sensitivity & Shred Value Matrix */}
      <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4">
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
          <h2 className="text-sm font-bold text-[var(--ink)]">
            六档抗性敏感度与减抗收益矩阵
          </h2>
          <span className="text-[11px] text-[var(--ink-muted)]">
            对比腐蚀 / 无视抗性收益
          </span>
        </div>

        <div className="mt-2.5 overflow-x-auto">
          <table className="w-full border-collapse text-xs tabular-nums">
            <thead>
              <tr className="border-b border-[var(--border-subtle)] text-left text-[11px] text-[var(--ink-muted)]">
                <th className="py-1.5 font-medium">抗性档位</th>
                <th className="py-1.5 text-right font-medium">本队总伤</th>
                <th className="py-1.5 text-right font-medium">团队 DPS</th>
                <th className="py-1.5 text-right font-medium">D级保持率</th>
                <th className="py-1.5 text-right font-medium">减抗提伤</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {resistanceMatrix.map((row) => (
                <tr
                  key={row.grade}
                  onClick={() => handleApplyUniformGrade(row.resValue)}
                  className="cursor-pointer text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)]"
                >
                  <td className="py-1.5 font-semibold text-[var(--ink)]">
                    {row.label}
                  </td>
                  <td className="py-1.5 text-right font-medium">
                    {formatWan(row.totalDamage)}
                  </td>
                  <td className="py-1.5 text-right font-display-num font-bold text-[var(--ink)]">
                    {formatWan(row.dps)}/s
                  </td>
                  <td className="py-1.5 text-right">
                    {row.relativeToDPct.toFixed(1)}%
                  </td>
                  <td className="py-1.5 text-right font-semibold text-[var(--ok)]">
                    {row.shredGainPct > 0.2
                      ? `+${row.shredGainPct.toFixed(1)}%`
                      : "—"}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
