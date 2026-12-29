<script lang="ts">
  import { CheckCheck, ExternalLink, X } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { getEssenceCatalog, getEssenceWeapon } from "#lib/domains/essence/catalog";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { getPlannerOperator } from "#lib/domains/planner/catalog";
  import { computeGoalCost } from "#lib/domains/planner/cost";
  import { resolveGoalWithRoster } from "#lib/domains/planner/goal";
  import { operatorBuildHref } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { formatSkillLevel, rarityColorVar } from "#lib/utils/format";
  import GoalCostBreakdown from "./GoalCostBreakdown.svelte";
  import GoalTargetEditor from "./GoalTargetEditor.svelte";
  import GoalWeaponSection from "./GoalWeaponSection.svelte";
  import { detectMatchingPreset, GOAL_PRESETS } from "./planner-presets";

  const GOAL_PRESET_OPTIONS = GOAL_PRESETS.map((p) => ({
    value: p.id,
    label: p.label,
    title: p.hint,
  }));

  let {
    operatorId,
    onClose,
  }: {
    operatorId: OperatorId | null;
    onClose: () => void;
  } = $props();

  const goal = $derived(
    operatorId ? plannerStore.plannedGoalsByOperator.get(operatorId) ?? null : null,
  );
  const opName = $derived(goal ? OPERATOR_META[goal.operatorId].name : "");
  const op = $derived(goal ? getPlannerOperator(goal.operatorId) : undefined);
  const rosterEntry = $derived(goal ? rosterStore.roster[goal.operatorId] : undefined);
  const resolved = $derived(
    goal ? resolveGoalWithRoster(goal, rosterEntry, rosterStore.weapons) : null,
  );
  const cost = $derived(
    goal ? computeGoalCost(goal, rosterEntry, rosterStore.weapons) : null,
  );
  const activePreset = $derived(
    goal ? detectMatchingPreset(goal, rosterEntry, rosterStore.weapons) : null,
  );
  const essenceWeapon = $derived(
    goal && resolved && goal.includeWeapon && resolved.weaponId
      ? getEssenceWeapon(getEssenceCatalog(), resolved.weaponId)
      : undefined,
  );

  function handleGraduate() {
    if (!goal) return;
    const id = goal.operatorId;
    onClose();
    plannerStore.graduateGoal(id);
  }
</script>

{#if goal && resolved && cost}
  <ResponsiveModal open={true} title="{opName} 目标细调" maxWidth="38rem" {onClose}>
    {#snippet header()}
      <div class="pgm-head">
        <div class="pgm-head-id">
          <OperatorAvatar name={goal.operatorId} size="xs" />
          <span class="ef-trunc">{opName}</span>
          {#if op}
            <span class="pgm-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>
              {op.rarity}★
            </span>
          {/if}
          <span class="pgm-tag">目标细调</span>
        </div>
        <div class="pgm-acts">
          <a href={operatorBuildHref(goal.operatorId)} class="ef-btn ef-btn--xs">
            <ExternalLink size={11} /><span>改名册练度</span>
          </a>
          <button
            type="button"
            class="ef-btn ef-btn--sm ef-btn--icon"
            aria-label="关闭目标细调"
            onclick={onClose}
          >
            <X size={14} />
          </button>
        </div>
      </div>
    {/snippet}

    <div class="pgm-body">
      <div class="pgm-top-bar">
        <span class="pgm-cur tabular-nums">
          {#if rosterEntry?.owned}
            当前 E{resolved.curElite} Lv.{resolved.curLevel}
            <span class="ef-divider-slash">/</span>
            技能 {resolved.curSkills.map(formatSkillLevel).join("/")}
          {:else}
            <span class="ef-badge">未持有</span>
            <span>按 0 起步计算</span>
          {/if}
        </span>
        <div class="pgm-presets">
          <SegmentedControl
            value={activePreset ?? ""}
            options={GOAL_PRESET_OPTIONS}
            ariaLabel="{opName} 目标预设"
            onchange={(presetId) => {
              if (presetId) plannerStore.applyPresetToGoal(goal.operatorId, presetId);
            }}
          />
        </div>
      </div>

      <GoalTargetEditor {goal} {resolved} />
      <GoalWeaponSection {goal} {resolved} {essenceWeapon} />
      <GoalCostBreakdown {resolved} {cost} />
    </div>

    {#snippet footer()}
      <div class="pgm-foot">
        <span class="pgm-sanity tabular-nums">
          预计消耗 约 <strong class="font-display-num">{Math.ceil(cost.sanityEquiv)}</strong> 理智
        </span>
        <div class="pgm-acts">
          <button
            type="button"
            class="ef-btn ef-btn--sm"
            title="达成目标：更新名册并从库存扣减消耗"
            onclick={handleGraduate}
          >
            <CheckCheck size={14} /><span>达成</span>
          </button>
          <button type="button" class="ef-btn ef-btn--sm ef-btn--primary" onclick={onClose}>
            完成
          </button>
        </div>
      </div>
    {/snippet}
  </ResponsiveModal>
{/if}

<style>
  .pgm-head { display: flex; width: 100%; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .pgm-head-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; font-size: 0.85rem; font-weight: 700; color: var(--ink); }
  .pgm-rarity { font-size: 0.6875rem; font-weight: 700; }
  .pgm-tag { font-size: 0.75rem; font-weight: 500; color: var(--ink-muted); }
  .pgm-acts { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; flex-shrink: 0; }
  .pgm-body { display: flex; flex-direction: column; gap: 0.65rem; }
  .pgm-top-bar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.45rem;
  }
  .pgm-cur {
    display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.3rem;
    font-size: 0.6875rem; color: var(--ink-muted);
  }
  .pgm-presets :global(.seg-item) { padding: 0 0.42rem; font-size: 0.6875rem; font-weight: 600; }
  .pgm-presets :global(.seg-item[data-state="checked"]) { background: var(--accent-bright); color: var(--accent-ink); }
  .pgm-foot { display: flex; width: 100%; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .pgm-sanity { font-size: 0.75rem; color: var(--ink-muted); }
  .pgm-sanity strong { font-size: 1rem; color: var(--ink); }
</style>
