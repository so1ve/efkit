<script lang="ts">
  import { Check, Layers, LayoutGrid, Plus, RotateCcw } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import { getPlannerOperators } from "#lib/domains/planner/catalog";
  import type { GoalPresetId } from "#lib/domains/planner/constants";
  import { defaultPlannerState } from "#lib/domains/planner/goal";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import type { FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SquadPresetBrowser from "#lib/components/game/SquadPresetBrowser.svelte";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import { GOAL_PRESETS } from "./planner-presets";

  type RarityFilter = "all" | "6" | "5" | "4";

  let {
    activeGoalCount,
    totalGoalCount,
    allExpanded,
    addPreset = $bindable<GoalPresetId>("core_m3"),
    onToggleExpandAll,
  }: {
    activeGoalCount: number;
    totalGoalCount: number;
    allExpanded: boolean;
    addPreset: GoalPresetId;
    onToggleExpandAll: () => void;
  } = $props();

  const SANITY_OPTIONS = [
    { value: 200, label: "200 自然" },
    { value: 240, label: "240 月卡" },
    { value: 320, label: "320 碎石" },
  ] as const;

  const RARITY_CHIPS: readonly FilterChipOption<RarityFilter>[] = [
    { key: "all", label: "全部" },
    { key: "6", label: "6★" },
    { key: "5", label: "5★" },
    { key: "4", label: "4★" },
  ];

  let pickerOpen = $state(false);
  let squadBrowserOpen = $state(false);
  let squadTriggerEl = $state<HTMLButtonElement | null>(null);
  let search = $state("");
  let rarityFilter = $state<RarityFilter>("all");

  const operators = $derived(getPlannerOperators());
  const existingIds = $derived(plannerStore.plannedOperatorIds);

  const filteredOperators = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return operators.filter((op) => {
      if (rarityFilter !== "all" && String(op.rarity) !== rarityFilter) return false;
      if (!q) return true;
      return `${op.name} ${op.enName} ${WEAPON_TYPE_LABEL[op.weaponType] ?? ""}`.toLowerCase().includes(q);
    });
  });

  function togglePick(operatorId: OperatorId) {
    if (existingIds.has(operatorId)) plannerStore.toggleOperator(operatorId);
    else plannerStore.addOperator(operatorId, addPreset);
  }

  function resetToSample() {
    const cur = plannerStore.state;
    plannerStore.replaceState({
      ...defaultPlannerState(),
      dailySanity: cur.dailySanity,
      includeBaseOutput: cur.includeBaseOutput,
    });
    toast.info("已恢复示例养成规划队列");
  }

  function clearQueue() {
    const count = plannerStore.goals.length;
    plannerStore.reorderGoals([]);
    toast.info(`已清空 ${count} 个干员养成目标`);
  }

  function handleBaseToggle(checked: boolean) {
    plannerStore.setIncludeBaseOutput(checked);
    if (checked && !dijiangStore.result) void dijiangStore.ensureInitialSolve();
  }
</script>

<section class="ef-panel pt-wrap">
  <div class="pt-top">
    <div class="pt-title">
      <span class="pt-step">1</span>
      <h2>选定干员与目标</h2>
      <span class="ef-badge tabular-nums">{activeGoalCount} / {totalGoalCount}</span>
    </div>

    <div class="pt-actions">
      {#if totalGoalCount > 0}
        <button type="button" class="ef-btn ef-btn--sm" onclick={onToggleExpandAll}>
          <Layers size={12} /><span>{allExpanded ? "收起细调" : "展开细调"}</span>
        </button>
      {/if}
      <button type="button" class="ef-btn ef-btn--sm" onclick={resetToSample}>
        <RotateCcw size={12} /><span>恢复示例</span>
      </button>
      {#if totalGoalCount > 0}
        <button type="button" class="ef-btn ef-btn--sm" onclick={clearQueue}>清空队列</button>
      {/if}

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

      <SearchablePicker
        bind:open={pickerOpen}
        bind:query={search}
        bind:filter={rarityFilter}
        title="添加养成目标干员"
        placeholder="搜索干员或武器类型..."
        emptyText="未找到匹配干员"
        items={filteredOperators}
        getKey={(op) => op.id}
        getLabel={(op) => op.name}
        filterChips={RARITY_CHIPS}
        showDesktopHeader={true}
        align="end"
        panelClass="pt-op-popover"
        onSelect={(op) => togglePick(op.id)}
      >
        {#snippet trigger({ props })}
          <button {...props} type="button" class={["ef-btn ef-btn--sm", pickerOpen ? "ef-btn--primary" : "ef-btn--dark"]}>
            {#if pickerOpen}<Check size={13} /><span>完成点选</span>{:else}<Plus size={13} /><span>添加干员</span>{/if}
          </button>
        {/snippet}

        {#snippet item({ item: op })}
          {const inList = $derived(existingIds.has(op.id))}
          <div class={["pt-op-row", inList && "is-in"]}>
            <OperatorAvatar name={op.id} size="sm" />
            <div class="pt-op-meta">
              <div class="pt-op-name">
                <span class="ef-trunc">{op.name}</span>
                <span class="tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
              </div>
              <div class="pt-op-sub">{WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}</div>
            </div>
            <span class={["ef-badge", inList && "pt-in-badge"]}>{inList ? "已选" : "加入"}</span>
          </div>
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
      </SearchablePicker>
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
          plannerStore.setDailySanity(Math.max(40, Number((e.currentTarget as HTMLInputElement).value) || 200))}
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
  .pt-wrap { display: flex; flex-direction: column; overflow: hidden; }
  .pt-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.625rem 0.875rem; }
  .pt-title { display: flex; align-items: center; gap: 0.45rem; }
  .pt-title h2 { margin: 0; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .pt-step { display: inline-flex; align-items: center; justify-content: center; width: 1.25rem; height: 1.25rem; border-radius: 999px; background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700; }
  .pt-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .pt-settings { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem 0.75rem; padding: 0.5rem 0.875rem; border-top: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); font-size: 0.75rem; }
  .pt-sanity { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .pt-set-label { font-weight: 600; color: var(--ink-secondary); font-size: 0.6875rem; }
  .pt-num { width: 3.75rem; text-align: right; font-weight: 600; }
  .pt-base-toggle { display: inline-flex; align-items: center; gap: 0.45rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-secondary); cursor: pointer; }
  :global(.pt-op-popover) { width: min(24rem, calc(100vw - 1.5rem)); max-height: min(460px, 76vh); }
  .pt-op-row { display: flex; align-items: center; gap: 0.5rem; width: 100%; padding: 0.375rem 0.5rem; border-radius: 4px; font-size: 0.75rem; color: var(--ink); }
  .pt-op-row:hover { background: var(--surface-subtle); }
  .pt-op-row.is-in { background: var(--accent-bg); }
  .pt-op-meta { flex: 1; min-width: 0; }
  .pt-op-name { display: flex; align-items: center; gap: 0.35rem; font-weight: 600; }
  .pt-op-sub { font-size: 0.65rem; color: var(--ink-muted); }
  .pt-in-badge { background: var(--ink); border-color: var(--ink); color: var(--surface); }
  .pt-preset-foot { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; width: 100%; }
  .pt-foot-label { font-size: 0.65rem; font-weight: 600; color: var(--ink-muted); }
  .pt-preset-btns { display: flex; flex-wrap: wrap; gap: 0.25rem; }
</style>
