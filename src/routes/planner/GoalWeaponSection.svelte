<script lang="ts">
  import { Swords } from "@lucide/svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import type { EssenceWeapon } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import type { ResolvedUpgradeGoal, UpgradeGoal } from "#lib/domains/planner/goal";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { BREAK_LABELS } from "#lib/utils/format";
  import { usePlannerUi } from "./context";

  let {
    goal,
    resolved,
    essenceWeapon,
  }: {
    goal: UpgradeGoal;
    resolved: ResolvedUpgradeGoal;
    essenceWeapon?: EssenceWeapon;
  } = $props();

  const ui = usePlannerUi();
  const essenceStop = $derived(essenceWeapon ? ui.getEssenceStop(essenceWeapon.id) : null);
  const essenceGraduated = $derived(essenceWeapon ? ui.essenceGradSet.has(essenceWeapon.id) : false);
  const inEssenceList = $derived(essenceWeapon ? ui.essenceSelectedSet.has(essenceWeapon.id) : false);
</script>

<div class="gws-wrap">
  <div class="gws-head">
    <div class="gws-left">
      <span class="gws-label"><Swords size={14} color="var(--cat-wp)" />配套武器</span>
      {#if goal.includeWeapon}
        <WeaponPicker
          operatorId={goal.operatorId}
          weaponId={resolved.weaponId}
          onchange={(wid) => plannerStore.updateGoal(goal.operatorId, { weaponId: wid })}
        />
      {/if}
    </div>
    <Switch
      checked={goal.includeWeapon}
      ariaLabel="同步规划 {OPERATOR_META[goal.operatorId].name} 的配套武器"
      onchange={(checked) =>
        plannerStore.updateGoal(goal.operatorId, { includeWeapon: checked })}
    />
  </div>

  {#if goal.includeWeapon}
    <div class="gws-cur tabular-nums">
      当前武器起点：突{resolved.curWeaponBreak} Lv.{resolved.curWeaponLevel}
    </div>
    <StageLevelControl
      title="武器目标"
      stageLabels={BREAK_LABELS}
      stage={resolved.targetWeaponBreak}
      minStage={resolved.curWeaponBreak}
      level={resolved.targetWeaponLevel}
      minLevel={resolved.curWeaponLevel}
      tone="target"
      ariaLabelPrefix="{OPERATOR_META[goal.operatorId].name} 武器目标"
      onchange={(nextBrk, nextLv) =>
        plannerStore.updateGoal(goal.operatorId, {
          targetWeaponBreak: nextBrk,
          targetWeaponLevel: nextLv,
        })}
    />
  {/if}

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
</div>

<style>
  .gws-wrap {
    display: flex; flex-direction: column; gap: 0.55rem;
    padding-top: 0.65rem; border-top: 1px solid var(--border-subtle);
  }
  .gws-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .gws-left { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; min-width: 0; }
  .gws-label { display: inline-flex; align-items: center; gap: 0.35rem; font-weight: 600; font-size: 0.75rem; color: var(--ink); }
  .gws-cur { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
