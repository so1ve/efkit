<script lang="ts">
  import { Check, ChevronUp, GripVertical, Layers, LayoutGrid, Plus, RotateCcw } from "@lucide/svelte";
  import type { CombatSquadPreset } from "#lib/combat";
  import { reorderArrayByDrop, type PlannerGoalDragPayload } from "#lib/dnd";
  import {
    buildEssenceFarmingRoute,
    ESSENCE_CATALOG,
    getBestSpotForSingleWeapon,
  } from "#lib/essence-data";
  import {
    createDefaultPlannerState,
    PLANNER_OPERATORS,
    sanitizeGoal,
    type GoalPresetId,
    type UpgradeGoal,
  } from "#lib/planner-data";
  import { createGoalFromRosterEntry } from "#lib/profile";
  import { account } from "#stores/account.svelte";
  import {
    efDraggable,
    efDropZone,
    formatWan,
    HelpTip,
    OperatorAvatar,
    rarityColorVar,
    SearchInput,
    SegmentedControl,
    SquadPresetBrowser,
    WEAPON_TYPE_LABEL,
  } from "#ui/index";
  import PlannerGoalCard, { GOAL_PRESETS } from "./PlannerGoalCard.svelte";
  import PlannerMaterialsPanel from "./PlannerMaterialsPanel.svelte";

  const RARITY_FILTER_OPTIONS = [
    { value: 0, label: "全部" },
    { value: 6, label: "6★" },
    { value: 5, label: "5★" },
    { value: 4, label: "4★" },
  ] as const;

  let pickerOpen = $state(false);
  let squadBrowserOpen = $state(false);
  let squadTriggerEl: HTMLButtonElement | undefined = $state();
  let search = $state("");
  let rarityFilter = $state(0);
  let addPreset = $state<GoalPresetId>("core_m3");
  let expandedIds = $state<Record<string, boolean>>({});
  let emptyOver = $state(false);

  const ps = $derived(account.plannerState);
  const summary = $derived(account.plannerSummary);
  const existingNames = $derived(new Set(ps.goals.map((g) => g.operatorName)));
  const essenceGradSet = $derived(new Set(account.essenceState.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(account.essenceState.selectedWeaponIds));

  const activeQueueWeapons = $derived.by(() => {
    const list: { weaponId: string; operators: string[] }[] = [];
    const byId = new Map<string, { weaponId: string; operators: string[] }>();
    for (const g of ps.goals) {
      if (!g.enabled || !g.includeWeapon || !g.weaponId || !ESSENCE_CATALOG.weapons[g.weaponId]) continue;
      let item = byId.get(g.weaponId);
      if (!item) {
        item = { weaponId: g.weaponId, operators: [g.operatorName] };
        list.push(item);
        byId.set(g.weaponId, item);
      } else if (!item.operators.includes(g.operatorName)) {
        item.operators.push(g.operatorName);
      }
    }
    return list;
  });

  const activeQueueWeaponIds = $derived(activeQueueWeapons.map((x) => x.weaponId));
  const queueOwnersByWeapon = $derived(new Map(activeQueueWeapons.map((x) => [x.weaponId, x.operators])));
  const queueEssenceRoute = $derived(
    buildEssenceFarmingRoute(activeQueueWeaponIds, account.essenceState.graduatedWeaponIds)
  );
  const missingInEssenceWeaponIds = $derived(
    activeQueueWeaponIds.filter((id) => !essenceSelectedSet.has(id))
  );

  const filteredOperators = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return PLANNER_OPERATORS.filter((op) => {
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;
      return !q || op.name.toLowerCase().includes(q);
    });
  });

  const allExpanded = $derived(ps.goals.length > 0 && ps.goals.every((g) => expandedIds[g.id]));
  const netFarmSanity = $derived(Math.max(0, Math.ceil(summary.pureFarmSanity - summary.baseSavedSanity)));

  function toggleOperatorGoal(operatorName: string) {
    if (existingNames.has(operatorName)) {
      account.setPlannerState(
        (prev) => ({ ...prev, goals: prev.goals.filter((g) => g.operatorName !== operatorName) }),
        { label: `取消选择「${operatorName}」` }
      );
      return;
    }
    const newGoal = createGoalFromRosterEntry(operatorName, addPreset, account.profileRoster[operatorName]);
    account.setPlannerState(
      (prev) => ({ ...prev, goals: [newGoal, ...prev.goals] }),
      { label: `添加养成目标「${operatorName}」` }
    );
  }

  function importSquadPreset(preset: CombatSquadPreset) {
    const missing = preset.members.filter((m) => !existingNames.has(m.name));
    if (missing.length === 0) return;
    const added = missing.map((m) => {
      const base = createGoalFromRosterEntry(m.name, addPreset, account.profileRoster[m.name]);
      return m.weaponId && (m.isLockedWeapon || !account.profileRoster[m.name]?.owned)
        ? sanitizeGoal({ ...base, weaponId: m.weaponId })
        : base;
    });
    account.setPlannerState(
      (prev) => ({ ...prev, goals: [...prev.goals, ...added] }),
      {
        label: `按配队「${preset.name}」并入 ${added.length} 名干员`,
        undoNotice: `已按「${preset.name}」并入 ${added.map((g) => g.operatorName).join("、")}`,
      }
    );
  }

  function mutateGoal(id: string, fn: (g: UpgradeGoal) => UpgradeGoal) {
    const name = ps.goals.find((g) => g.id === id)?.operatorName ?? "干员";
    account.setPlannerState(
      (prev) => ({ ...prev, goals: prev.goals.map((g) => (g.id === id ? sanitizeGoal(fn(g)) : g)) }),
      { label: `调整「${name}」养成目标`, coalesceKey: `goal:${id}` }
    );
  }

  function removeGoal(id: string) {
    const name = ps.goals.find((g) => g.id === id)?.operatorName ?? "干员";
    account.setPlannerState(
      (prev) => ({ ...prev, goals: prev.goals.filter((g) => g.id !== id) }),
      { label: `移除养成目标「${name}」`, undoNotice: `已从养成队列移除「${name}」` }
    );
  }

  function handleDropGoalAt(anchorIndex: number, payload: PlannerGoalDragPayload, position: "before" | "after") {
    const curGoals = $state.snapshot(ps.goals) as UpgradeGoal[];
    if (payload.mode === "reorder") {
      const reordered = reorderArrayByDrop(curGoals, payload.fromIndex, anchorIndex, position);
      if (!reordered) return;
      account.setPlannerState((prev) => ({ ...prev, goals: reordered.next }), { label: `调整「${payload.operatorName}」养成队列顺序` });
      return;
    }
    const existingIdx = curGoals.findIndex((g) => g.operatorName === payload.operatorName);
    if (existingIdx >= 0) {
      const reordered = reorderArrayByDrop(curGoals, existingIdx, anchorIndex, position);
      if (!reordered) return;
      account.setPlannerState((prev) => ({ ...prev, goals: reordered.next }), { label: `调整「${payload.operatorName}」养成队列顺序` });
      return;
    }
    const newGoal = createGoalFromRosterEntry(payload.operatorName, addPreset, account.profileRoster[payload.operatorName]);
    account.setPlannerState(
      (prev) => {
        const next = [...prev.goals];
        const insertAt = anchorIndex < 0 ? 0 : position === "before" ? Math.max(0, anchorIndex) : Math.min(next.length, anchorIndex + 1);
        next.splice(insertAt, 0, newGoal);
        return { ...prev, goals: next };
      },
      { label: `拖入养成目标「${payload.operatorName}」` }
    );
  }
</script>

<div class="pl-page">
  <section class="ef-panel pl-kpi">
    <div class="pl-kpi-cell">
      <div class="pl-kpi-k">
        <span class="pl-dot" style:background="var(--accent-bright)"></span>
        <span>协议空间毕业耗时</span>
        <HelpTip title="毕业耗时与认知载体折算">
          <p>按设定的每日理智刷取协议空间五级关卡并可选叠加制造舱每日经验产出精确求解。61-90 级认知载体已按 2.5× 折算。</p>
        </HelpTip>
      </div>
      <div class="pl-kpi-v"><span class="font-display-num">{summary.withBaseDays.toFixed(1)}</span><small>天</small></div>
      <div class="pl-kpi-sub tabular-nums">
        纯刷本 {summary.pureFarmDays.toFixed(1)} 天
        {#if summary.daysSaved >= 0.05}<span class="ef-divider-slash">/</span><span class="is-ok">基建省 {summary.daysSaved.toFixed(1)} 天</span>{/if}
      </div>
    </div>

    <div class="pl-kpi-cell">
      <div class="pl-kpi-k">
        <span class="pl-dot" style:background="var(--cat-grow)"></span>
        <span>培养舱质料周期</span>
        <HelpTip title="培养舱质料培育周期">
          <p>干员精阶突破需菌类、技能升级/专精需晶植、武器进阶突破需矿物。</p>
        </HelpTip>
      </div>
      <div class="pl-kpi-v">
        {#if !Number.isFinite(summary.growTotalDays)}
          <span class="is-warn">缺培养地块</span>
        {:else}
          <span class="font-display-num">{summary.growTotalDays.toFixed(1)}</span><small>天</small>
        {/if}
      </div>
      <div class="pl-kpi-sub tabular-nums">
        {#if summary.growMissingPlotKinds.length > 0}
          <span class="is-warn">未分配：{summary.growMissingPlotKinds.join(" / ")}</span>
        {:else}
          晶 {summary.growDaysByKind.crystal.toFixed(1)}d / 菌 {summary.growDaysByKind.fungus.toFixed(1)}d / 矿 {summary.growDaysByKind.mineral.toFixed(1)}d
        {/if}
        {#if summary.recommendedGrow}
          <button type="button" class="ef-btn ef-btn--xs pl-adj-btn" onclick={() => account.applyRecommendedGrow(summary.recommendedGrow!)}>一键调地块</button>
        {/if}
      </div>
    </div>

    <div class="pl-kpi-cell">
      <div class="pl-kpi-k"><span class="pl-dot" style:background="var(--cat-op)"></span><span>协议空间净理智</span></div>
      <div class="pl-kpi-v"><span class="font-display-num">{netFarmSanity}</span><small>理智</small></div>
      <div class="pl-kpi-sub tabular-nums">
        无基建 {Math.ceil(summary.pureFarmSanity)}
        {#if summary.baseSavedSanity > 1}<span class="ef-divider-slash">/</span><span class="is-ok">省 {Math.round(summary.baseSavedSanity)}</span>{/if}
      </div>
    </div>

    <div class="pl-kpi-cell">
      <div class="pl-kpi-k"><span class="pl-dot" style:background="var(--cat-clue)"></span><span>折金票净缺口</span></div>
      <div class="pl-kpi-v"><span class="font-display-num">{(summary.netTcreds / 10_000).toFixed(1)}</span><small>万</small></div>
      <div class="pl-kpi-sub ef-trunc tabular-nums">
        作战{formatWan(summary.netCombatExp)} / 认知{formatWan(summary.netCognitiveExp)} / 武{formatWan(summary.netWeaponExp)}
      </div>
    </div>
  </section>

  <div class="pl-cols">
    <div data-tour="planner-step1" class="pl-left">
      <div class="ef-panel pl-bar">
        <div class="pl-bar-title">
          <span class="pl-step-num">1</span>
          <h2>选定干员与目标</h2>
          <span class="ef-badge tabular-nums">{summary.activeGoalCount} / {ps.goals.length}</span>
        </div>
        <div class="pl-bar-btns">
          {#if ps.goals.length > 0}
            <button
              type="button"
              class="ef-btn ef-btn--sm"
              onclick={() => {
                if (allExpanded) expandedIds = {};
                else {
                  const next: Record<string, boolean> = {};
                  for (const g of ps.goals) next[g.id] = true;
                  expandedIds = next;
                }
              }}
            >
              <Layers size={12} />{allExpanded ? "收起细调" : "展开全部细调"}
            </button>
          {/if}
          <button
            type="button"
            class="ef-btn ef-btn--sm"
            onclick={() =>
              account.setPlannerState(
                (prev) => ({ ...createDefaultPlannerState(), dailySanity: prev.dailySanity, includeBaseOutput: prev.includeBaseOutput }),
                { label: "恢复示例队列", undoNotice: "已恢复示例养成规划队列" }
              )}
          >
            <RotateCcw size={12} />恢复示例
          </button>
          {#if ps.goals.length > 0}
            <button
              type="button"
              class="ef-btn ef-btn--sm"
              onclick={() =>
                account.setPlannerState((prev) => ({ ...prev, goals: [] }), {
                  label: "清空养成队列",
                  undoNotice: `已清空 ${ps.goals.length} 个干员养成目标`,
                })}
            >
              清空队列
            </button>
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
            <LayoutGrid size={13} />按配队导入
          </button>
          <button
            type="button"
            class={["ef-btn ef-btn--sm", pickerOpen && "ef-btn--primary", !pickerOpen && "ef-btn--dark"]}
            onclick={() => {
              pickerOpen = !pickerOpen;
              squadBrowserOpen = false;
            }}
          >
            {#if pickerOpen}<Check size={13} />完成点选{:else}<Plus size={13} />添加干员{/if}
          </button>
        </div>
      </div>

      <SquadPresetBrowser
        bind:open={squadBrowserOpen}
        mode="planner"
        anchorEl={squadTriggerEl ?? null}
        roster={account.profileRoster}
        queuedNames={existingNames}
        onSelectPreset={importSquadPreset}
      />

      {#if pickerOpen}
        <section class="ef-panel pl-picker">
          <div class="pl-picker-top">
            <div class="pl-preset-row">
              <span>添加预设：</span>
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
            <SegmentedControl value={rarityFilter} options={RARITY_FILTER_OPTIONS} ariaLabel="按星级筛选干员" onchange={(v) => (rarityFilter = v)} />
          </div>
          <div class="pl-picker-search">
            <SearchInput bind:value={search} allowClear placeholder="搜索干员（支持点击或拖入队列）..." class="pl-search-in" />
            <button type="button" class="ef-btn ef-btn--sm" onclick={() => (pickerOpen = false)}><ChevronUp size={13} />收起</button>
          </div>
          <div class="pl-op-grid">
            {#each filteredOperators as op (op.id)}
              {const inList = $derived(existingNames.has(op.name))}
              <button
                type="button"
                aria-pressed={inList}
                class={["pl-op-btn", inList && "is-in"]}
                {@attach efDraggable({
                  payload: { channel: "planner-goal", mode: "add-operator", operatorName: op.name },
                })}
                onclick={() => toggleOperatorGoal(op.name)}
              >
                <GripVertical size={13} />
                <OperatorAvatar name={op.name} size="sm" />
                <div class="pl-op-meta">
                  <div class="pl-op-top">
                    <span class="ef-trunc">{op.name}</span>
                    {#if inList}<span class="ef-badge">已选</span>{/if}
                  </div>
                  <div class="pl-op-sub">
                    <span style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
                    <span>{WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}</span>
                  </div>
                </div>
              </button>
            {/each}
          </div>
        </section>
      {/if}

      {#if ps.goals.length === 0}
        <div
          class={["ef-empty", emptyOver && "ef-drop-active"]}
          {@attach efDropZone({
            accept: (p): p is PlannerGoalDragPayload => p.channel === "planner-goal",
            onStateChange: ({ isOver }) => (emptyOver = isOver),
            onDrop: (p) => handleDropGoalAt(-1, p, "before"),
          })}
        >
          队列为空。点击或拖入「添加干员」中的干员，一键规划等级、精阶、四项技能专精与配套专武。
        </div>
      {:else}
        <div class="pl-goals">
          {#each ps.goals as goal, gIdx (goal.id)}
            {const essenceWeapon = $derived(goal.includeWeapon && goal.weaponId ? ESSENCE_CATALOG.weapons[goal.weaponId] : undefined)}
            {const essenceStop = $derived(essenceWeapon ? (queueEssenceRoute.byWeaponId[essenceWeapon.id] ?? getBestSpotForSingleWeapon(essenceWeapon.id)) : null)}
            <PlannerGoalCard
              {goal}
              goalIndex={gIdx}
              expanded={Boolean(expandedIds[goal.id])}
              {essenceStop}
              essenceGraduated={essenceWeapon ? essenceGradSet.has(essenceWeapon.id) : false}
              inEssenceList={essenceWeapon ? essenceSelectedSet.has(essenceWeapon.id) : false}
              onToggleExpand={() => (expandedIds[goal.id] = !expandedIds[goal.id])}
              onMutate={(fn) => mutateGoal(goal.id, fn)}
              onGraduate={() => account.graduateGoal(goal)}
              onRemove={() => removeGoal(goal.id)}
              onDropGoal={(payload, pos) => handleDropGoalAt(gIdx, payload, pos)}
            />
          {/each}
        </div>
      {/if}
    </div>

    <div class="pl-right">
      <PlannerMaterialsPanel
        {activeQueueWeaponIds}
        {queueOwnersByWeapon}
        queueEssenceStops={queueEssenceRoute.stops}
        {essenceGradSet}
        {missingInEssenceWeaponIds}
      />
    </div>
  </div>
</div>

<style>
  .pl-page { display: flex; flex-direction: column; gap: 1rem; }
  .pl-kpi {
    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); overflow: hidden;
  }
  @media (min-width: 640px) { .pl-kpi { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .pl-kpi-cell { padding: 0.75rem 0.9rem; border-right: 1px solid var(--border-subtle); border-bottom: 1px solid var(--border-subtle); }
  @media (min-width: 640px) { .pl-kpi-cell { padding: 0.95rem 1.2rem; border-bottom: 0; } .pl-kpi-cell:last-child { border-right: 0; } }
  .pl-kpi-k { display: flex; align-items: center; gap: 0.35rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .pl-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .pl-kpi-v { display: flex; align-items: baseline; gap: 0.25rem; margin-top: 0.4rem; line-height: 1; color: var(--ink); }
  .pl-kpi-v span { font-size: 1.6rem; font-weight: 600; }
  .pl-kpi-v small { font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary); }
  .pl-kpi-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; margin-top: 0.35rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .is-ok { color: var(--ok); }
  .is-warn { color: var(--warn); font-weight: 600; font-size: 1rem; }
  .pl-adj-btn { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .pl-cols { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .pl-cols { grid-template-columns: minmax(0, 7fr) minmax(0, 5fr); gap: 1.25rem; } }
  .pl-left { display: flex; flex-direction: column; gap: 0.75rem; min-width: 0; }
  .pl-right { min-width: 0; }
  .pl-bar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.625rem 0.9rem; }
  .pl-bar-title { display: flex; align-items: center; gap: 0.45rem; }
  .pl-bar-title h2 { margin: 0; font-size: 0.875rem; font-weight: 600; }
  .pl-step-num { display: inline-flex; align-items: center; justify-content: center; width: 1.25rem; height: 1.25rem; border-radius: 999px; background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700; }
  .pl-bar-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .pl-picker { display: flex; flex-direction: column; gap: 0.65rem; padding: 0.875rem; border-color: var(--accent); }
  .pl-picker-top, .pl-picker-search { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .pl-preset-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; font-size: 0.75rem; color: var(--ink-muted); }
  :global(.pl-search-in) { flex: 1; }
  .pl-op-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem; max-height: 16rem; overflow-y: auto; }
  @media (min-width: 640px) { .pl-op-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @media (min-width: 768px) { .pl-op-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .pl-op-btn {
    display: flex; align-items: center; gap: 0.375rem; height: 2.75rem; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-raised);
    text-align: left; font-size: 0.75rem; color: var(--ink-muted); cursor: grab;
  }
  .pl-op-btn:hover { border-color: var(--border-strong); background: var(--surface-subtle); }
  .pl-op-btn.is-in { border-color: var(--accent); background: var(--accent-bg); }
  .pl-op-meta { flex: 1; min-width: 0; color: var(--ink); }
  .pl-op-top { display: flex; align-items: center; justify-content: space-between; gap: 0.25rem; font-weight: 600; }
  .pl-op-sub { display: flex; gap: 0.3rem; font-size: 0.65rem; font-weight: 600; color: var(--ink-muted); }
  .pl-goals { display: flex; flex-direction: column; gap: 0.75rem; }
</style>
