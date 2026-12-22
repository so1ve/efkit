<script lang="ts">
  import { combatStore } from "#lib/stores/combat.svelte";
  import CombatSquadCard from "./CombatSquadCard.svelte";

  let {
    fineTuneSlot = null,
    onInspectTheorycraft,
  }: {
    fineTuneSlot?: number | null;
    onInspectTheorycraft: (slotIndex: number) => void;
  } = $props();

  const slot0CdReduceSec = $derived(
    Math.max(0, ...combatStore.activePanels.map((p) => p?.slot0CdReduceSec ?? 0)),
  );
</script>

<div class="sdg-grid">
  {#each combatStore.resolvedSquad as _slot, idx (`squad-card-${idx}`)}
    <CombatSquadCard
      slotIndex={idx}
      slot0CdReduceSec={idx === 0 ? slot0CdReduceSec : 0}
      isFineTuning={fineTuneSlot === idx}
      onInspectTheorycraft={() => onInspectTheorycraft(idx)}
    />
  {/each}
</div>

<style>
  .sdg-grid {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.625rem;
  }
  @media (min-width: 640px) {
    .sdg-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  @media (min-width: 1280px) {
    .sdg-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  }
</style>
