<script lang="ts">
  import {
    weaponRanksFromRefine,
    type PotentialLadderRowReport,
    type SlotLoadoutState,
  } from "#lib/combat";
  import { formatWan } from "#ui/index";
  import RelativePctBar from "./RelativePctBar.svelte";
  import type { ChangeSlotFn, MetricBasis } from "./types";

  let {
    rows,
    metricBasis,
    activeSlotIdx,
    focusSlot,
    onChangeSlot,
  }: {
    rows: readonly PotentialLadderRowReport[];
    metricBasis: MetricBasis;
    activeSlotIdx: number;
    focusSlot: SlotLoadoutState;
    onChangeSlot: ChangeSlotFn;
  } = $props();

  const maxBar = $derived(
    Math.max(
      130,
      ...rows.map((x) =>
        metricBasis === "personal" ? x.relFromP0r1PersonalPct : x.relFromP0r1TeamPct
      )
    )
  );

  function applyPotential(p: PotentialLadderRowReport) {
    onChangeSlot(
      activeSlotIdx,
      {
        ...focusSlot,
        potential: Math.max(0, Math.min(5, p.potential)) as SlotLoadoutState["potential"],
        weaponRanks: weaponRanksFromRefine(p.refine),
      },
      `应用「${focusSlot.operatorName}」${p.label} 配置`
    );
  }
</script>

<div class="pls-root">
  <div class="pls-mobile tabular-nums">
    {#each rows as p (`m-pot-${p.label}`)}
      {const relPct = $derived(metricBasis === "personal" ? p.relFromP0r1PersonalPct : p.relFromP0r1TeamPct)}
      <div class={["pls-mcard", p.isCurrent && "is-cur"]}>
        <div class="pls-mtop">
          <div class="pls-mleft">
            <span class="pls-label font-display-num">{p.label}</span>
            {#if p.isCurrent}
              <span class="pls-cur-badge">当前</span>
            {/if}
            {#if Math.abs(p.stepGainPct) > 0.02}
              <span class={["pls-step", p.stepGainPct > 0 && "is-pos"]}>
                单步 {p.stepGainPct >= 0 ? "+" : ""}{p.stepGainPct.toFixed(1)}%
              </span>
            {/if}
          </div>
          {#if p.isCurrent}
            <span class="pls-using">使用中</span>
          {:else}
            <button type="button" class="pls-swap-btn" onclick={() => applyPotential(p)}>应用</button>
          {/if}
        </div>

        {#if p.note}
          <div class="pls-mnote">{p.note}</div>
        {/if}

        <div class="pls-bar">
          <RelativePctBar
            pct={relPct}
            {maxBar}
            color={p.isCurrent ? "var(--accent-bright)" : "var(--cat-op)"}
          />
        </div>

        <div class="pls-mfoot">
          <span>{Math.round(p.effectiveUltCost)}能 / {Math.round(p.panelAtk).toLocaleString()}攻</span>
          <strong>
            {metricBasis === "personal"
              ? formatWan(p.personalDamage)
              : `${formatWan(p.teamElapsedDps)}/s`}
          </strong>
        </div>
      </div>
    {/each}
  </div>

  <div class="pls-desktop">
    <table class="pls-table tabular-nums">
      <thead>
        <tr>
          <th>配置阶梯</th>
          <th>干员与武器潜能说明</th>
          <th class="r">大招能量 / 面板攻</th>
          <th class="r">{metricBasis === "personal" ? "个人总伤" : "全队实机秒伤"}</th>
          <th class="pls-col-bar">相对 0+1 基准</th>
          <th class="r">单步提升</th>
          <th class="r">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as p (p.label)}
          {const relPct = $derived(metricBasis === "personal" ? p.relFromP0r1PersonalPct : p.relFromP0r1TeamPct)}
          <tr class={p.isCurrent ? "is-cur" : ""}>
            <td class="nowrap">
              <span class="pls-label font-display-num">{p.label}</span>
              {#if p.isCurrent}
                <span class="pls-cur-badge pls-cur-badge--gap">当前</span>
              {/if}
            </td>
            <td class="pls-dnote">{p.note}</td>
            <td class="r nowrap pls-sec">
              <span>{Math.round(p.effectiveUltCost)}能</span>
              <span class="pls-sep">/</span>
              <span class="pls-semi">{Math.round(p.panelAtk).toLocaleString()}攻</span>
            </td>
            <td class="r pls-bold">
              {metricBasis === "personal"
                ? formatWan(p.personalDamage)
                : `${formatWan(p.teamElapsedDps)}/s`}
            </td>
            <td>
              <RelativePctBar
                pct={relPct}
                {maxBar}
                color={p.isCurrent ? "var(--accent-bright)" : "var(--cat-op)"}
              />
            </td>
            <td class="r">
              {#if Math.abs(p.stepGainPct) > 0.02}
                <span class={["pls-step", p.stepGainPct > 0 && "is-pos"]}>
                  {p.stepGainPct >= 0 ? "+" : ""}{p.stepGainPct.toFixed(1)}%
                </span>
              {:else}
                <span class="pls-muted">—</span>
              {/if}
            </td>
            <td class="r">
              {#if p.isCurrent}
                <span class="pls-using">使用中</span>
              {:else}
                <button type="button" class="pls-desk-btn" onclick={() => applyPotential(p)}>应用</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .pls-root { margin-top: 0.75rem; }
  .pls-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .pls-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) {
    .pls-mobile { display: none; }
    .pls-desktop { display: block; }
  }
  .pls-mcard {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 35%, transparent);
    padding: 0.625rem;
  }
  .pls-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .pls-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .pls-mleft { display: flex; align-items: center; gap: 0.375rem; flex-wrap: wrap; }
  .pls-label {
    display: inline-flex;
    min-width: 2.5rem;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    background: var(--ink);
    padding: 0.125rem 0.375rem;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--surface);
  }
  .pls-cur-badge {
    border-radius: 4px;
    background: var(--accent-bright);
    padding: 0.125rem 0.375rem;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--accent-ink);
  }
  .pls-cur-badge--gap { margin-left: 0.375rem; }
  .pls-step { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .pls-step.is-pos { color: var(--ok); }
  .pls-using { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .pls-swap-btn {
    display: inline-flex;
    height: 1.75rem;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.625rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .pls-mnote { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .pls-bar { margin-top: 0.5rem; }
  .pls-mfoot {
    margin-top: 0.375rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .pls-mfoot strong { color: var(--ink); }
  .pls-table { width: 100%; min-width: 740px; border-collapse: collapse; font-size: 0.75rem; }
  .pls-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .pls-table th, .pls-table td { padding: 0.5rem; }
  .pls-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .pls-table tbody tr:last-child { border-bottom: 0; }
  .pls-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .pls-table tbody tr.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .pls-col-bar { width: 11rem; }
  .r { text-align: right; }
  .nowrap { white-space: nowrap; }
  .pls-dnote { max-width: 20rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .pls-sec { color: var(--ink-secondary); }
  .pls-sep { margin: 0 0.25rem; color: var(--border-strong); }
  .pls-semi { font-weight: 600; color: var(--ink); }
  .pls-bold { font-weight: 700; color: var(--ink); }
  .pls-muted { color: var(--ink-muted); }
  .pls-desk-btn {
    display: inline-flex;
    height: 1.5rem;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .pls-desk-btn:hover { border-color: var(--accent); background: var(--accent-bg); }
</style>
