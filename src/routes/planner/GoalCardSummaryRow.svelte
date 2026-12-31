<script lang="ts">
  import { CheckCheck, SlidersHorizontal, Trash2 } from "@lucide/svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { getPlannerCatalog, getPlannerOperator } from "#lib/domains/planner/catalog";
  import type { GoalCostBreakdown } from "#lib/domains/planner/cost";
  import type { ResolvedUpgradeGoal, UpgradeGoal } from "#lib/domains/planner/goal";
  import { operatorAtlasHref } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { rarityColorVar } from "#lib/utils/format";
  import { usePlannerUi } from "./context";
  import { detectMatchingPreset, GOAL_PRESET_OPTIONS } from "./planner-presets";

  let {
    goal,
    resolved,
    cost,
    goalIndex,
  }: {
    goal: UpgradeGoal;
    resolved: ResolvedUpgradeGoal;
    cost: GoalCostBreakdown;
    goalIndex: number;
  } = $props();

  const ui = usePlannerUi();
  const opName = $derived(OPERATOR_META[goal.operatorId].name);
  const op = $derived(getPlannerOperator(goal.operatorId));
  const rosterEntry = $derived(rosterStore.roster[goal.operatorId]);
  const activePreset = $derived(
    detectMatchingPreset(goal, rosterEntry, rosterStore.weapons),
  );
  const selectedWeapon = $derived(
    resolved.weaponId ? getPlannerCatalog().weapons[resolved.weaponId] : undefined,
  );
  const isEditing = $derived(ui.editingOperatorId === goal.operatorId);
</script>

<header class="ef-panel-head gs-head">
  <div class="gs-top">
    <div class="gs-id">
      <span
        class="gs-drag-wrap"
        {@attach efDraggable({
          touchActivation: "immediate",
          payload: () => ({
            channel: "planner-goal",
            operatorId: goal.operatorId,
            fromIndex: goalIndex,
          }),
          ghost: { kind: "pill", badge: `#${goalIndex + 1}`, label: opName },
        })}
      >
        <DragGrip title="按住拖动调整养成队列优先级" />
      </span>

      <input
        type="checkbox"
        checked={goal.enabled}
        aria-label="计入 {opName} 养成目标"
        onchange={(e) =>
          plannerStore.updateGoal(goal.operatorId, {
            enabled: e.currentTarget.checked,
          })}
      />

      <a
        href={operatorAtlasHref(goal.operatorId)}
        class="gs-avatar-btn"
        aria-label="查看 {opName} 图鉴"
      >
        <OperatorAvatar name={goal.operatorId} size="md" />
      </a>

      <div class="gs-meta">
        <div class="gs-name-line">
          <a href={operatorAtlasHref(goal.operatorId)} class="gs-name-btn">
            {opName}
          </a>
          {#if op}
            <span class="gs-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>
              {op.rarity}★
            </span>
          {/if}
          {#if !rosterEntry?.owned}
            <span class="ef-badge" title="名册未标记已持有，当前按 0 起步计算">未持有</span>
          {/if}
          <span class="ef-badge tabular-nums">
            E{resolved.curElite} Lv.{resolved.curLevel} → E{resolved.targetElite} Lv.{resolved.targetLevel}
          </span>
        </div>
      </div>
    </div>

    <div class="gs-actions">
      <span class="gs-sanity tabular-nums">
        约 <strong class="font-display-num">{Math.ceil(cost.sanityEquiv)}</strong> 理智
      </span>

      <button
        type="button"
        class={["ef-btn ef-btn--sm", isEditing && "ef-btn--accent"]}
        aria-haspopup="dialog"
        aria-expanded={isEditing}
        onclick={() => ui.openGoalEditor(goal.operatorId)}
      >
        <SlidersHorizontal size={13} /><span>细调</span>
      </button>

      <button
        type="button"
        class="ef-btn ef-btn--sm"
        title="达成目标：更新名册并从库存扣减消耗"
        onclick={() => plannerStore.graduateGoal(goal.operatorId)}
      >
        <CheckCheck size={14} /><span>达成</span>
      </button>

      <button
        type="button"
        class="ef-btn ef-btn--sm ef-btn--icon ef-btn--ghost"
        aria-label="删除 {opName} 养成目标"
        onclick={() => plannerStore.removeGoal(goal.operatorId)}
      >
        <Trash2 size={14} />
      </button>
    </div>
  </div>

  <div class="gs-sub">
    <SegmentedControl
      size="xs"
      tone="accent"
      value={activePreset}
      options={GOAL_PRESET_OPTIONS}
      ariaLabel="{opName} 目标预设"
      onchange={(presetId) => plannerStore.applyPresetToGoal(goal.operatorId, presetId)}
    />

    {#if goal.includeWeapon && selectedWeapon}
      <span class="ef-badge tabular-nums gs-wpn">
        <EnhancedImg
          picture={getWeaponPicture(selectedWeapon.icon)}
          alt={selectedWeapon.name}
          class="gs-wpn-ic"
        />
        <span class="gs-wpn-name">{selectedWeapon.name}</span>
        <span>Lv.{resolved.curWeaponLevel}→{resolved.targetWeaponLevel}</span>
      </span>
    {:else if !goal.includeWeapon}
      <span class="ef-badge gs-wpn-none">不含武器</span>
    {/if}
  </div>
</header>

<style>
  .gs-head {
    flex-direction: column;
    flex-wrap: nowrap;
    align-items: stretch;
    gap: 0.45rem;
  }
  .gs-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem 0.5rem;
  }
  .gs-sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.35rem 0.5rem;
  }
  .gs-id { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  .gs-drag-wrap { display: inline-flex; flex-shrink: 0; }
  .gs-avatar-btn { display: inline-flex; border: 0; padding: 0; background: transparent; flex-shrink: 0; }
  .gs-meta { min-width: 0; }
  .gs-name-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .gs-name-btn { border: 0; padding: 0; background: transparent; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .gs-name-btn:hover { text-decoration: underline; text-underline-offset: 2px; }
  .gs-rarity { font-size: 0.6875rem; font-weight: 700; }
  .gs-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    margin-left: auto;
    flex-shrink: 0;
  }
  .gs-sanity { font-size: 0.72rem; color: var(--ink-muted); margin-right: 0.15rem; white-space: nowrap; }
  .gs-sanity strong { font-size: 1rem; color: var(--ink); }
  .gs-wpn { min-width: 0; }
  .gs-wpn-none { color: var(--ink-muted); }
  :global(.gs-wpn-ic) { width: 0.875rem; height: 0.875rem; object-fit: contain; flex-shrink: 0; }
  .gs-wpn-name { max-width: 9rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
