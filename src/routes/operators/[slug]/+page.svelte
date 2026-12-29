<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { BookOpen, SlidersHorizontal } from "@lucide/svelte";
  import {
    ensureAtlasCatalog,
    getOperatorAtlasEntry,
    isAtlasCatalogLoaded,
  } from "#lib/domains/atlas";
  import { ensureCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
  import { ensureCombatPresets, isCombatPresetsLoaded } from "#lib/domains/combat/presets";
  import { ensureShipCatalog, isShipCatalogLoaded } from "#lib/domains/dijiang/catalog";
  import { ensureEssenceCatalog, isEssenceCatalogLoaded } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { ensurePlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
  import { ensureWeaponsMeta, isWeaponsMetaLoaded } from "#lib/domains/weapons/catalog";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { registerTourHooks } from "#lib/tour";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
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

  const gate = useCatalogGate(
    () =>
      isAtlasCatalogLoaded() &&
      isCombatCatalogLoaded() &&
      isCombatPresetsLoaded() &&
      isShipCatalogLoaded() &&
      isPlannerCatalogLoaded() &&
      isEssenceCatalogLoaded() &&
      isWeaponsMetaLoaded(),
    () =>
      Promise.all([
        ensureAtlasCatalog(),
        ensureCombatCatalog(),
        ensureCombatPresets(),
        ensureShipCatalog(),
        ensurePlannerCatalog(),
        ensureEssenceCatalog(),
        ensureWeaponsMeta(),
      ]),
  );

  const entry = $derived(gate.ready ? getOperatorAtlasEntry(data.operatorId) : null);
  const titleName = $derived(entry?.op.name ?? OPERATOR_META[data.operatorId]?.name ?? "干员");
  const rosterEntry = $derived(rosterStore.roster[data.operatorId]);
  const plannedGoal = $derived(plannerStore.plannedGoalsByOperator.get(data.operatorId));

  const tabItems: readonly TabItem<DetailTab>[] = [
    { value: "dossier", label: "档案与技能", icon: BookOpen },
    { value: "build", label: "我的练度", icon: SlidersHorizontal },
  ];
</script>

<svelte:head>
  <title>{titleName} | EFKit</title>
</svelte:head>

{#if !gate.ready}
  {#if gate.error}
    <div class="od-page">
      <div class="ef-empty" role="alert">
        <span>干员档案数据加载失败：{gate.error}</span>
        <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
          重试
        </button>
      </div>
    </div>
  {:else}
    <ProgressBar fixedTop active label="正在加载干员档案" />
  {/if}
{:else if entry}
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
      <OperatorBuildPanel {entry} {rosterEntry} />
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
{:else}
  <div class="od-page">
    <div class="ef-empty">
      <span>未找到该干员的档案数据。</span>
      <a href="/operators" class="ef-btn ef-btn--sm">返回全部干员</a>
    </div>
  </div>
{/if}

<style>
  .od-page { display: flex; flex-direction: column; gap: 0.75rem; max-width: 76rem; margin: 0 auto; }
  .od-combat { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; align-items: start; margin-top: 0.25rem; }
  .od-related { display: flex; flex-direction: column; gap: 1.5rem; margin-top: 0.75rem; }
  @media (max-width: 639px) {
    .od-page { gap: 0.625rem; }
    .od-related { margin-top: 0.875rem; }
  }
  @media (min-width: 1024px) {
    .od-combat { grid-template-columns: minmax(0, 1.48fr) minmax(18.5rem, 0.92fr); }
  }
</style>
