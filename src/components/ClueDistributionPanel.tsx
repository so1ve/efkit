import { ShieldCheck, AlertCircle } from "lucide-react";
import { CLUE_LABELS } from "../lib/game-data";
import type { ClueBalanceMode, ClueDistribution, CluePolicy } from "../lib/types";
import { OperatorAvatar } from "./OperatorAvatar";

interface ClueDistributionPanelProps {
  distribution: ClueDistribution | null;
  policy: CluePolicy;
  onChangePolicy: (next: CluePolicy) => void;
}

export function ClueDistributionPanel({
  distribution,
  policy,
  onChangePolicy,
}: ClueDistributionPanelProps) {
  const applyPreset = (mode: ClueBalanceMode) => {
    if (mode === "balanced16") {
      onChangePolicy({
        ...policy,
        mode,
        weights: [1, 1, 1, 1, 1, 1, 0],
      });
    } else if (mode === "balanced17") {
      onChangePolicy({
        ...policy,
        mode,
        weights: [1, 1, 1, 1, 1, 1, 1],
      });
    } else {
      onChangePolicy({ ...policy, mode: "custom" });
    }
  };

  const cycleClueWeight = (idx: number) => {
    const nextWeights = [...policy.weights] as CluePolicy["weights"];
    const cur = nextWeights[idx];
    // Cycle: 1 (正常) -> 2 (优先) -> 0 (避开) -> 1
    nextWeights[idx] = cur === 1 ? 2 : cur === 2 ? 0 : 1;
    onChangePolicy({
      ...policy,
      mode: "custom",
      weights: nextWeights,
    });
  };

  const maxPerClue = distribution
    ? Math.max(...distribution.per_clue, 0.001)
    : 1;

  return (
    <div className="space-y-4">
      {/* Clue Policy Controls */}
      <section className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-5 py-3">
          <h3 className="text-[13px] font-semibold text-[var(--ink)]">线索分配策略</h3>
          <div className="inline-flex flex-wrap items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
            {(
              [
                ["balanced16", "均衡 1–6（避开线索 7）"],
                ["balanced17", "全 1–7 均衡"],
                ["custom", "自定义权重"],
              ] as const
            ).map(([mode, label]) => (
              <button
                key={mode}
                type="button"
                onClick={() => applyPreset(mode)}
                className={`rounded-[2px] px-2.5 py-1 text-xs font-medium transition-colors ${
                  policy.mode === mode
                    ? "bg-[var(--surface)] text-[var(--ink)] font-semibold shadow-2xs"
                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="p-4">
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 lg:grid-cols-7">
          {policy.weights.map((w, idx) => {
            const label =
              w === 0 ? "避开" : w > 1 ? "优先" : "均衡";
            const style =
              w === 0
                ? "border-[var(--danger)]/40 bg-[var(--danger-bg)] text-[var(--danger)]"
                : w > 1
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink)]";
            return (
              <button
                key={idx}
                type="button"
                onClick={() => cycleClueWeight(idx)}
                className={`flex flex-col items-center justify-center rounded-md border px-2 py-2 text-xs transition-colors ${style}`}
              >
                <span className="font-semibold">线索 {idx + 1}</span>
                <span className="mt-0.5 text-[11px] opacity-85">{label}</span>
              </button>
            );
          })}
        </div>

        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3 text-xs">
          <span className="text-[var(--ink-muted)]">
            均衡度与产速权衡（允许为更均衡的线索 1–6 牺牲的总线索产速上限）
          </span>
          <div className="inline-flex items-center rounded-sm border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
            {[0, 0.02, 0.05].map((tol) => (
              <button
                key={tol}
                type="button"
                onClick={() => onChangePolicy({ ...policy, speed_tolerance: tol })}
                className={`rounded-[2px] px-2.5 py-1 text-xs font-medium tabular-nums transition-colors ${
                  Math.abs(policy.speed_tolerance - tol) < 1e-6
                    ? "bg-[var(--surface)] text-[var(--ink)] font-semibold shadow-2xs"
                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {tol === 0 ? "0%（严格满速）" : `≤ ${Math.round(tol * 100)}%`}
              </button>
            ))}
          </div>
        </div>
        </div>
      </section>

      {/* Distribution Breakdown */}
      {!distribution ? (
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-6 text-center text-sm text-[var(--ink-muted)]">
          当前会客室未开启或尚未求解。
        </section>
      ) : (
        <section className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-5 py-3">
            <div className="flex flex-wrap items-center gap-3">
              <h3 className="text-[13px] font-semibold text-[var(--ink)]">
                线索 1–7 日均期望产出
              </h3>
              <span className="font-display-num text-sm font-semibold text-[var(--ink)]">
                {distribution.total_daily.toFixed(3)} 条 / 日
              </span>
              <span className="rounded-sm bg-[var(--surface-subtle)] border border-[var(--border)] px-2 py-0.5 text-[11px] tabular-nums text-[var(--ink)]">
                1–6 均衡度 {distribution.balance_score_1_6.toFixed(1)}%
              </span>
            </div>

            {distribution.clue7_boosted ? (
              <span className="inline-flex items-center gap-1 rounded-sm bg-[var(--warn-bg)] px-2 py-0.5 text-xs font-medium text-[var(--warn)]">
                <AlertCircle className="h-3.5 w-3.5" />
                包含线索 7 概率加成
              </span>
            ) : (
              <span className="inline-flex items-center gap-1 rounded-sm bg-[var(--ok-bg)] px-2 py-0.5 text-xs font-medium text-[var(--ok)]">
                <ShieldCheck className="h-3.5 w-3.5" />
                已避开线索 7 溢出加成
              </span>
            )}
          </div>

          <div className="p-5">
          <div className="space-y-2.5">
            {distribution.per_clue.map((val, idx) => {
              const share = distribution.shares[idx] * 100;
              const barPct = (val / maxPerClue) * 100;
              const isClue7 = idx === 6;
              const boosters = distribution.active_boosters.filter(
                (b) => b.clue_index === idx + 1
              );
              return (
                <div key={idx} className="grid grid-cols-12 items-center gap-2 text-xs">
                  <div className="col-span-4 sm:col-span-3 flex items-center gap-1.5 min-w-0">
                    <span
                      className={`truncate font-medium ${
                        isClue7 ? "text-[var(--ink-muted)]" : "text-[var(--ink)]"
                      }`}
                    >
                      {CLUE_LABELS[idx]}
                    </span>
                    {boosters.length > 0 && (
                      <span className="inline-flex items-center gap-0.5 shrink-0">
                        {boosters.map((b) => (
                          <OperatorAvatar
                            key={`${b.shift}-${b.operator_name}`}
                            name={b.operator_name}
                            size="xs"
                          />
                        ))}
                      </span>
                    )}
                  </div>
                  <div className="col-span-5 sm:col-span-6">
                    <div className="h-5 w-full overflow-hidden rounded bg-[var(--surface-subtle)] border border-[var(--border)]">
                      <div
                        style={{ width: `${barPct}%` }}
                        className={`h-full transition-all ${
                          isClue7
                            ? "bg-[var(--ink-muted)]/40"
                            : boosters.length > 0
                              ? "bg-[var(--accent)]"
                              : "bg-[var(--shift-a)]/75"
                        }`}
                      />
                    </div>
                  </div>
                  <div className="col-span-3 text-right tabular-nums">
                    <span className="font-semibold text-[var(--ink)]">
                      {val.toFixed(3)}
                    </span>
                    <span className="ml-1.5 text-[var(--ink-muted)]">
                      ({share.toFixed(1)}%)
                    </span>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Active clue boosters list */}
          <div className="mt-4 pt-3 border-t border-[var(--border)]">
            <div className="mb-2 text-xs font-medium text-[var(--ink-muted)]">
              当前会客室生效的线索概率干员
            </div>
            {distribution.active_boosters.length === 0 ? (
              <p className="text-xs text-[var(--ink-muted)]">
                无特定线索概率加成干员（1–7 线索完全等概率平均产出）。
              </p>
            ) : (
              <div className="flex flex-wrap gap-2">
                {distribution.active_boosters.map((b) => (
                  <div
                    key={`${b.shift}-${b.operator_name}`}
                    className="inline-flex items-center gap-2 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-1 text-xs"
                  >
                    <OperatorAvatar name={b.operator_name} size="sm" />
                    <span className="font-medium text-[var(--ink)]">
                      {b.operator_name}
                    </span>
                    <span className="text-[var(--ink-muted)]">
                      {b.shift} 班 线索 {b.clue_index}（{b.tier >= 2 ? "β" : "α"}）
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
          </div>
        </section>
      )}
    </div>
  );
}
