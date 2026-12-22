<script lang="ts">
  import { AlertTriangle, ArrowRight, GitBranch, Repeat, ShieldAlert } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { SynergyTriggerEdge, SynergyUnmetTrigger } from "#lib/domains/combat/synergy/types";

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

<section class="ctc-card">
  <div class="ctc-head">
    <div class="ctc-title-row">
      <GitBranch size={15} class="ctc-ico-sec" />
      <h2 class="ctc-title">连携触发链路</h2>
    </div>
    <span class="ctc-meta tabular-nums">共 {edges.length} 条触发链</span>
  </div>

  {#if edges.length === 0}
    <div class="ctc-empty">当前排轴中未产生连携技触发链路，请检查下方干员触发条件</div>
  {:else}
    <div class="ctc-edges">
      {#each edges as edge, idx (`${edge.fromSlot}-${edge.toSlot}-${idx}`)}
        <div class="ctc-edge">
          <div class="ctc-flow">
            <span class="ctc-op">
              <OperatorAvatar name={edge.fromName} size="xs" />
              <span>{edge.fromName}</span>
            </span>
            <span class="ctc-act">{edge.sourceAction}</span>
            {#if edge.isSelfTrigger}
              <Repeat size={13} class="ctc-ico-ok" />
            {:else}
              <ArrowRight size={13} class="ctc-ico-muted" />
            {/if}
            <span class="ctc-op">
              <OperatorAvatar name={edge.toName} size="xs" />
              <span>{edge.toName}连携</span>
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
      {#each unmetTriggers as u (`unmet-${u.slot}-${u.operatorName}`)}
        <div class={["ctc-unmet-item", `kind-${u.kind}`]}>
          {#if u.kind === "reactive_hit"}
            <ShieldAlert size={14} class="ctc-ico ctc-ico-muted" />
          {:else}
            <AlertTriangle size={14} class={u.kind === "idle_slot" ? "ctc-ico ctc-ico-danger" : "ctc-ico ctc-ico-warn"} />
          {/if}
          <div class="ctc-unmet-body">
            <span class="ctc-unmet-op">{u.operatorName}</span>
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
  .ctc-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.875rem; }
  @media (min-width: 640px) { .ctc-card { padding: 1rem; } }
  .ctc-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .ctc-title-row { display: flex; align-items: center; gap: 0.375rem; }
  .ctc-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ctc-meta { font-size: 0.6875rem; color: var(--ink-muted); white-space: nowrap; }
  .ctc-empty { margin-top: 0.75rem; border-radius: 4px; border: 1px dashed var(--border); background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); padding: 1.25rem 0.75rem; text-align: center; font-size: 0.75rem; color: var(--ink-muted); }
  .ctc-edges { margin-top: 0.625rem; display: flex; flex-direction: column; }
  .ctc-edge { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.5rem 0; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .ctc-edge:last-child { border-bottom: 0; }
  .ctc-flow { display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .ctc-op { display: inline-flex; align-items: center; gap: 0.375rem; font-weight: 700; color: var(--ink); }
  .ctc-act { border-radius: 4px; background: var(--surface-subtle); padding: 0.125rem 0.375rem; font-size: 0.656rem; font-weight: 600; color: var(--ink-secondary); }
  .ctc-reason { font-size: 0.6875rem; color: var(--ink-muted); }
  .ctc-count { flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.125rem 0.375rem; font-size: 0.6875rem; font-weight: 700; color: var(--ink); }
  .ctc-unmet { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.375rem; border-top: 1px solid var(--border-subtle); padding-top: 0.625rem; }
  .ctc-unmet-item { display: flex; align-items: flex-start; gap: 0.5rem; border-radius: 4px; border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent); background: var(--warn-bg); padding: 0.5rem 0.625rem; font-size: 0.75rem; color: var(--ink); }
  .ctc-unmet-item.kind-idle_slot { border-color: color-mix(in srgb, var(--danger) 40%, transparent); background: var(--danger-bg); }
  .ctc-unmet-item.kind-reactive_hit { border-color: var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); color: var(--ink-secondary); }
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
