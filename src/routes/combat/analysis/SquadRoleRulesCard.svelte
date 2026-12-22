<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { SynergyOperatorLoopItem } from "#lib/domains/combat/synergy/types";

  let {
    operatorLoops,
    onInspectSlot,
  }: {
    operatorLoops: readonly SynergyOperatorLoopItem[];
    onInspectSlot?: (slotIndex: number) => void;
  } = $props();
</script>

<section class="srr-card">
  <div class="srr-head">
    <h2 class="srr-title">队伍分工与连携条件</h2>
  </div>

  <div class="srr-loops">
    {#each operatorLoops as op (`loop-${op.slot}-${op.operatorName}`)}
      <div class="srr-item">
        <div class="srr-top">
          <div class="srr-id">
            <span class="srr-slot font-display-num">0{op.slot + 1}</span>
            {#if onInspectSlot}
              <button type="button" class="srr-op-btn" title="查看 {op.operatorName} 能力详情" onclick={() => onInspectSlot(op.slot)}>
                <OperatorAvatar name={op.operatorName} size="xs" />
                <span class="ef-trunc srr-name">{op.operatorName}</span>
              </button>
            {:else}
              <OperatorAvatar name={op.operatorName} size="xs" />
              <span class="ef-trunc srr-name">{op.operatorName}</span>
            {/if}
            <span class="srr-chip">{op.roleLabel}</span>
            {#if op.comboStatus === "idle"}
              <span class="srr-chip is-danger">未参战</span>
            {/if}
            {#if op.activeStance}
              <span class="srr-chip is-auto">{op.activeStance}</span>
            {/if}
          </div>
          <span class="srr-casts font-display-num tabular-nums">
            战{op.battleCasts} / 连{op.comboCasts} / 终{op.ultCasts}
          </span>
        </div>

        <div class="srr-rel">
          <span>
            触发来源：
            <strong>
              {op.comboStatus === "idle"
                ? "全程未出手"
                : op.triggeredBy.length > 0
                  ? op.triggeredBy.join("、")
                  : op.comboStatus === "reactive_hit"
                    ? "敌方攻击"
                    : "无触发"}
            </strong>
          </span>
          <span>
            触发队友：
            <strong>{op.triggersOthers.length > 0 ? op.triggersOthers.join("、") : "直伤/增益"}</strong>
          </span>
        </div>

        <p class="srr-hint">{op.triggerHint}</p>
      </div>
    {/each}
  </div>
</section>

<style>
  .srr-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.875rem; }
  @media (min-width: 640px) { .srr-card { padding: 1rem; } }
  .srr-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .srr-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .srr-loops { margin-top: 0.75rem; display: grid; grid-template-columns: 1fr; gap: 0.625rem; }
  @media (min-width: 640px) { .srr-loops { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .srr-item { display: flex; flex-direction: column; gap: 0.375rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); padding: 0.625rem; font-size: 0.75rem; }
  .srr-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .srr-id { display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .srr-slot { border-radius: 4px; background: var(--surface); padding: 0.0625rem 0.25rem; font-size: 0.625rem; font-weight: 700; color: var(--ink-muted); }
  .srr-op-btn { display: inline-flex; min-width: 0; align-items: center; gap: 0.375rem; border: 0; background: transparent; padding: 0; color: var(--ink); }
  .srr-op-btn:hover { text-decoration: underline; }
  .srr-name { font-weight: 700; color: var(--ink); }
  .srr-chip { flex-shrink: 0; border-radius: 4px; background: var(--surface); padding: 0.0625rem 0.25rem; font-size: 0.625rem; font-weight: 600; color: var(--ink-secondary); }
  .srr-chip.is-danger { border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent); background: var(--danger-bg); font-weight: 700; color: var(--danger); }
  .srr-chip.is-auto { background: var(--auto-bg); color: var(--auto); }
  .srr-casts { flex-shrink: 0; font-size: 0.6875rem; color: var(--ink-muted); white-space: nowrap; }
  .srr-rel { display: flex; flex-wrap: wrap; column-gap: 0.625rem; row-gap: 0.125rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .srr-rel strong { font-weight: 600; color: var(--ink); }
  .srr-hint { margin: 0; font-size: 0.6875rem; line-height: 1.4; color: var(--ink-muted); }
</style>
