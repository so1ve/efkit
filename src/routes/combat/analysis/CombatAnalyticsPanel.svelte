<script lang="ts">
  import { useCombatUi } from "../context";
  import OperatorContributionChart from "./OperatorContributionChart.svelte";
  import ResistanceCurveCard from "./ResistanceCurveCard.svelte";

  const ui = useCombatUi();
  const solution = $derived(ui.store.activeSolution);
</script>

{#if solution}
  <div class="anl-grid">
    <ResistanceCurveCard {solution} />
    <OperatorContributionChart {solution} />
  </div>
{:else}
  <div class="ef-empty">等待排轴结果生成后显示靶场与输出统计</div>
{/if}

<style>
  .anl-grid { display: grid; grid-template-columns: 1fr; align-items: start; gap: 1rem; }
  @media (min-width: 1024px) { .anl-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
