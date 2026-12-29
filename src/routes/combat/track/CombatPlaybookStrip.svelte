<script lang="ts">
  import type { ScenarioMode, TierSolutionReport } from "#lib/domains/combat/api.gen";
  import { deriveCombatPlaybook } from "#lib/i18n/combat-playbook";
  import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";

  let {
    solution,
    scenario,
  }: {
    solution: TierSolutionReport;
    scenario: ScenarioMode;
  } = $props();

  const rules = $derived(deriveCombatPlaybook(solution, scenario));
</script>

{#if rules.length > 0}
  <dl class="cpb-strip" aria-label={COMBAT_TRACK_LABELS.playbookAriaLabel}>
    {#each rules as item (item.key)}
      <div class="cpb-item">
        <dt
          class={[
            "ef-badge cpb-tag",
            item.comboOrder?.hasConflict
              ? "ef-badge--warn"
              : item.key === "sp"
                ? "ef-badge--auto"
                : item.key === "combo"
                  ? "ef-badge--ok"
                  : item.key === "burst"
                    ? "ef-badge--accent"
                    : "",
          ]}
        >{item.label}</dt>
        <dd class="cpb-txt">
          {#if item.comboOrder}
            {#if item.comboOrder.hasConflict}
              <span class="cpb-order-warn">存在冲突（同亮先后矛盾，无法用单一设置复现）</span>
            {:else}
              <strong class="cpb-order-seq">{item.comboOrder.operatorNames.join(" > ")}</strong>{#if !item.comboOrder.constrained}<span class="cpb-order-muted">（默认即可）</span>{/if}
            {/if}
            {#if item.comboOrder.tailSummary}
              <span class="cpb-order-tail">；{item.comboOrder.tailSummary}</span>
            {/if}
          {:else}
            {item.summary}
          {/if}
        </dd>
      </div>
    {/each}
  </dl>
{/if}

<style>
  .cpb-strip {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.35rem 1rem;
    margin: 0;
    border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
    padding: 0.55rem 0.75rem;
  }
  @media (min-width: 640px) {
    .cpb-strip {
      padding: 0.6rem 1rem;
    }
  }
  @media (min-width: 768px) {
    .cpb-strip {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .cpb-item {
    display: flex;
    min-width: 0;
    align-items: baseline;
    gap: 0.45rem;
    font-size: 0.73rem;
    line-height: 1.45;
  }
  .cpb-tag {
    flex-shrink: 0;
    font-weight: 700;
  }
  .cpb-txt {
    margin: 0;
    min-width: 0;
    color: var(--ink);
    font-weight: 500;
  }
  .cpb-order-seq {
    font-weight: 700;
    color: var(--ink);
  }
  .cpb-order-muted {
    color: var(--ink-muted);
  }
  .cpb-order-tail {
    color: var(--ink-secondary);
  }
  .cpb-order-warn {
    font-weight: 600;
    color: var(--warn);
  }
</style>
