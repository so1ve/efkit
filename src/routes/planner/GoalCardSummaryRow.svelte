<script lang="ts">
  import { CheckCheck, Trash2 } from "@lucide/svelte";
  import { getPlannerCatalog, getPlannerOperator } from "#lib/domains/planner/catalog";
  import type { GoalCostBreakdown } from "#lib/domains/planner/cost";
  import type { ResolvedUpgradeGoal, UpgradeGoal } from "#lib/domains/planner/goal";
  import { operatorAtlasHref } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { rarityColorVar } from "#lib/utils/format";
  import { detectMatchingPreset, GOAL_PRESETS } from "./planner-presets";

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

  const op = $derived(getPlannerOperator(goal.operatorId));
  const rosterEntry = $derived(rosterStore.roster[goal.operatorId]);
  const activePreset = $derived(detectMatchingPreset(goal, rosterEntry));
  const selectedWeapon = $derived(
    resolved.weaponId ? getPlannerCatalog().weapons[resolved.weaponId] : undefined,
  );
</script>

<header class="gs-head">
  <div class="gs-id">
    <span
      class="gs-drag-wrap"
      {@attach efDraggable({
        payload: () => ({
          channel: "planner-goal",
          mode: "reorder",
          operatorId: goal.operatorId,
          fromIndex: goalIndex,
          operatorName: resolved.operatorName,
        }),
        ghost: { kind: "pill", badge: `#${goalIndex + 1}`, label: resolved.operatorName },
      })}
    >
      <DragGrip title="按住拖动调整养成队列优先级" />
    </span>

    <input
      type="checkbox"
      checked={goal.enabled}
      aria-label="计入 {resolved.operatorName} 养成目标"
      onchange={(e) =>
        plannerStore.updateGoal(goal.operatorId, {
          enabled: (e.currentTarget as HTMLInputElement).checked,
        })}
    />

    <a
      href={operatorAtlasHref(goal.operatorId)}
      class="gs-avatar-btn"
      aria-label="查看 {resolved.operatorName} 图鉴"
    >
      <OperatorAvatar name={goal.operatorId} size="md" />
    </a>

    <div class="gs-meta">
      <div class="gs-name-line">
        <a href={operatorAtlasHref(goal.operatorId)} class="gs-name-btn">
          {resolved.operatorName}
        </a>
        {#if op}
          <span class="gs-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>
            {op.rarity}★
          </span>
        {/if}
        <span class="ef-badge tabular-nums">
          E{resolved.curElite} Lv.{resolved.curLevel} → E{resolved.targetElite} Lv.{resolved.targetLevel}
        </span>
        {#if goal.includeWeapon && selectedWeapon}
          <span class="ef-badge tabular-nums">
            <EnhancedImg
              picture={getWeaponPicture(selectedWeapon.icon)}
              alt={selectedWeapon.name}
              class="gs-wpn-ic"
            />
            <span class="gs-wpn-name">{selectedWeapon.name}</span>
            <span>Lv.{resolved.curWeaponLevel}→{resolved.targetWeaponLevel}</span>
          </span>
        {/if}
      </div>
    </div>
  </div>

  <div class="gs-actions">
    <div class="gs-presets" role="group" aria-label="{resolved.operatorName} 目标预设">
      {#each GOAL_PRESETS as p (p.id)}
        <button
          type="button"
          class={["gs-preset-btn", activePreset === p.id && "is-active"]}
          title={p.hint}
          onclick={() => plannerStore.applyPresetToGoal(goal.operatorId, p.id)}
        >
          {p.label}
        </button>
      {/each}
    </div>

    <span class="gs-sanity tabular-nums">
      约 <strong class="font-display-num">{Math.ceil(cost.sanityEquiv)}</strong> 理智
    </span>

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
      aria-label="删除 {resolved.operatorName} 养成目标"
      onclick={() => plannerStore.removeGoal(goal.operatorId)}
    >
      <Trash2 size={14} />
    </button>
  </div>
</header>

<style>
  .gs-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.625rem 0.875rem;
    border-bottom: 1px solid var(--border-subtle); background: var(--surface-raised);
    border-radius: 6px 6px 0 0;
  }
  .gs-id { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  .gs-drag-wrap { display: inline-flex; flex-shrink: 0; }
  .gs-avatar-btn { display: inline-flex; border: 0; padding: 0; background: transparent; flex-shrink: 0; }
  .gs-meta { min-width: 0; }
  .gs-name-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .gs-name-btn { border: 0; padding: 0; background: transparent; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .gs-name-btn:hover { text-decoration: underline; text-underline-offset: 2px; }
  .gs-rarity { font-size: 0.6875rem; font-weight: 700; }
  :global(.gs-wpn-ic) { width: 0.875rem; height: 0.875rem; object-fit: contain; }
  .gs-wpn-name { max-width: 5.5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gs-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .gs-presets {
    display: inline-flex; height: 1.75rem; padding: 2px; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .gs-preset-btn {
    height: 100%; padding: 0 0.4rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted); font-size: 0.6875rem; font-weight: 600; white-space: nowrap;
  }
  .gs-preset-btn:hover:not(.is-active) { color: var(--ink); }
  .gs-preset-btn.is-active { background: var(--accent-bright); color: var(--accent-ink); }
  .gs-sanity { font-size: 0.72rem; color: var(--ink-muted); margin-left: 0.15rem; }
  .gs-sanity strong { font-size: 1rem; color: var(--ink); }
</style>
