<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { BookOpen, SlidersHorizontal } from "@lucide/svelte";
  import { getOperatorAtlasEntry } from "#lib/domains/atlas";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { formatPotentialLabel } from "#lib/domains/operators/progression";
  import { registerTourHooks } from "#lib/tour";
  import { ELITE_LABELS } from "#lib/utils/format";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import type { PageData } from "./$types";
  import OperatorBaseSkillsBar from "./OperatorBaseSkillsBar.svelte";
  import OperatorBaseStatsBar from "./OperatorBaseStatsBar.svelte";
  import OperatorBuildPanel from "./OperatorBuildPanel.svelte";
  import OperatorDetailHero from "./OperatorDetailHero.svelte";
  import OperatorDetailNav from "./OperatorDetailNav.svelte";
  import OperatorRecommendedWeapons from "./OperatorRecommendedWeapons.svelte";
  import OperatorRelatedSquads from "./OperatorRelatedSquads.svelte";
  import OperatorSkillsPanel from "./OperatorSkillsPanel.svelte";
  import OperatorTraitsRail from "./OperatorTraitsRail.svelte";

  type DetailTab = "dossier" | "build";

  let { data }: { data: PageData } = $props();

  const currentUrl = $derived(page.shallow?.url ?? page.url);
  const urlTab = $derived<DetailTab>(currentUrl.searchParams.get("tab") === "build" ? "build" : "dossier");
  let tabOverride = $state<DetailTab | null>(null);
  const activeTab = $derived<DetailTab>(tabOverride ?? urlTab);

  function setTab(next: DetailTab) {
    if (next === activeTab) return;
    tabOverride = next;
    const url = new URL(currentUrl.href);
    if (next === "build") url.searchParams.set("tab", "build");
    else url.searchParams.delete("tab");
    void goto(url, { state: page.state, shallow: true, replace: true }).finally(() => {
      tabOverride = null;
    });
  }

  $effect(() =>
    registerTourHooks("operators", {
      setActiveTab: (tab) => {
        if (tab === "dossier") setTab("dossier");
      },
    }),
  );

  const entry = $derived(getOperatorAtlasEntry(data.operatorId));
  const rosterEntry = $derived(rosterStore.roster[data.operatorId]);
  const plannedGoal = $derived(plannerStore.plannedGoalsByOperator.get(data.operatorId));

  const tabItems = $derived<TabItem<DetailTab>[]>([
    { value: "dossier", label: "档案与技能", icon: BookOpen },
    {
      value: "build",
      label: "我的练度",
      icon: SlidersHorizontal,
      badge:
        rosterEntry?.owned
          ? `${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level}${
              rosterEntry.potential > 0 ? ` ${formatPotentialLabel(rosterEntry.potential)}` : ""
            }`
          : "未持有",
    },
  ]);
</script>

<svelte:head>
  <title>{entry ? `${entry.op.name} | EFKit` : "干员 | EFKit"}</title>
</svelte:head>

{#if entry}
  {const op = $derived(entry.op)}

  <div class="od-page">
    <OperatorDetailNav operatorId={op.id} {activeTab} />

    <OperatorDetailHero
      {entry}
      {rosterEntry}
      {plannedGoal}
      {activeTab}
      onSelectTab={setTab}
    />

    <TabsBar
      value={activeTab}
      items={tabItems}
      variant="underline"
      size="md"
      ariaLabel="干员详情分区"
      onchange={setTab}
    />

    {#if activeTab === "build"}
      <OperatorBuildPanel {entry} {rosterEntry} {plannedGoal} />
    {:else}
      {#key op.id}
        <OperatorBaseStatsBar {op} {rosterEntry} />
      {/key}

      <div class="od-combat">
        {#key op.id}
          <OperatorSkillsPanel {entry} {rosterEntry} />
        {/key}
        <OperatorTraitsRail {op} />
      </div>

      <div class="od-related">
        <OperatorRecommendedWeapons
          operatorId={op.id}
          weapons={entry.recommendedWeapons}
        />
        <OperatorRelatedSquads presets={entry.matchingPresets} />
        <OperatorBaseSkillsBar shipOp={entry.shipOp} onOpenBuild={() => setTab("build")} />
      </div>
    {/if}
  </div>
{/if}

<style>
  .od-page { display: flex; flex-direction: column; gap: 0.75rem; max-width: 72rem; margin: 0 auto; }
  .od-combat { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; align-items: start; margin-top: 0.25rem; }
  .od-related { display: flex; flex-direction: column; gap: 1.5rem; margin-top: 0.75rem; }
  @media (max-width: 479px) {
    .od-page { gap: 0.625rem; }
    .od-related { margin-top: 0.875rem; }
  }
  @media (min-width: 1024px) {
    .od-combat { grid-template-columns: minmax(0, 1.48fr) minmax(18.5rem, 0.92fr); }
  }
</style>
