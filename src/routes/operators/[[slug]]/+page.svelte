<script lang="ts">
  import { goto } from "$app/navigation";
  import { Users } from "@lucide/svelte";
  import { ELEMENT_COLORS, ELEMENT_LABELS } from "#lib/domains/combat";
  import {
    getAllAtlasOperatorIds,
    getOperatorAtlasEntry,
  } from "#lib/domains/operators/atlas";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { plannerStore, rosterStore } from "#lib/stores";
  import { BottomSheet, SegmentedControl } from "#lib/components/ui";
  import { OperatorAvatar } from "#lib/components/game";
  import { rarityColorVar } from "#lib/utils/format";
  import type { PageData } from "./$types";
  import AtlasHeroHeader from "./AtlasHeroHeader.svelte";
  import AtlasRelatedSquads from "./AtlasRelatedSquads.svelte";
  import AtlasStatsCard from "./AtlasStatsCard.svelte";
  import OperatorDirectory from "./OperatorDirectory.svelte";
  import OperatorSkillCard from "./OperatorSkillCard.svelte";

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

  let mobilePickerOpen = $state(false);
  let skillLevel = $state(12);

  const totalOperatorCount = $derived(getAllAtlasOperatorIds().length);
  const entry = $derived(getOperatorAtlasEntry(data.operatorId));
  const rosterEntry = $derived(rosterStore.roster[data.operatorId]);
  const plannedGoal = $derived(plannerStore.plannedGoalsByOperator.get(data.operatorId));

  function selectOperator(id: OperatorId) {
    const slug = OPERATOR_META[id]?.slug;
    if (slug) void goto(`/operators/${slug}`);
    mobilePickerOpen = false;
  }
</script>

<svelte:head>
  <title>{entry ? `${entry.combatOp.name} 干员图鉴 | efkit` : "干员图鉴 | efkit"}</title>
</svelte:head>

{#if entry}
  {const combatOp = $derived(entry.combatOp)}

  <div class="atlas-layout">
    <div data-tour="atlas-directory" class="atlas-mobile-bar">
      <div class="atlas-mob-id">
        <OperatorAvatar name={combatOp.id} size="sm" />
        <div class="atlas-mob-meta">
          <div class="atlas-mob-line">
            <span class="ef-trunc atlas-mob-name">{combatOp.name}</span>
            <span class="atlas-mob-rarity tabular-nums" style:color={rarityColorVar(combatOp.rarity)}>
              {combatOp.rarity}★
            </span>
          </div>
          <span class="atlas-mob-elem" style:color={ELEMENT_COLORS[combatOp.element]}>
            {ELEMENT_LABELS[combatOp.element]}{entry.professionLabel ? ` / ${entry.professionLabel}` : ""}
          </span>
        </div>
      </div>
      <button type="button" class="ef-btn" onclick={() => (mobilePickerOpen = true)}>
        <Users size={14} /><span>切换干员 ({totalOperatorCount})</span>
      </button>
    </div>

    <BottomSheet
      bind:open={mobilePickerOpen}
      title="选择干员 ({totalOperatorCount})"
      maxHeight="84dvh"
    >
      <OperatorDirectory selectedOperatorId={combatOp.id} onPick={selectOperator} />
    </BottomSheet>

    <aside data-tour="atlas-directory" class="ef-panel atlas-sidebar">
      <div class="atlas-side-head">
        <h1>干员图鉴</h1>
        <span class="ef-badge tabular-nums">{totalOperatorCount} 名</span>
      </div>
      <OperatorDirectory selectedOperatorId={combatOp.id} onPick={selectOperator} />
    </aside>

    <div class="atlas-main">
      <AtlasHeroHeader {entry} {rosterEntry} {plannedGoal} />

      <AtlasStatsCard {entry} {rosterEntry} />

      <section data-tour="atlas-skills" class="atlas-sec">
        <div class="atlas-sec-head">
          <h2>战斗技能</h2>
          <div class="atlas-sec-ctrl">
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
                同步名册等级
              </button>
            {/if}
          </div>
        </div>
        <div class="atlas-skills-grid">
          {#each SKILL_SLOTS as slot (`${combatOp.id}-${slot.key}`)}
            <OperatorSkillCard
              op={combatOp}
              slotKey={slot.key}
              slotLabel={slot.label}
              ringColor={slot.ringColor}
              ringBg={slot.ringBg}
              skill={combatOp.skills[slot.key]}
              {skillLevel}
              defaultTriggerRule={entry.comboTriggerRule}
            />
          {/each}
        </div>
      </section>

      <AtlasRelatedSquads {entry} onPickOperator={selectOperator} />
    </div>
  </div>
{/if}

<style>
  .atlas-layout { display: flex; flex-direction: column; gap: 1rem; }
  @media (min-width: 1024px) { .atlas-layout { flex-direction: row; align-items: flex-start; } }
  .atlas-mobile-bar { position: sticky; top: 2.75rem; z-index: 20; display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.5rem 0.625rem; border-radius: 6px; border: 1px solid var(--border); background: color-mix(in srgb, var(--surface) 95%, transparent); backdrop-filter: blur(10px); }
  @media (min-width: 1024px) { .atlas-mobile-bar { display: none; } }
  .atlas-mob-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .atlas-mob-meta { min-width: 0; }
  .atlas-mob-line { display: flex; align-items: center; gap: 0.35rem; }
  .atlas-mob-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .atlas-mob-rarity { font-size: 0.6875rem; font-weight: 700; }
  .atlas-mob-elem { font-size: 0.65rem; font-weight: 600; }
  .atlas-sidebar { display: none; }
  @media (min-width: 1024px) { .atlas-sidebar { position: sticky; top: 4.25rem; display: flex; flex-direction: column; width: 272px; flex-shrink: 0; max-height: calc(100vh - 5.25rem); padding: 0.75rem; } }
  .atlas-side-head { display: flex; align-items: center; justify-content: space-between; padding-bottom: 0.5rem; margin-bottom: 0.625rem; border-bottom: 1px solid var(--border-subtle); }
  .atlas-side-head h1 { margin: 0; font-size: 0.875rem; font-weight: 700; }
  .atlas-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1rem; }
  .atlas-sec { display: flex; flex-direction: column; gap: 0.625rem; }
  .atlas-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .atlas-sec-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .atlas-sec-ctrl { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .atlas-skills-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1280px) { .atlas-skills-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
