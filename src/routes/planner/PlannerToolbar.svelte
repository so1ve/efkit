<script lang="ts">
  import { Check, LayoutGrid, Plus, RotateCcw, Swords } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import type { GoalPresetId } from "#lib/domains/planner/constants";
  import { defaultPlannerState } from "#lib/domains/planner/goal";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import OperatorPicker from "#lib/components/game/OperatorPicker.svelte";
  import SquadPresetBrowser from "#lib/components/game/SquadPresetBrowser.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import { GOAL_PRESETS } from "./planner-presets";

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

  function togglePick(operatorId: OperatorId) {
    if (existingIds.has(operatorId)) plannerStore.toggleOperator(operatorId);
    else plannerStore.addOperator(operatorId, addPreset);
  }

  function resetToSample() {
    const cur = plannerStore.state;
    plannerStore.replaceState(
      {
        ...defaultPlannerState(),
        dailySanity: cur.dailySanity,
        includeBaseOutput: cur.includeBaseOutput,
      },
      { recordHistory: true },
    );
    toast.info("已恢复示例养成规划队列");
  }

  function clearQueue() {
    const count = plannerStore.goals.length;
    plannerStore.reorderGoals([]);
    toast.info(`已清空 ${count} 个干员养成目标`);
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
  <div class="pt-top">
    <div class="pt-title">
      <span class="ef-step-num">1</span>
      <h2>选定干员与目标</h2>
      <span class="ef-badge tabular-nums">{activeGoalCount} / {totalGoalCount}</span>
    </div>

    <div class="pt-actions">
      <button type="button" class="ef-btn ef-btn--sm" onclick={resetToSample}>
        <RotateCcw size={12} /><span>恢复示例</span>
      </button>
      {#if totalGoalCount > 0}
        <button type="button" class="ef-btn ef-btn--sm" onclick={clearQueue}>清空队列</button>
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
        class={["ef-btn ef-btn--sm", squadBrowserOpen && "ef-btn--dark"]}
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
          <button {...props} type="button" class={["ef-btn ef-btn--sm", pickerOpen ? "ef-btn--primary" : "ef-btn--dark"]}>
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
            <div class="pt-preset-btns">
              {#each GOAL_PRESETS as p (p.id)}
                <button
                  type="button"
                  class={["ef-btn ef-btn--xs", addPreset === p.id && "ef-btn--primary"]}
                  title={p.hint}
                  onclick={() => (addPreset = p.id)}
                >
                  {p.label}
                </button>
              {/each}
            </div>
          </div>
        {/snippet}
      </OperatorPicker>
    </div>
  </div>

  <div class="pt-settings">
    <div class="pt-sanity">
      <span class="pt-set-label">每日投入理智</span>
      <SegmentedControl
        value={plannerStore.state.dailySanity}
        options={SANITY_OPTIONS}
        ariaLabel="每日理智档位"
        onchange={(val) => plannerStore.setDailySanity(Number(val))}
      />
      <input
        type="number"
        min={40}
        max={2000}
        step={10}
        aria-label="自定义每日可用理智"
        value={plannerStore.state.dailySanity}
        class="ef-input pt-num tabular-nums"
        oninput={(e) =>
          plannerStore.setDailySanity(Math.max(40, Number(e.currentTarget.value) || 200))}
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
  .pt-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.625rem 0.875rem; }
  .pt-title { display: flex; align-items: center; gap: 0.45rem; }
  .pt-title h2 { margin: 0; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .pt-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .pt-settings { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem 0.75rem; padding: 0.5rem 0.875rem; border-top: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); font-size: 0.75rem; }
  .pt-sanity { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .pt-set-label { font-weight: 600; color: var(--ink-secondary); font-size: 0.6875rem; }
  .pt-num { width: 3.75rem; text-align: right; font-weight: 600; }
  .pt-base-toggle { display: inline-flex; align-items: center; gap: 0.45rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-secondary); cursor: pointer; }
  .pt-preset-foot { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; width: 100%; }
  .pt-foot-label { font-size: 0.65rem; font-weight: 600; color: var(--ink-muted); }
  .pt-preset-btns { display: flex; flex-wrap: wrap; gap: 0.25rem; }
</style>
