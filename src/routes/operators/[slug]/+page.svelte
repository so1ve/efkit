<script lang="ts">
  import { replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { BookOpen, SlidersHorizontal } from "@lucide/svelte";
  import { getOperatorAtlasEntry } from "#lib/domains/operators/atlas";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { ELITE_LABELS } from "#lib/utils/format";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import type { PageData } from "./$types";
  import AtlasRelatedSquads from "./AtlasRelatedSquads.svelte";
  import AtlasStatsCard from "./AtlasStatsCard.svelte";
  import OperatorBuildPanel from "./OperatorBuildPanel.svelte";
  import OperatorDetailHero from "./OperatorDetailHero.svelte";
  import OperatorDetailNav from "./OperatorDetailNav.svelte";
  import OperatorSkillCard from "./OperatorSkillCard.svelte";

  type DetailTab = "dossier" | "build";

  let { data }: { data: PageData } = $props();

  const SKILL_LEVEL_OPTIONS = [
    { value: 1, label: "Lv.1" },
    { value: 6, label: "Lv.6" },
    { value: 9, label: "Lv.9" },
    { value: 10, label: "专一" },
    { value: 11, label: "专二" },
    { value: 12, label: "专三" },
  ] as const;

  const SKILL_SLOTS = [
    { key: "attack" as const, label: "普通攻击", ringColor: "#64748b", ringBg: "#1e242c" },
    { key: "battle" as const, label: "战技", ringColor: "#4d7bb0", ringBg: "#1c232d" },
    { key: "combo" as const, label: "连携技", ringColor: "#34d399", ringBg: "#182428" },
    { key: "ultimate" as const, label: "终结技", ringColor: "#f2ca27", ringBg: "#1e2129" },
  ];

  let activeTab = $state<DetailTab>("dossier");
  let skillLevel = $state(12);

  $effect(() => {
    activeTab = page.url.searchParams.get("tab") === "build" ? "build" : "dossier";
  });

  function setTab(next: DetailTab) {
    activeTab = next;
    const url = new URL(page.url.href);
    if (next === "build") url.searchParams.set("tab", "build");
    else url.searchParams.delete("tab");
    if (url.href !== page.url.href) void replaceState(url, page.state);
  }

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
          ? `${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level}`
          : "未持有",
    },
  ]);
</script>

<svelte:head>
  <title>{entry ? `${entry.op.name} | efkit` : "干员 | efkit"}</title>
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
      <AtlasStatsCard {entry} {rosterEntry} onOpenBuild={() => setTab("build")} />

      <section data-tour="atlas-skills" class="od-sec">
        <div class="od-sec-head">
          <h2>战斗技能</h2>
          <div class="od-sec-ctrl">
            <SegmentedControl
              value={skillLevel}
              options={SKILL_LEVEL_OPTIONS}
              ariaLabel="技能预览等级"
              onchange={(v) => (skillLevel = v)}
            />
            {#if rosterEntry?.owned}
              <button
                type="button"
                class="ef-btn ef-btn--sm"
                onclick={() => (skillLevel = rosterEntry.skills[1] ?? 9)}
              >
                同步当前练度
              </button>
            {/if}
          </div>
        </div>
        <div class="od-skills-grid">
          {#each SKILL_SLOTS as slot (`${op.id}-${slot.key}`)}
            <OperatorSkillCard
              slotKey={slot.key}
              slotLabel={slot.label}
              ringColor={slot.ringColor}
              ringBg={slot.ringBg}
              skill={op.skills[slot.key]}
              {skillLevel}
              defaultTriggerRule={entry.comboTriggerRule}
            />
          {/each}
        </div>
      </section>

      <AtlasRelatedSquads {entry} />
    {/if}
  </div>
{/if}

<style>
  .od-page { display: flex; flex-direction: column; gap: 1rem; max-width: 72rem; margin: 0 auto; }
  .od-sec { display: flex; flex-direction: column; gap: 0.625rem; }
  .od-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .od-sec-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .od-sec-ctrl { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .od-skills-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1024px) { .od-skills-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
