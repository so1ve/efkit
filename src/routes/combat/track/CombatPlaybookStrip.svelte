<script lang="ts">
  import type { ScenarioMode, TierSolutionReport } from "#lib/domains/combat/api.gen";
  import { deriveCombatPlaybook } from "#lib/domains/combat/playbook";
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
        <dt class={["cpb-tag", `is-${item.key}`]}>{item.label}</dt>
        <dd class="cpb-txt">{item.summary}</dd>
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
  @media (min-width: 860px) {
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
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 5px;
    font-size: 0.656rem;
    font-weight: 700;
    line-height: 1.5;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  .cpb-tag.is-sp {
    border-color: var(--auto-border);
    background: var(--auto-bg);
    color: var(--auto);
  }
  .cpb-tag.is-combo {
    border-color: color-mix(in srgb, var(--ok) 45%, transparent);
    background: color-mix(in srgb, var(--ok) 12%, var(--surface));
    color: var(--ok);
  }
  .cpb-tag.is-burst {
    border-color: color-mix(in srgb, var(--accent) 65%, transparent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  .cpb-txt {
    margin: 0;
    min-width: 0;
    color: var(--ink);
    font-weight: 500;
  }
</style>
