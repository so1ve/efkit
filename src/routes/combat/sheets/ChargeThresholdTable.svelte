<script lang="ts">
  import { AlertTriangle, CheckCircle2 } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { TierSolutionReport } from "#lib/domains/combat/api.gen";
  import { RESOLVED_ROLE_LABELS } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { EMPTY_CELL } from "#lib/utils/format";

  let {
    squad,
    solution,
    activeSlotIdx,
    onSelectSlot,
  }: {
    squad: readonly ResolvedSlotLoadout[];
    solution: TierSolutionReport;
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();
</script>

<section class="ctt-card">
  <div class="ctt-head">
    <h3 class="ctt-title">全队充能阈值与回能拆解</h3>
  </div>

  <div class="ctt-mobile tabular-nums">
    {#each squad as slot, idx (`m-thr-${idx}-${slot.operatorName}`)}
      {const ch = $derived(solution.chargeBySlot.find((c) => c.slot === idx))}
      {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
      {#if ch}
        <button type="button" class={["ctt-mcard", idx === activeSlotIdx && "is-cur"]} onclick={() => onSelectSlot(idx)}>
          <div class="ctt-mtop">
            <div class="ctt-op-id">
              <OperatorAvatar name={slot.operatorName} size="xs" />
              <strong>{slot.operatorName}</strong>
              <span class="ctt-role">{rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}</span>
            </div>
            <div class="ctt-mstat">
              {#if ch.status === "no_target"}
                <span class="ctt-muted">{ch.label} ({(ch.actualEff * 100).toFixed(1)}%)</span>
              {:else}
                <span class="ctt-mreq">
                  需 <strong class="font-display-num">{(ch.requiredEff * 100).toFixed(1)}%</strong>
                  / 面板 <strong class="font-display-num">{(ch.actualEff * 100).toFixed(1)}%</strong>
                </span>
                {#if ch.status === "deficit"}
                  <span class="ctt-badge is-danger">缺{Math.abs(ch.marginPctPoints).toFixed(1)}%</span>
                {:else}
                  <span class={["ctt-badge", ch.status === "tight" ? "is-warn" : "is-ok"]}>+{Math.max(0, ch.marginPctPoints).toFixed(1)}%</span>
                {/if}
              {/if}
            </div>
          </div>
          <div class="ctt-mgrid">
            <span>能量 <strong>{Math.round(ch.ultCost)}</strong></span>
            <span>耗技 <strong>{ch.acceptsSpConvert ? `+${ch.baseFromSpConvert.toFixed(1)}` : EMPTY_CELL}</strong></span>
            <span>战技 <strong>+{ch.baseFromBattle.toFixed(1)}</strong></span>
            <span>连携 <strong>+{(ch.baseFromCombo + ch.flatEnergy).toFixed(1)}</strong></span>
          </div>
        </button>
      {/if}
    {/each}
  </div>

  <div class="ctt-desktop">
    <table class="ctt-table tabular-nums">
      <thead>
        <tr>
          <th>干员 / 实际定位</th>
          <th class="r">大招能量</th>
          <th class="r">全队耗技转化</th>
          <th class="r">战技基础能</th>
          <th class="r">连携基础能</th>
          <th class="r">固定返能</th>
          <th class="r">精确充能阈值</th>
          <th class="r">当前面板充能</th>
          <th class="r">达标状态</th>
        </tr>
      </thead>
      <tbody>
        {#each squad as slot, idx (`thr-${idx}-${slot.operatorName}`)}
          {const ch = $derived(solution.chargeBySlot.find((c) => c.slot === idx))}
          {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
          {#if ch}
            <tr class={["ctt-row", idx === activeSlotIdx && "is-cur"]} onclick={() => onSelectSlot(idx)}>
              <td>
                <div class="ctt-op-id">
                  <OperatorAvatar name={slot.operatorName} size="xs" />
                  <strong>{slot.operatorName}</strong>
                  <span class="ctt-role">{rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}</span>
                </div>
              </td>
              <td class="r ctt-semi">{Math.round(ch.ultCost)}</td>
              <td class="r ctt-sec">{ch.acceptsSpConvert ? `+${ch.baseFromSpConvert.toFixed(1)}` : "不吃耗技"}</td>
              <td class="r ctt-sec">+{ch.baseFromBattle.toFixed(1)}</td>
              <td class="r ctt-sec">+{ch.baseFromCombo.toFixed(1)}</td>
              <td class="r ctt-sec">{ch.flatEnergy > 0 ? `+${ch.flatEnergy.toFixed(1)}` : "0.0"}</td>
              <td class="r ctt-big font-display-num">{ch.status === "no_target" ? EMPTY_CELL : `${(ch.requiredEff * 100).toFixed(1)}%`}</td>
              <td class="r ctt-big font-display-num">{(ch.actualEff * 100).toFixed(1)}%</td>
              <td class="r">
                {#if ch.status === "no_target"}
                  <span class="ctt-muted">{ch.label}</span>
                {:else if ch.status === "deficit"}
                  <span class="ctt-status is-danger"><AlertTriangle size={14} /><span>缺 {Math.abs(ch.marginPctPoints).toFixed(1)}%</span></span>
                {:else if ch.status === "tight"}
                  <span class="ctt-status is-warn"><AlertTriangle size={14} /><span>余 +{Math.max(0, ch.marginPctPoints).toFixed(1)}%</span></span>
                {:else}
                  <span class="ctt-status is-ok"><CheckCircle2 size={14} /><span>余 +{Math.max(0, ch.marginPctPoints).toFixed(1)}%</span></span>
                {/if}
              </td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .ctt-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem; min-width: 0; }
  @media (min-width: 640px) { .ctt-card { padding: 0.875rem; } }
  .ctt-head { margin-bottom: 0.625rem; display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ctt-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ctt-mobile { display: grid; grid-template-columns: 1fr; gap: 0.5rem; font-size: 0.75rem; }
  .ctt-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) { .ctt-mobile { display: none; } .ctt-desktop { display: block; } }
  .ctt-mcard { display: flex; width: 100%; flex-direction: column; gap: 0.375rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 40%, transparent); padding: 0.5rem; text-align: left; color: var(--ink); }
  .ctt-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 35%, transparent); }
  .ctt-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ctt-op-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .ctt-op-id strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ctt-role { flex-shrink: 0; border-radius: 4px; background: var(--surface-subtle); padding: 0.0625rem 0.375rem; font-size: 0.625rem; color: var(--ink-muted); }
  .ctt-mstat { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.375rem; text-align: right; }
  .ctt-mreq { font-size: 0.6875rem; color: var(--ink-secondary); }
  .ctt-mreq strong { color: var(--ink); font-size: 0.75rem; }
  .ctt-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .ctt-badge { border-radius: 4px; padding: 0.125rem 0.25rem; font-size: 0.625rem; font-weight: 700; }
  .ctt-badge.is-danger { background: var(--danger-bg); color: var(--danger); }
  .ctt-badge.is-warn { background: var(--warn-bg); color: var(--warn); }
  .ctt-badge.is-ok { background: var(--ok-bg); color: var(--ok); }
  .ctt-mgrid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; border-radius: 4px; background: color-mix(in srgb, var(--surface) 80%, transparent); padding: 0.25rem 0.5rem; font-size: 0.656rem; color: var(--ink-secondary); }
  .ctt-mgrid strong { color: var(--ink); }
  .ctt-table { width: 100%; min-width: 740px; border-collapse: collapse; font-size: 0.75rem; }
  .ctt-table thead tr { border-bottom: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); text-align: left; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .ctt-table th, .ctt-table td { padding: 0.5rem; }
  .ctt-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .ctt-table tbody tr:last-child { border-bottom: 0; }
  .ctt-row { cursor: pointer; }
  .ctt-row:hover { background: color-mix(in srgb, var(--surface-subtle) 60%, transparent); }
  .ctt-row.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .r { text-align: right; }
  .ctt-semi { font-weight: 600; color: var(--ink); }
  .ctt-sec { color: var(--ink-secondary); }
  .ctt-big { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ctt-status { display: inline-flex; align-items: center; justify-content: flex-end; gap: 0.25rem; font-weight: 600; }
  .ctt-status.is-danger { font-weight: 700; color: var(--danger); }
  .ctt-status.is-warn { color: var(--warn); }
  .ctt-status.is-ok { color: var(--ok); }
</style>
