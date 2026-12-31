<script lang="ts">
  import { AlertCircle, ShieldCheck } from "@lucide/svelte";
  import type {
    ClueBalanceMode,
    ClueDistribution,
    CluePolicy,
  } from "#lib/domains/dijiang/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { DIJIANG_CLUE_LABELS, formatDijiangRoom } from "#lib/i18n/dijiang";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { withCluePolicyMode } from "#lib/domains/dijiang/schedule";
  import {
    CLUE_MODE_OPTIONS,
    CLUE_TOLERANCE_OPTIONS,
  } from "./schedule-actions";

  let {
    distribution,
    policy,
    onChangePolicy,
  }: {
    distribution: ClueDistribution | null;
    policy: CluePolicy;
    onChangePolicy: (next: CluePolicy) => void;
  } = $props();

  function applyPreset(mode: ClueBalanceMode) {
    onChangePolicy(withCluePolicyMode(policy, mode));
  }

  function cycleWeight(idx: number) {
    const nextWeights = [...policy.weights] as CluePolicy["weights"];
    const cur = nextWeights[idx];
    nextWeights[idx] = cur === 1 ? 2 : cur === 2 ? 0 : 1;
    onChangePolicy({ ...policy, mode: "custom", weights: nextWeights });
  }

  const selectedTolerance = $derived(
    CLUE_TOLERANCE_OPTIONS.find((o) => Math.abs(policy.speed_tolerance - o.value) < 1e-6)?.value ??
      policy.speed_tolerance,
  );
  const maxPerClue = $derived(distribution ? Math.max(...distribution.per_clue, 0.001) : 1);
</script>

<div class="cd-wrap">
  <section class="ef-panel ef-panel--clip">
    <div class="ef-panel-head">
      <h3>线索分配策略</h3>
      <SegmentedControl
        value={policy.mode}
        options={CLUE_MODE_OPTIONS}
        ariaLabel="线索分配策略"
        onchange={applyPreset}
      />
    </div>
    <div class="cd-body">
      <div class="cd-weights">
        {#each policy.weights as w, idx (idx)}
          {const stateLabel = $derived(w === 0 ? "避开" : w > 1 ? "优先" : "均衡")}
          <button
            type="button"
            aria-label="线索 {idx + 1}：{stateLabel}（点击切换权重）"
            class={["cd-w-btn", w === 0 && "is-avoid", w > 1 && "is-prio"]}
            onclick={() => cycleWeight(idx)}
          >
            <strong>线索 {idx + 1}</strong>
            <span>{stateLabel}</span>
          </button>
        {/each}
      </div>
      <div class="cd-tol">
        <span>产速容忍上限</span>
        <SegmentedControl
          value={selectedTolerance}
          options={CLUE_TOLERANCE_OPTIONS}
          ariaLabel="总线索产速牺牲上限"
          onchange={(tol) => onChangePolicy({ ...policy, speed_tolerance: tol })}
        />
      </div>
    </div>
  </section>

  {#if !distribution}
    <div class="ef-empty">当前{formatDijiangRoom("reception")}未开启或尚未求解。</div>
  {:else}
    <section class="ef-panel ef-panel--clip">
      <div class="ef-panel-head">
        <div class="cd-head-meta">
          <h3>线索 1-7 日均期望产出</h3>
          <span class="font-display-num cd-total">{distribution.total_daily.toFixed(3)} 条 / 日</span>
          <span class="ef-badge tabular-nums">1-6 均衡度 {distribution.balance_score_1_6.toFixed(1)}%</span>
        </div>
        {#if distribution.clue7_boosted}
          <span class="ef-badge ef-badge--warn"><AlertCircle size={12} />包含线索 7 概率加成</span>
        {:else}
          <span class="ef-badge ef-badge--ok"><ShieldCheck size={12} />已避开线索 7 加成</span>
        {/if}
      </div>
      <div class="cd-bars">
        {#each distribution.per_clue as val, idx (idx)}
          {const share = $derived(distribution.total_daily > 1e-6 ? (val / distribution.total_daily) * 100 : 0)}
          <div class="cd-bar-row">
            <span class="cd-bar-label">{DIJIANG_CLUE_LABELS[idx] ?? `线索 ${idx + 1}`}</span>
            <div class="ef-meter ef-meter--md cd-bar-track">
              <div
                class={["ef-meter-fill cd-bar-fill", idx === 6 && distribution.clue7_boosted && "ef-meter-fill--warn"]}
                style:width="{Math.max(2, (val / maxPerClue) * 100)}%"
              ></div>
            </div>
            <span class="cd-bar-val tabular-nums">{val.toFixed(3)} ({share.toFixed(1)}%)</span>
          </div>
        {/each}
      </div>
      {#if distribution.active_boosters.length > 0}
        <div class="cd-ops">
          {#each distribution.active_boosters as op (`${op.operator_id}-${op.shift}`)}
            <div class="ef-badge cd-op-chip">
              <OperatorAvatar name={op.operator_id} size="xs" />
              <span>{OPERATOR_META[op.operator_id].name}</span>
              <span class="cd-muted">{op.shift}班 线索{op.clue_index}</span>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .cd-wrap { display: flex; flex-direction: column; gap: 1rem; }
  .cd-head-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 0.625rem; }
  .cd-total { font-size: 0.9rem; font-weight: 600; }
  .cd-body { padding: 1rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .cd-weights { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  @media (min-width: 640px) { .cd-weights { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .cd-weights { grid-template-columns: repeat(7, minmax(0, 1fr)); } }
  .cd-w-btn {
    display: flex; flex-direction: column; align-items: center; gap: 2px;
    padding: 0.5rem; border-radius: var(--radius-md); border: 1px solid var(--border);
    background: var(--surface-subtle); color: var(--ink); font-size: 0.75rem;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .cd-w-btn:hover { border-color: var(--border-strong); background: var(--surface-raised); }
  .cd-w-btn span { font-size: 0.6875rem; opacity: 0.85; }
  .cd-w-btn.is-avoid { border-color: color-mix(in srgb, var(--danger) 40%, transparent); background: var(--danger-bg); color: var(--danger); }
  .cd-w-btn.is-avoid:hover { border-color: var(--danger); }
  .cd-w-btn.is-prio { border-color: var(--accent); background: var(--accent-bg); }
  .cd-w-btn.is-prio:hover { border-color: var(--accent-bright); }
  .cd-tol {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding-top: 0.75rem; border-top: 1px solid var(--border-subtle);
    font-size: 0.72rem; color: var(--ink-muted);
  }
  .cd-bars { display: flex; flex-direction: column; gap: 0.6rem; padding: 1rem; }
  .cd-bar-row {
    display: grid;
    grid-template-columns: 1fr auto;
    grid-template-areas:
      "label val"
      "track track";
    align-items: center;
    gap: 0.25rem 0.625rem;
    font-size: 0.75rem;
  }
  @media (min-width: 640px) {
    .cd-bar-row {
      grid-template-columns: 5.5rem 1fr 7rem;
      grid-template-areas: "label track val";
    }
  }
  .cd-bar-label { grid-area: label; font-weight: 500; color: var(--ink-secondary); }
  .cd-bar-track { grid-area: track; height: 0.625rem; border-radius: var(--radius-xs); }
  .cd-bar-fill { background: var(--cat-clue); }
  .cd-bar-val { grid-area: val; text-align: right; color: var(--ink-muted); font-size: 0.6875rem; }
  .cd-ops { display: flex; flex-wrap: wrap; gap: 0.375rem; padding: 0.75rem 1rem; border-top: 1px solid var(--border-subtle); }
  .cd-op-chip { padding: 0.2rem 0.5rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink); }
  .cd-muted { color: var(--ink-muted); }
</style>
