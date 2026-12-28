<script lang="ts">
  import { combatStore } from "#lib/stores/combat.svelte";
  import { useCombatUi } from "../context";
  import BuffCoverageList from "./BuffCoverageList.svelte";
  import ComboTriggerChainList from "./ComboTriggerChainList.svelte";
  import SquadRoleRulesCard from "./SquadRoleRulesCard.svelte";
  import SynergyScoreCard from "./SynergyScoreCard.svelte";

  const ui = useCombatUi();
  const synergy = $derived(combatStore.synergyReport);
</script>

{#if synergy}
  <div class="syn-grid">
    <div class="syn-col syn-col--left">
      <SynergyScoreCard {synergy} />
      <BuffCoverageList items={synergy.buffCoverage} />
    </div>
    <div class="syn-col syn-col--right">
      <ComboTriggerChainList edges={synergy.edges} unmetTriggers={synergy.unmetTriggers} />
      <SquadRoleRulesCard
        operatorLoops={synergy.operatorLoops}
        onInspectSlot={(slotIdx) => ui.openInspector(slotIdx)}
      />
    </div>
  </div>
{:else}
  <div class="ef-empty">等待排轴结果生成后显示配队契合分析</div>
{/if}

<style>
  .syn-grid { display: grid; grid-template-columns: 1fr; align-items: start; gap: 1rem; }
  @media (min-width: 1024px) {
    .syn-grid { grid-template-columns: repeat(12, minmax(0, 1fr)); }
    .syn-col--left { grid-column: span 5 / span 5; }
    .syn-col--right { grid-column: span 7 / span 7; }
  }
  .syn-col { display: flex; flex-direction: column; gap: 1rem; min-width: 0; }
</style>
