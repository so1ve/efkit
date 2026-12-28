<script lang="ts">
  import { Swords } from "@lucide/svelte";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/atlas";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { combatPresetHref, operatorAtlasHref } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";

  let {
    presets,
  }: {
    presets: OperatorAtlasEntry["matchingPresets"];
  } = $props();
</script>

{#if presets.length > 0}
  <section>
    <h2 class="ef-sec-title">{t.squads} <span>({presets.length})</span></h2>
    <div class="ors-grid">
      {#each presets as preset (preset.id)}
        <div class="ef-panel ors-card">
          <div class="ors-top">
            <strong>{preset.name}</strong>
            <span class="ef-badge">{preset.badge}</span>
          </div>
          <SquadLineupStrip
            members={preset.members}
            size="sm"
            showWeapons
            roster={rosterStore.roster}
            plannedOperatorIds={plannerStore.plannedOperatorIds}
            getMemberHref={(m) => operatorAtlasHref(m.operatorId)}
          />
          <p class="ors-desc">{preset.description}</p>
          <a href={combatPresetHref(preset.id)} class="ef-btn ef-btn--sm">
            <Swords size={12} /><span>载入排轴</span>
          </a>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  h2 { margin-bottom: 0.625rem; font-size: 0.9375rem; }
  h2 span { color: var(--ink-muted); font-weight: 500; }
  .ors-grid { display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.75rem; }
  @media (min-width: 768px) { .ors-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ors-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .ors-card { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; min-width: 0; }
  .ors-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.8125rem; }
  .ors-desc { flex: 1; margin: 0; font-size: 0.75rem; line-height: 1.6; color: var(--ink-secondary); }
</style>
