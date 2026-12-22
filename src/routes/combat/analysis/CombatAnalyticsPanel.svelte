<script lang="ts">
  import { useCombatUi } from "../context";
  import OperatorContributionChart from "./OperatorContributionChart.svelte";
  import ResistanceCurveCard from "./ResistanceCurveCard.svelte";

  const ui = useCombatUi();
  const solution = $derived(ui.store.activeSolution);
</script>

{#if solution}
  <div class="ef-grid-2--lg anl-grid">
    <ResistanceCurveCard {solution} />
    <OperatorContributionChart {solution} />
  </div>
{:else}
  <div class="ef-empty">等待排轴结果生成后显示靶场与输出统计</div>
{/if}

<style>
  .anl-grid { gap: 1rem; }
</style>
