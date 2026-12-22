<script lang="ts">
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import CollapsibleSection from "#lib/components/ui/CollapsibleSection.svelte";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { formatSkillLevel } from "#lib/domains/planner/constants";
  import { computeGoalCost } from "#lib/domains/planner/cost";
  import {
    resolveGoalWithRoster,
    type UpgradeGoal,
  } from "#lib/domains/planner/goal";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import {
    computeVerticalEdge,
    efDropZone,
    type PlannerGoalDragPayload,
  } from "#lib/utils/dnd.svelte";
  import { usePlannerUi } from "./context";
  import GoalCardSummaryRow from "./GoalCardSummaryRow.svelte";
  import GoalCostBreakdown from "./GoalCostBreakdown.svelte";
  import GoalTargetEditor from "./GoalTargetEditor.svelte";
  import GoalWeaponSection from "./GoalWeaponSection.svelte";

  let {
    goal,
    goalIndex,
  }: {
    goal: UpgradeGoal;
    goalIndex: number;
  } = $props();

  const ui = usePlannerUi();
  let dropEdge = $state<"before" | "after" | null>(null);

  const expanded = $derived(ui.isExpanded(goal.operatorId));
  const rosterEntry = $derived(rosterStore.roster[goal.operatorId]);
  const resolved = $derived(resolveGoalWithRoster(goal, rosterEntry));
  const cost = $derived(computeGoalCost(goal, rosterEntry));
  const essenceWeapon = $derived(
    goal.includeWeapon && resolved.weaponId
      ? getEssenceCatalog().weapons[resolved.weaponId]
      : undefined,
  );
  const essenceStop = $derived(
    essenceWeapon ? ui.getEssenceStop(essenceWeapon.id) : null,
  );
  const essenceGraduated = $derived(
    essenceWeapon ? ui.essenceGradSet.has(essenceWeapon.id) : false,
  );
  const inEssenceList = $derived(
    essenceWeapon ? ui.essenceSelectedSet.has(essenceWeapon.id) : false,
  );
  const collapseSummary = $derived(
    `技能 ${resolved.targetSkills.map(formatSkillLevel).join("/")}${goal.includeWeapon ? " + 配套武器" : ""}`,
  );
</script>

<section
  data-testid="planner-goal-card-{resolved.operatorName}"
  class={["ef-panel goal-card", !goal.enabled && "is-disabled"]}
  {@attach efDropZone({
    accept: (p): p is PlannerGoalDragPayload =>
      p.channel === "planner-goal" && !(p.mode === "reorder" && p.operatorId === goal.operatorId),
    computePosition: (_x, y, el) => computeVerticalEdge(el, y),
    onStateChange: ({ isOver, position }) => (dropEdge = isOver ? position : null),
    onDrop: (p, pos) => ui.dropGoalAt(goalIndex, p, pos),
  })}
>
  {#if dropEdge === "before"}
    <span class="drop-bar drop-bar--top" aria-hidden="true"></span>
  {:else if dropEdge === "after"}
    <span class="drop-bar drop-bar--bot" aria-hidden="true"></span>
  {/if}

  <GoalCardSummaryRow {goal} {resolved} {cost} {goalIndex} />

  <div class="goal-body">
    {#if !expanded}
      <GoalCostBreakdown
        {resolved}
        {cost}
        compact
        onShowMore={() => ui.setExpanded(goal.operatorId, true)}
      />
      {#if essenceWeapon}
        <WeaponEssenceBar
          weapon={essenceWeapon}
          stop={essenceStop}
          graduated={essenceGraduated}
          {inEssenceList}
          onToggleGraduated={() => essenceStore.toggleGraduated(essenceWeapon.id)}
          onToggleInEssenceList={() => essenceStore.toggleSelected(essenceWeapon.id)}
        />
      {/if}
    {/if}

    <CollapsibleSection
      bind:open={() => expanded, (next) => ui.setExpanded(goal.operatorId, next)}
      title="细调目标与武器"
      summary={expanded ? "" : collapseSummary}
      class="goal-col"
    >
      <GoalTargetEditor {goal} {resolved} />
      <GoalWeaponSection {goal} {resolved} {essenceWeapon} />
      <GoalCostBreakdown {resolved} {cost} />
    </CollapsibleSection>
  </div>
</section>

<style>
  .goal-card { position: relative; transition: opacity 0.14s ease; }
  .goal-card.is-disabled { opacity: 0.55; }
  .drop-bar {
    position: absolute; inset-inline: 0; height: 4px; border-radius: 999px;
    background: var(--accent-bright); pointer-events: none; z-index: 5;
  }
  .drop-bar--top { top: -5px; }
  .drop-bar--bot { bottom: -5px; }
  .goal-body { padding: 0.625rem 0.875rem; display: flex; flex-direction: column; gap: 0.55rem; }
  :global(.goal-col) { background: color-mix(in srgb, var(--surface-subtle) 35%, var(--surface)); }
</style>
