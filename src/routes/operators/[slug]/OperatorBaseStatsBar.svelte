<script lang="ts">
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import {
    computeAtlasBaseStatsAsync,
    getAtlasMilestoneStats,
    type AtlasBaseStats,
    type AtlasOperator,
  } from "#lib/domains/atlas";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { ELITE_LABELS } from "#lib/utils/format";

  let { op, rosterEntry }: { op: AtlasOperator; rosterEntry?: OperatorProfileEntry } = $props();

  const presets = [
    { elite: 4, level: 90, label: t.level90 },
    { elite: 3, level: 80, label: t.level80 },
  ];
  const labels = { hp: t.hp, atk: t.atk, ...ATTR_KEY_LABELS };
  const keys = ["hp", "atk", "str", "agi", "wisd", "will"] as const;
  let selection = $state<{ elite: number; level: number } | "roster" | null>(null);
  const effectiveSelection = $derived(
    selection ?? (rosterEntry?.owned ? "roster" : presets[0]),
  );
  const useRoster = $derived(effectiveSelection === "roster" && !!rosterEntry?.owned);
  const preview = $derived(
    effectiveSelection === "roster"
      ? (rosterEntry?.owned ? rosterEntry : presets[0])
      : effectiveSelection,
  );
  const stats = $derived(
    getAtlasMilestoneStats(op, preview.level, preview.elite) ??
      computeAtlasBaseStatsAsync(op, preview.level, preview.elite),
  );
</script>

{#snippet metrics(values?: AtlasBaseStats)}
  <dl class="metrics tabular-nums" aria-busy={!values}>
    {#each keys as key (key)}
      <div class={{ primary: key === op.mainAttr }}>
        <dt>
          {labels[key]}
          {#if key === op.mainAttr}
            <span class="role">{t.primary}</span>
          {:else if key === op.subAttr}
            <span class="role">{t.secondary}</span>
          {/if}
        </dt>
        <dd class="font-display-num">{values ? values[key].toLocaleString() : "—"}</dd>
      </div>
    {/each}
  </dl>
{/snippet}

<section class="ef-panel">
  <header>
    <h2 class="ef-sec-title">
      {t.stats}
      <span class="ef-sec-meta tabular-nums">E{preview.elite} Lv.{preview.level}</span>
    </h2>
    <div class="presets">
      {#each presets as preset (preset.level)}
        {const active = $derived(!useRoster && preview.elite === preset.elite && preview.level === preset.level)}
        <button
          type="button"
          class={["ef-btn ef-btn--xs", active && "ef-btn--dark"]}
          aria-pressed={active}
          onclick={() => (selection = preset)}
        >{preset.label}</button>
      {/each}
      <button
        type="button"
        class={["ef-btn ef-btn--xs", useRoster && "ef-btn--dark"]}
        aria-pressed={useRoster}
        disabled={!rosterEntry?.owned}
        onclick={() => (selection = "roster")}
      >{t.currentBuild}</button>
    </div>
    <StageLevelControl
      stageLabels={ELITE_LABELS}
      stage={preview.elite}
      level={preview.level}
      showMilestones={false}
      inline
      ariaLabelPrefix="{op.name} {t.statsPreview}"
      onchange={(elite, level) => (selection = { elite, level })}
    />
  </header>
  {#await stats}
    {@render metrics()}
  {:then values}
    {@render metrics(values)}
  {:catch}
    <p role="alert">{t.statsError}</p>
  {/await}
</section>

<style>
  header, h2, .presets, dt { display: flex; align-items: center; }
  header { flex-wrap: wrap; gap: 0.5rem 0.875rem; padding: 0.5rem 0.875rem; }
  h2 { margin-right: auto; gap: 0.5rem; }
  h2 span { font-weight: 500; }
  .presets { gap: 0.25rem; }
  .metrics { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); margin: 0; border-top: 1px solid var(--border-subtle); }
  .metrics > div {
    display: flex; align-items: center; justify-content: space-between; gap: 0.25rem;
    padding: 0.625rem 0.875rem;
  }
  .metrics > div + div { border-left: 1px solid var(--border-subtle); }
  .metrics > div:nth-child(3) { border-left-color: var(--border-strong); }
  dt { gap: 0.375rem; font-size: 0.75rem; color: var(--ink-muted); }
  dd { margin: 0; font-size: 1.25rem; font-weight: 600; line-height: 1.1; }
  .role { padding: 0 0.25rem; border-radius: var(--radius-xs); background: var(--surface-subtle); font-size: 0.625rem; font-weight: 700; line-height: 1.5; }
  .primary { background: var(--accent-bg); }
  .primary dt { color: var(--ink); font-weight: 600; }
  .primary .role { background: var(--accent); color: var(--accent-ink); }
  p { margin: 0; padding: 0.625rem 0.875rem; font-size: 0.75rem; color: var(--danger); }
  @media (max-width: 799px) {
    .metrics { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .metrics > div:nth-child(4) { border-left: 0; }
    .metrics > div:nth-child(n+4) { border-top: 1px solid var(--border-subtle); }
  }
  @media (max-width: 479px) {
    header { gap: 0.5rem; padding: 0.625rem; justify-content: space-between; }
    header :global(.sl-inline), header :global(.sl-group), header :global(.sl-pill) { flex: 1; }
    .metrics > div { padding: 0.5rem; gap: 0.125rem; }
    dt { gap: 0.25rem; font-size: 0.6875rem; }
    dd { font-size: 1.0625rem; }
  }
  @media (max-width: 359px) {
    h2 { flex-direction: column; align-items: flex-start; gap: 0.125rem; }
  }
</style>
