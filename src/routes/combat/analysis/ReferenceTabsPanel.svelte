<script lang="ts">
  import { BarChart3, GitBranch, ListOrdered, Table2 } from "@lucide/svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { useCombatUi, type CombatReferenceTab } from "../context";
  import CombatTheorycraftPanel from "../sheets/CombatTheorycraftPanel.svelte";
  import CombatRotationAuditPanel from "../track/CombatRotationAuditPanel.svelte";
  import CombatSynergyPanel from "./CombatSynergyPanel.svelte";
  import OperatorContributionChart from "./OperatorContributionChart.svelte";
  import ResistanceCurveCard from "./ResistanceCurveCard.svelte";

  const ui = useCombatUi();

  const solution = $derived(combatStore.activeSolution);
  const synergy = $derived(combatStore.synergyReport);
  const issueCount = $derived(
    (solution?.issues ?? []).filter((i) => i.severity === "error" || i.severity === "warn").length,
  );

  const tabItems = $derived<TabItem<CombatReferenceTab>[]>([
    { value: "theorycraft", label: "拉表与专精", icon: Table2 },
    {
      value: "synergy",
      label: "配队契合",
      icon: GitBranch,
      badge: synergy ? `${synergy.compatibilityScore}%` : null,
    },
    { value: "analytics", label: "靶场与输出", icon: BarChart3 },
    {
      value: "audit",
      label: "排轴诊断与明细",
      icon: ListOrdered,
      badge: issueCount > 0 ? issueCount : null,
    },
  ]);
</script>

{#if solution}
  <section class={["rtp-root", combatStore.isSolving && !combatStore.isCustom && "is-stale"]}>
    <TabsBar
      bind:value={ui.referenceTab}
      items={tabItems}
      variant="underline"
      size="md"
      ariaLabel="深度数据分析视图"
    />

    <div class="rtp-panel">
      {#if ui.referenceTab === "theorycraft"}
        <CombatTheorycraftPanel />
      {:else if ui.referenceTab === "synergy"}
        <CombatSynergyPanel />
      {:else if ui.referenceTab === "analytics"}
        <div class="ef-grid-2--lg rtp-anl-grid">
          <ResistanceCurveCard {solution} />
          <OperatorContributionChart {solution} />
        </div>
      {:else}
        <CombatRotationAuditPanel />
      {/if}
    </div>
  </section>
{/if}

<style>
  .rtp-root { display: flex; flex-direction: column; gap: 0.75rem; transition: opacity 0.15s ease; }
  .rtp-root.is-stale { opacity: 0.55; }
  .rtp-panel { min-width: 0; }
  .rtp-anl-grid { gap: 1rem; }
</style>
