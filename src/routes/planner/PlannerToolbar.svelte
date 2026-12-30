<script lang="ts">
  import { Check, LayoutGrid, Plus, RotateCcw, Swords } from "@lucide/svelte";
  import { getForesightOperators } from "#lib/domains/planner/catalog";
  import type { GoalPresetId } from "#lib/domains/planner/constants";
  import { defaultPlannerState } from "#lib/domains/planner/goal";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import OperatorPicker from "#lib/components/game/OperatorPicker.svelte";
  import SquadPresetBrowser from "#lib/components/game/SquadPresetBrowser.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { rarityColorVar } from "#lib/utils/format";
  import { GOAL_PRESET_OPTIONS } from "./planner-presets";

  let {
    activeGoalCount,
    totalGoalCount,
    addPreset = $bindable<GoalPresetId>("core_m3"),
  }: {
    activeGoalCount: number;
    totalGoalCount: number;
    addPreset: GoalPresetId;
  } = $props();

  const SANITY_OPTIONS = [
    { value: 200, label: "200 自然" },
    { value: 240, label: "240 月卡" },
    { value: 320, label: "320 碎石" },
  ] as const;

  let pickerOpen = $state(false);
  let squadBrowserOpen = $state(false);
  let squadTriggerEl = $state<HTMLButtonElement | null>(null);

  const existingIds = $derived(plannerStore.plannedOperatorIds);
  const existingForesightIds = $derived(plannerStore.plannedForesightIds);
  const foresightOps = $derived(getForesightOperators());

  function togglePick(operatorId: OperatorId) {
    if (existingIds.has(operatorId)) plannerStore.toggleOperator(operatorId);
    else plannerStore.addOperator(operatorId, addPreset);
  }

  function resetToSample() {
    const cur = plannerStore.state;
    const txId = plannerStore.replaceState(
      {
        ...defaultPlannerState(),
        dailySanity: cur.dailySanity,
        includeBaseOutput: cur.includeBaseOutput,
      },
      "恢复示例养成规划队列",
    );
    toastWithUndo("已恢复示例养成规划队列", txId, "info");
  }

  function clearQueue() {
    const count = plannerStore.goals.length + plannerStore.foresightGoals.length;
    const txId = plannerStore.clearAllGoals();
    toastWithUndo(`已清空 ${count} 个干员养成目标`, txId, "info");
  }

  function handleBaseToggle(checked: boolean) {
    plannerStore.setIncludeBaseOutput(checked);
    if (checked && !dijiangStore.verifiedDailyOutput) void dijiangStore.ensureInitialSolve();
  }

  function importActiveCombatSquad() {
    plannerStore.importSquadMembers(
      combatStore.resolvedSquad.map((s) => ({
        operatorId: s.operatorId,
        weaponId: s.weaponId || undefined,
      })),
      "当前排轴编队",
    );
  }
</script>

<section class="ef-panel ef-panel--clip pt-wrap">
  <header class="ef-panel-head">
    <div class="pt-title">
      <h2>养成队列</h2>
      <span class="ef-badge tabular-nums">{activeGoalCount} / {totalGoalCount}</span>
    </div>

    <div class="pt-actions">
      <button type="button" class="ef-btn ef-btn--sm" onclick={resetToSample}>
        <RotateCcw size={12} /><span>恢复示例</span>
      </button>
      {#if totalGoalCount > 0}
        <button type="button" class="ef-btn ef-btn--sm ef-btn--danger" onclick={clearQueue}>
          清空队列
        </button>
      {/if}

      {#if totalGoalCount > 0}
        <a
          href="/combat?rosterStage=planned"
          class="ef-btn ef-btn--sm"
          title="在战斗排轴中按当前养成队列的目标练度预览伤害与循环"
        >
          <Swords size={13} /><span>去排轴预览目标强度</span>
        </a>
      {/if}

      <button
        type="button"
        class="ef-btn ef-btn--sm"
        title="将战斗排轴当前编队的 4 名干员与武器并入养成队列"
        onclick={importActiveCombatSquad}
      >
        <Swords size={13} /><span>导入排轴编队</span>
      </button>

      <button
        bind:this={squadTriggerEl}
        type="button"
        class={["ef-btn ef-btn--sm", squadBrowserOpen && "ef-btn--accent"]}
        onclick={() => {
          squadBrowserOpen = !squadBrowserOpen;
          pickerOpen = false;
        }}
      >
        <LayoutGrid size={13} /><span>按配队导入</span>
      </button>

      <OperatorPicker
        bind:open={pickerOpen}
        selectedIds={existingIds}
        title="添加养成目标干员"
        showDesktopHeader={true}
        closeOnSelect={false}
        showRosterStatus
        align="end"
        onSelect={togglePick}
      >
        {#snippet trigger({ props })}
          <button {...props} type="button" class={["ef-btn ef-btn--sm", pickerOpen ? "ef-btn--dark" : "ef-btn--primary"]}>
            {#if pickerOpen}<Check size={13} /><span>完成点选</span>{:else}<Plus size={13} /><span>添加干员</span>{/if}
          </button>
        {/snippet}

        {#snippet trailing({ op })}
          {const inList = $derived(existingIds.has(op.id))}
          <span class={["ef-badge", inList && "ef-badge--dark"]}>{inList ? "已选" : "加入"}</span>
        {/snippet}

        {#snippet footer()}
          <div class="pt-preset-foot">
            <span class="pt-foot-label">默认预设</span>
            <SegmentedControl
              size="xs"
              tone="accent"
              value={addPreset}
              options={GOAL_PRESET_OPTIONS}
              ariaLabel="默认添加预设"
              onchange={(val) => (addPreset = val)}
            />
          </div>
        {/snippet}
      </OperatorPicker>
    </div>
  </header>

  <div class="pt-settings">
    <div class="pt-sanity">
      <span class="pt-set-label">每日投入理智</span>
      <SegmentedControl
        value={plannerStore.state.dailySanity}
        options={SANITY_OPTIONS}
        ariaLabel="每日理智档位"
        onchange={(val) => plannerStore.setDailySanity(Number(val))}
      />
      <UnitNumberInput
        integer
        min={40}
        max={2000}
        step={10}
        commitMode="blur"
        surface="raised"
        value={plannerStore.state.dailySanity}
        ariaLabel="自定义每日可用理智"
        class="pt-num"
        onchange={(val) => plannerStore.setDailySanity(val)}
      />
    </div>

    <label class="pt-base-toggle">
      <Switch
        checked={plannerStore.state.includeBaseOutput}
        ariaLabel="毕业耗时计入制造舱经验日产"
        onchange={handleBaseToggle}
      />
      <span>计入制造舱经验日产</span>
    </label>
  </div>

  {#if foresightOps.length > 0}
    <div class="pt-foresight">
      <span class="pt-set-label">前瞻预囤</span>
      <div class="pt-fs-list">
        {#each foresightOps as fop (fop.id)}
          {const active = $derived(existingForesightIds.has(fop.id))}
          {const pic = $derived(getOperatorPicture(fop.portrait))}
          <button
            type="button"
            aria-pressed={active}
            class={["ef-btn ef-btn--xs", active && "ef-btn--accent"]}
            onclick={() => plannerStore.toggleForesightOperator(fop.id)}
          >
            {#if pic}
              <EnhancedImg picture={pic} alt="" class="pt-fs-av" />
            {/if}
            <span>{fop.name}</span>
            <span class="tabular-nums" style:color={rarityColorVar(fop.rarity)}>{fop.rarity}★</span>
            {#if active}<Check size={11} />{:else}<Plus size={11} />{/if}
          </button>
        {/each}
      </div>
    </div>
  {/if}
</section>

<SquadPresetBrowser
  bind:open={squadBrowserOpen}
  mode="planner"
  anchorEl={squadTriggerEl}
  roster={rosterStore.roster}
  queuedOperatorIds={existingIds}
  onSelectPreset={(preset) => plannerStore.importPresetSquad(preset)}
/>

<style>
  .pt-wrap { display: flex; flex-direction: column; }
  .pt-title { display: flex; align-items: center; gap: 0.45rem; }
  .pt-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .pt-settings { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem 0.75rem; padding: 0.5rem 0.875rem; background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); font-size: 0.75rem; }
  .pt-sanity { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .pt-set-label { font-weight: 600; color: var(--ink-secondary); font-size: 0.6875rem; }
  :global(.pt-num) { width: 3.75rem; }
  :global(.pt-num .uni-input) { flex: 1; width: 100%; }
  .pt-base-toggle { display: inline-flex; align-items: center; gap: 0.45rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-secondary); cursor: pointer; }
  .pt-preset-foot { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; width: 100%; }
  .pt-foot-label { font-size: 0.65rem; font-weight: 600; color: var(--ink-muted); }
  .pt-foresight {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem;
    padding: 0.45rem 0.875rem; border-top: 1px solid var(--border-subtle);
  }
  .pt-fs-list { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  :global(.pt-fs-av) { width: 1rem; height: 1rem; border-radius: var(--radius-xs); object-fit: cover; object-position: top; }
</style>
