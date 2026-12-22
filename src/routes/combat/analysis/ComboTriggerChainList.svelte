<script lang="ts">
  import { AlertTriangle, ArrowRight, GitBranch, Repeat, ShieldAlert } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { SynergyTriggerEdge, SynergyUnmetTrigger } from "#lib/domains/combat/synergy/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";

  let {
    edges,
    unmetTriggers,
  }: {
    edges: readonly SynergyTriggerEdge[];
    unmetTriggers: readonly SynergyUnmetTrigger[];
  } = $props();

  function unmetTagLabel(kind: SynergyUnmetTrigger["kind"]): string {
    if (kind === "idle_slot") return "全程未出手（挂机）";
    if (kind === "reactive_hit") return "受击/防反型连携";
    if (kind === "unused_prompt") return "窗口亮起未编入";
    return "连携未触发";
  }
</script>

<section class="ef-card">
  <div class="ef-sec-head">
    <div class="ctc-title-row">
      <GitBranch size={15} class="ctc-ico-sec" />
      <h2 class="ef-sec-title">连携触发链路</h2>
    </div>
    <span class="ef-sec-meta ctc-meta tabular-nums">共 {edges.length} 条触发链</span>
  </div>

  {#if edges.length === 0}
    <div class="ef-empty ctc-empty">当前排轴中未产生连携技触发链路，请检查下方干员触发条件</div>
  {:else}
    <div class="ctc-edges">
      {#each edges as edge, idx (`${edge.fromSlot}-${edge.toSlot}-${idx}`)}
        {const fromLabel = $derived(OPERATOR_META[edge.fromOperatorId].name)}
        {const toLabel = $derived(OPERATOR_META[edge.toOperatorId].name)}
        <div class="ctc-edge">
          <div class="ctc-flow">
            <span class="ctc-op">
              <OperatorAvatar name={edge.fromOperatorId} size="xs" />
              <span>{fromLabel}</span>
            </span>
            <span class="ctc-act">{edge.sourceAction}</span>
            {#if edge.isSelfTrigger}
              <Repeat size={13} class="ctc-ico-ok" />
            {:else}
              <ArrowRight size={13} class="ctc-ico-muted" />
            {/if}
            <span class="ctc-op">
              <OperatorAvatar name={edge.toOperatorId} size="xs" />
              <span>{toLabel}连携</span>
            </span>
            <span class="ctc-reason">{edge.reason}</span>
          </div>
          <span class="ctc-count font-display-num tabular-nums">×{edge.castCount}</span>
        </div>
      {/each}
    </div>
  {/if}

  {#if unmetTriggers.length > 0}
    <div class="ctc-unmet">
      {#each unmetTriggers as u (`unmet-${u.slot}-${u.operatorId}`)}
        <div class={["ef-banner ctc-unmet-item", u.kind === "idle_slot" ? "ef-banner--danger" : u.kind === "reactive_hit" ? "" : "ef-banner--warn"]}>
          {#if u.kind === "reactive_hit"}
            <ShieldAlert size={14} class="ctc-ico ctc-ico-muted" />
          {:else}
            <AlertTriangle size={14} class={u.kind === "idle_slot" ? "ctc-ico ctc-ico-danger" : "ctc-ico ctc-ico-warn"} />
          {/if}
          <div class="ctc-unmet-body">
            <span class="ctc-unmet-op">{OPERATOR_META[u.operatorId].name}</span>
            <span class={["ctc-unmet-tag", u.kind === "idle_slot" && "is-danger"]}>
              {unmetTagLabel(u.kind)}
            </span>
            <div class="ctc-unmet-reason">{u.reason}</div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .ctc-title-row { display: flex; align-items: center; gap: 0.375rem; }
  .ctc-meta { white-space: nowrap; }
  .ctc-empty { margin-top: 0.75rem; padding: 1.25rem 0.75rem; }
  .ctc-edges { margin-top: 0.625rem; display: flex; flex-direction: column; }
  .ctc-edge { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.5rem 0; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .ctc-edge:last-child { border-bottom: 0; }
  .ctc-flow { display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .ctc-op { display: inline-flex; align-items: center; gap: 0.375rem; font-weight: 700; color: var(--ink); }
  .ctc-act { border-radius: 4px; background: var(--surface-subtle); padding: 0.125rem 0.375rem; font-size: 0.656rem; font-weight: 600; color: var(--ink-secondary); }
  .ctc-reason { font-size: 0.6875rem; color: var(--ink-muted); }
  .ctc-count { flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.125rem 0.375rem; font-size: 0.6875rem; font-weight: 700; color: var(--ink); }
  .ctc-unmet { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.375rem; border-top: 1px solid var(--border-subtle); padding-top: 0.625rem; }
  .ctc-unmet-item { padding: 0.5rem 0.625rem; }
  .ctc-unmet-body { min-width: 0; flex: 1; }
  .ctc-unmet-op { font-weight: 700; color: var(--ink); }
  .ctc-unmet-tag { margin-left: 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .ctc-unmet-tag.is-danger { color: var(--danger); }
  .ctc-unmet-reason { margin-top: 0.125rem; font-size: 0.6875rem; line-height: 1.5; color: var(--ink-secondary); }
  :global(.ctc-ico) { flex-shrink: 0; margin-top: 0.125rem; }
  :global(.ctc-ico-danger) { color: var(--danger); }
  :global(.ctc-ico-warn) { color: var(--warn); }
  :global(.ctc-ico-ok) { color: var(--ok); flex-shrink: 0; }
  :global(.ctc-ico-muted) { color: var(--ink-muted); flex-shrink: 0; }
  :global(.ctc-ico-sec) { color: var(--ink-secondary); flex-shrink: 0; }
</style>
