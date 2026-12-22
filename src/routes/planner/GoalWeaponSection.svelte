<script lang="ts">
  import { Swords } from "@lucide/svelte";
  import { type EssenceRouteStop, type EssenceWeapon } from "#lib/domains/essence";
  import type { ResolvedUpgradeGoal, UpgradeGoal } from "#lib/domains/planner";
  import { essenceStore, plannerStore } from "#lib/stores";
  import { Switch } from "#lib/components/ui";
  import { StageLevelControl, WeaponEssenceBar, WeaponPicker } from "#lib/components/game";
  import { BREAK_LABELS } from "#lib/utils/format";

  let {
    goal,
    resolved,
    essenceWeapon,
    essenceStop,
    essenceGraduated,
    inEssenceList,
  }: {
    goal: UpgradeGoal;
    resolved: ResolvedUpgradeGoal;
    essenceWeapon?: EssenceWeapon;
    essenceStop: EssenceRouteStop | null;
    essenceGraduated: boolean;
    inEssenceList: boolean;
  } = $props();
</script>

<div class="gws-wrap">
  <div class="gws-head">
    <div class="gws-left">
      <span class="gws-label"><Swords size={14} color="var(--cat-wp)" />配套武器</span>
      {#if goal.includeWeapon}
        <WeaponPicker
          operatorName={resolved.operatorName}
          weaponId={resolved.weaponId}
          onchange={(wid) => plannerStore.updateGoal(goal.operatorId, { weaponId: wid })}
        />
      {/if}
    </div>
    <Switch
      checked={goal.includeWeapon}
      ariaLabel="同步规划 {resolved.operatorName} 的配套武器"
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
      ariaLabelPrefix="{resolved.operatorName} 武器目标"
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
