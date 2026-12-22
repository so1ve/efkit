<script lang="ts">
  import { AlertCircle, ShieldCheck } from "@lucide/svelte";
  import { CLUE_LABELS } from "#lib/domains/dijiang/catalog";
  import type { ClueBalanceMode, ClueDistribution, CluePolicy } from "#lib/domains/dijiang/types";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";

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
    if (mode === "balanced16") onChangePolicy({ ...policy, mode, weights: [1, 1, 1, 1, 1, 1, 0] });
    else if (mode === "balanced17") onChangePolicy({ ...policy, mode, weights: [1, 1, 1, 1, 1, 1, 1] });
    else onChangePolicy({ ...policy, mode: "custom" });
  }

  function cycleWeight(idx: number) {
    const nextWeights = [...policy.weights] as CluePolicy["weights"];
    const cur = nextWeights[idx];
    nextWeights[idx] = cur === 1 ? 2 : cur === 2 ? 0 : 1;
    onChangePolicy({ ...policy, mode: "custom", weights: nextWeights });
  }

  const maxPerClue = $derived(distribution ? Math.max(...distribution.per_clue, 0.001) : 1);
</script>

<div class="cd-wrap">
  <section class="ef-panel cd-panel">
    <div class="cd-head">
      <h3>线索分配策略</h3>
      <div class="cd-modes">
        {#each [["balanced16", "均衡 1-6（避开 7）"], ["balanced17", "全 1-7 均衡"], ["custom", "自定义权重"]] as const as [mode, label] (mode)}
          <button type="button" class={["cd-mode-btn", policy.mode === mode && "is-active"]} onclick={() => applyPreset(mode)}>
            {label}
          </button>
        {/each}
      </div>
    </div>
    <div class="cd-body">
      <div class="cd-weights">
        {#each policy.weights as w, idx (idx)}
          <button
            type="button"
            class={["cd-w-btn", w === 0 && "is-avoid", w > 1 && "is-prio"]}
            onclick={() => cycleWeight(idx)}
          >
            <strong>线索 {idx + 1}</strong>
            <span>{w === 0 ? "避开" : w > 1 ? "优先" : "均衡"}</span>
          </button>
        {/each}
      </div>
      <div class="cd-tol">
        <span>允许为更均衡的线索 1-6 牺牲的总线索产速上限</span>
        <div class="cd-modes">
          {#each [0, 0.02, 0.05] as tol (tol)}
            <button
              type="button"
              class={["cd-mode-btn tabular-nums", Math.abs(policy.speed_tolerance - tol) < 1e-6 && "is-active"]}
              onclick={() => onChangePolicy({ ...policy, speed_tolerance: tol })}
            >
              {tol === 0 ? "0%（满速）" : `≤ ${Math.round(tol * 100)}%`}
            </button>
          {/each}
        </div>
      </div>
    </div>
  </section>

  {#if !distribution}
    <div class="ef-empty">当前会客室未开启或尚未求解。</div>
  {:else}
    <section class="ef-panel cd-panel">
      <div class="cd-head">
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
            <span class="cd-bar-label">{CLUE_LABELS[idx] ?? `线索 ${idx + 1}`}</span>
            <div class="cd-bar-track">
              <div
                class={["cd-bar-fill", idx === 6 && distribution.clue7_boosted && "is-c7"]}
                style:width="{Math.max(2, (val / maxPerClue) * 100)}%"
              ></div>
            </div>
            <span class="cd-bar-val tabular-nums">{val.toFixed(3)} ({share.toFixed(1)}%)</span>
          </div>
        {/each}
      </div>
      {#if distribution.active_boosters.length > 0}
        <div class="cd-ops">
          {#each distribution.active_boosters as op (`${op.operator_name}-${op.shift}`)}
            <div class="cd-op-chip">
              <OperatorAvatar name={op.operator_name} size="xs" />
              <span>{op.operator_name}</span>
              <span class="cd-muted">{op.shift}班 线索{op.clue_index + 1}</span>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .cd-wrap { display: flex; flex-direction: column; gap: 1rem; }
  .cd-panel { overflow: hidden; }
  .cd-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.75rem 1rem; border-bottom: 1px solid var(--border-subtle);
    background: var(--surface-raised);
  }
  .cd-head h3 { margin: 0; font-size: 0.8125rem; font-weight: 600; }
  .cd-head-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 0.625rem; }
  .cd-total { font-size: 0.9rem; font-weight: 600; }
  .cd-modes { display: inline-flex; padding: 2px; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); }
  .cd-mode-btn { padding: 0.25rem 0.55rem; border: 0; border-radius: 3px; background: transparent; color: var(--ink-muted); font-size: 0.72rem; font-weight: 500; }
  .cd-mode-btn.is-active { background: var(--surface); color: var(--ink); font-weight: 600; box-shadow: var(--shadow-xs); }
  .cd-body { padding: 1rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .cd-weights { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  @media (min-width: 640px) { .cd-weights { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .cd-weights { grid-template-columns: repeat(7, minmax(0, 1fr)); } }
  .cd-w-btn {
    display: flex; flex-direction: column; align-items: center; gap: 2px;
    padding: 0.5rem; border-radius: 6px; border: 1px solid var(--border);
    background: var(--surface-subtle); color: var(--ink); font-size: 0.75rem;
  }
  .cd-w-btn span { font-size: 0.6875rem; opacity: 0.85; }
  .cd-w-btn.is-avoid { border-color: color-mix(in srgb, var(--danger) 40%, transparent); background: var(--danger-bg); color: var(--danger); }
  .cd-w-btn.is-prio { border-color: var(--accent); background: var(--accent-bg); }
  .cd-tol {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding-top: 0.75rem; border-top: 1px solid var(--border-subtle);
    font-size: 0.72rem; color: var(--ink-muted);
  }
  .cd-bars { display: flex; flex-direction: column; gap: 0.5rem; padding: 1rem; }
  .cd-bar-row { display: grid; grid-template-columns: 5.5rem 1fr 7rem; align-items: center; gap: 0.625rem; font-size: 0.75rem; }
  .cd-bar-label { font-weight: 500; color: var(--ink-secondary); }
  .cd-bar-track { height: 0.75rem; border-radius: 3px; background: var(--surface-subtle); overflow: hidden; }
  .cd-bar-fill { height: 100%; border-radius: 3px; background: var(--cat-clue); transition: width 0.2s ease; }
  .cd-bar-fill.is-c7 { background: var(--warn); }
  .cd-bar-val { text-align: right; color: var(--ink-muted); font-size: 0.6875rem; }
  .cd-ops { display: flex; flex-wrap: wrap; gap: 0.375rem; padding: 0.75rem 1rem; border-top: 1px solid var(--border-subtle); }
  .cd-op-chip { display: inline-flex; align-items: center; gap: 0.35rem; padding: 0.2rem 0.5rem; border-radius: 4px; background: var(--surface-subtle); font-size: 0.6875rem; }
  .cd-muted { color: var(--ink-muted); }
</style>
