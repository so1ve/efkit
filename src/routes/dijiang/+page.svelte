<script lang="ts">
  import { Activity, Clock, Loader2, PieChart, Table2, Users } from "@lucide/svelte";
  import { watch } from "runed";
  import { untrack } from "svelte";
  import { toast } from "svelte-sonner";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SelectMenu, { type SelectOption } from "#lib/components/ui/SelectMenu.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import {
    ensureShipCatalog,
    getShipCatalog,
    isShipCatalogLoaded,
  } from "#lib/domains/dijiang/catalog";
  import {
    areRoomLocksEqual,
    filterLocksByOwnedOperators,
  } from "#lib/domains/dijiang/config";
  import { formatClockHour } from "#lib/domains/dijiang/shift-time";
  import type {
    CluePolicy,
    ClueSnipeMode,
    DijiangConfig,
    RoomKey,
  } from "#lib/domains/dijiang/types";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import {
    ensurePlannerCatalog,
    isPlannerCatalogLoaded,
  } from "#lib/domains/planner/catalog";
  import { profileRosterToSolverEntries } from "#lib/domains/roster/profile";
  import { formatDijiangRoom } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import { registerTourHooks } from "#lib/tour";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import ClueDistributionPanel from "./ClueDistributionPanel.svelte";
  import { setDijiangUiContext } from "./context";
  import DijiangKpiBar from "./DijiangKpiBar.svelte";
  import FacilityConfigPanel from "./FacilityConfigPanel.svelte";
  import MoodTimelineView from "./MoodTimelineView.svelte";
  import QuickTweakBar from "./QuickTweakBar.svelte";
  import RosterDrawer from "./RosterDrawer.svelte";
  import {
    buildManualAssignments,
    pruneLocksForAssignments,
    swapOperatorInAssignments,
    toggleHourLockInList,
    toggleOperatorLockInList,
  } from "./schedule-actions";
  import ScheduleBoard from "./ScheduleBoard.svelte";

  type DijiangTab = "schedule" | "mood" | "clues";

  const VIEW_TAB_ITEMS: readonly TabItem<DijiangTab>[] = [
    { value: "schedule", label: "两班排班表", icon: Table2 },
    { value: "mood", label: "24h 心情曲线", icon: Activity },
    { value: "clues", label: "线索分布与策略", icon: PieChart },
  ];

  const START_HOUR_OPTIONS: readonly SelectOption<number>[] = Array.from(
    { length: 24 },
    (_, hour) => {
      const clock = formatClockHour(hour);
      return {
        value: hour,
        label: clock,
        triggerLabel: `起始 ${clock}`,
        ...(hour === 0
          ? { description: "默认" }
          : hour === 4
            ? { description: "日常刷新" }
            : {}),
      };
    },
  );

  const gate = useCatalogGate(isShipCatalogLoaded, ensureShipCatalog);
  const shipCatalog = $derived(gate.ready ? getShipCatalog() : []);

  let activeTab = $state<DijiangTab>("schedule");
  let mobileConfigOpen = $state(false);
  let selectedCurveRoom = $state<RoomKey>("reception");
  let rosterOpen = $state(false);
  let plannerReady = $state(isPlannerCatalogLoaded());

  let initialized = false;
  $effect(() => {
    if (!gate.ready || initialized) return;
    initialized = true;
    untrack(() => {
      void dijiangStore.ensureInitialSolve();
      if (plannerStore.activeGoalCount > 0 && !plannerReady) {
        void ensurePlannerCatalog().then(() => {
          plannerReady = true;
        });
      }
    });
  });

  watch(
    () => dijiangStore.currentFingerprint,
    () => {
      if (gate.ready) dijiangStore.scheduleAutoSolve();
    },
    { lazy: true },
  );

  $effect(() =>
    registerTourHooks("dijiang", {
      setMobileConfigOpen: (open) => {
        mobileConfigOpen = open;
      },
      setActiveTab: (tab) => {
        if (tab === "schedule" || tab === "mood" || tab === "clues") {
          activeTab = tab;
        }
      },
    }),
  );

  const config = $derived(dijiangStore.config);
  const result = $derived(dijiangStore.result);
  const baseline = $derived(dijiangStore.baseline);
  const solving = $derived(dijiangStore.solving);
  const busy = $derived(dijiangStore.busy);

  const solverEntries = $derived(profileRosterToSolverEntries(rosterStore.roster, shipCatalog));
  const ownedSet = $derived(new Set(solverEntries.map((o) => o.id)));
  const candidates = $derived(
    shipCatalog.filter((op) => ownedSet.has(op.id)).sort(compareOperatorsFeaturedFirst),
  );
  const assignedLocation = $derived.by(() => {
    const map = new Map<OperatorId, string>();
    if (!result?.center) return map;
    const centerLabel = formatDijiangRoom("control_center");
    for (const id of result.center.a) map.set(id, `${centerLabel} A`);
    for (const id of result.center.b) map.set(id, `${centerLabel} B`);
    for (const r of result.rooms) {
      const roomLabel = formatDijiangRoom(r.room_key);
      for (const id of r.a) map.set(id, `${roomLabel} A`);
      for (const id of r.b) map.set(id, `${roomLabel} B`);
    }
    return map;
  });
  const activeLockCount = $derived(
    config.locks.reduce((s, l) => s + l.locked_a.length + l.locked_b.length + (l.hour != null ? 1 : 0), 0),
  );
  const plannerSummary = $derived(plannerReady ? plannerStore.computeSummary() : null);

  $effect(() => {
    if (!gate.ready) return;
    const pruned = filterLocksByOwnedOperators(config.locks, ownedSet);
    if (!areRoomLocksEqual(config.locks, pruned)) {
      dijiangStore.updateConfig((prev) => ({
        ...prev,
        locks: filterLocksByOwnedOperators(prev.locks, ownedSet),
      }));
    }
  });

  function toggleOpLock(roomKey: RoomKey, shift: "A" | "B", operatorId: OperatorId) {
    const currentAssignments = buildManualAssignments(result);
    dijiangStore.updateConfig((prev) => ({
      ...prev,
      locks: toggleOperatorLockInList(
        prev.locks,
        roomKey,
        shift,
        operatorId,
        currentAssignments,
      ),
    }));
  }

  function toggleHourLock(roomKey: RoomKey, hour: number) {
    dijiangStore.updateConfig((prev) => ({
      ...prev,
      locks: toggleHourLockInList(prev.locks, roomKey, hour),
    }));
  }

  function handleChangeHour(roomKey: RoomKey, nextHour: number): Promise<void> | void {
    const existingLock = config.locks.find((l) => l.room_key === roomKey);
    if (existingLock?.hour != null && existingLock.hour !== nextHour) {
      dijiangStore.updateConfig((prev) => ({
        ...prev,
        locks: prev.locks.map((l) =>
          l.room_key === roomKey ? { ...l, hour: nextHour } : l,
        ),
      }));
    }
    const assignments = buildManualAssignments(result).map((a) =>
      a.room_key === roomKey ? { ...a, hour: nextHour } : a,
    );
    if (assignments.length) return dijiangStore.runManualEvaluate(assignments);
  }

  function handleSwapOperator(roomKey: RoomKey, shift: "A" | "B", oldOperatorId: OperatorId, newOperatorId: OperatorId) {
    const next = swapOperatorInAssignments(
      buildManualAssignments(result),
      roomKey,
      shift,
      oldOperatorId,
      newOperatorId,
    );
    if (next) {
      const prunedLocks = pruneLocksForAssignments(config.locks, next);
      if (!areRoomLocksEqual(config.locks, prunedLocks)) {
        dijiangStore.updateConfig((prev) => ({
          ...prev,
          locks: pruneLocksForAssignments(prev.locks, next),
        }));
      }
      void dijiangStore.runManualEvaluate(next);
    }
  }

  function applySnipePatch(patch: Partial<CluePolicy>, nextKeep = dijiangStore.keepOtherRooms) {
    const snap = snapshotClone(config);
    const nextCfg: DijiangConfig = { ...snap, cluePolicy: { ...snap.cluePolicy, ...patch } };
    dijiangStore.runQuickSnipe(nextCfg, nextKeep);
  }

  function toggleSnipeClue(clueNum: number) {
    const cur = config.cluePolicy.snipe_clues;
    const nextSnipe = cur.includes(clueNum)
      ? cur.filter((n) => n !== clueNum)
      : [...cur, clueNum].sort((a, b) => a - b);
    applySnipePatch({ snipe_clues: nextSnipe });
  }

  function handleChangePolicy(next: CluePolicy) {
    const nextCfg = dijiangStore.updateConfig((prev) => ({ ...prev, cluePolicy: next }));
    void dijiangStore.runSolve(nextCfg);
  }

  function handleMaxedAll() {
    rosterStore.applyMaxedDijiang(shipCatalog);
    toast.success("已将帝江号全员设为精四满基建技能", {
      action: {
        label: "撤销",
        onClick: () => {
          rosterStore.undo();
          void dijiangStore.runSolve();
        },
      },
    });
    void dijiangStore.runSolve();
  }

  setDijiangUiContext({
    get availableCount() { return solverEntries.length; },
    get totalCatalogCount() { return shipCatalog.length; },
    get activeLockCount() { return activeLockCount; },
    get candidates() { return candidates; },
    get assignedLocation() { return assignedLocation; },
    get baseline() { return baseline; },
    get solvedResult() { return dijiangStore.solvedResult; },
    get locks() { return config.locks; },
    get plannerSummary() { return plannerSummary; },
    openRoster: () => {
      mobileConfigOpen = false;
      rosterOpen = true;
    },
    openMobileConfig: () => {
      mobileConfigOpen = true;
    },
    toggleOperatorLock: toggleOpLock,
    toggleHourLock,
    changeHour: handleChangeHour,
    swapOperator: handleSwapOperator,
    inspectRoomCurve: (rk) => {
      selectedCurveRoom = rk;
      activeTab = "mood";
    },
    changeCluePolicy: handleChangePolicy,
    maxedAll: handleMaxedAll,
  });
</script>

<svelte:head>
  <title>帝江号排班 | EFKit</title>
</svelte:head>

{#if gate.ready}
  <div class="dj-layout">
  {#if viewport.isCompact}
    <ResponsiveModal bind:open={mobileConfigOpen} variant="sheet" title="帝江号配置">
      <FacilityConfigPanel />
    </ResponsiveModal>
  {:else}
    <aside class="ef-panel dj-sidebar">
      <FacilityConfigPanel />
    </aside>
  {/if}

  <div class="dj-main">
    <DijiangKpiBar />

    <QuickTweakBar
      policy={config.cluePolicy}
      keepOtherRooms={dijiangStore.keepOtherRooms}
      {baseline}
      current={result}
      onToggleSnipeClue={toggleSnipeClue}
      onClearSnipe={() => applySnipePatch({ snipe_clues: [] })}
      onChangeSnipeMode={(mode: ClueSnipeMode) => applySnipePatch({ snipe_mode: mode })}
      onToggleKeepOtherRooms={(keep) => applySnipePatch({}, keep)}
    />

    <div class="dj-view-bar">
      <TabsBar
        bind:value={activeTab}
        items={VIEW_TAB_ITEMS}
        ariaLabel="排班视图切换"
        variant="underline"
        size="md"
        class="dj-view-tabs"
      />
      {#if activeTab !== "clues"}
        <div class="dj-start-ctrl">
          <Clock size={13} class="dj-start-icon" aria-hidden="true" />
          <SelectMenu
            size="sm"
            compact
            align="end"
            value={dijiangStore.shiftStartHour}
            options={START_HOUR_OPTIONS}
            ariaLabel="排班起始时刻"
            title="平移全船 A/B 班显示时间段，不影响稳态产出"
            onchange={(h) => dijiangStore.setShiftStartHour(h)}
          />
        </div>
      {/if}
    </div>

    {#if !result || !result.center}
      {#if solving}
        <div class="ef-empty dj-loading-empty" role="status" aria-live="polite">
          <Loader2 size={16} class="ef-spin" />
          <span>正在求解最优两班制排班...</span>
        </div>
      {:else if solverEntries.length === 0}
        <div class="ef-empty">
          <span>尚未选择可用干员，请先勾选已持有干员后再生成排班。</span>
          <button
            type="button"
            class="ef-btn ef-btn--sm ef-btn--primary"
            onclick={() => (rosterOpen = true)}
          >
            <Users size={13} /><span>选择可用干员</span>
          </button>
        </div>
      {:else}
        <div class="ef-empty">暂无排班结果，点击「生成排班」开始计算。</div>
      {/if}
    {:else}
      <div class={[busy && "ef-stale"]} aria-busy={busy}>
        {#if activeTab === "schedule"}
          <ScheduleBoard center={result.center} rooms={result.rooms} />
        {:else if activeTab === "mood"}
          <MoodTimelineView
            center={result.center}
            rooms={result.rooms}
            selectedRoomKey={selectedCurveRoom}
            onSelectRoomKey={(k) => (selectedCurveRoom = k)}
          />
        {:else}
          <ClueDistributionPanel
            distribution={result.clue_distribution}
            policy={config.cluePolicy}
            onChangePolicy={handleChangePolicy}
          />
        {/if}
      </div>
    {/if}
  </div>
</div>

  <RosterDrawer bind:open={rosterOpen} />
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>帝江号数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载帝江号数据" />
{/if}

<style>
  .dj-layout { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .dj-layout { grid-template-columns: 280px minmax(0, 1fr); gap: 1.25rem; } }
  .dj-sidebar { overflow: hidden; }
  .dj-main { display: flex; flex-direction: column; gap: 0.875rem; min-width: 0; }
  .dj-view-bar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; border-bottom: 1px solid var(--border);
  }
  :global(.dj-view-tabs) { flex: 1 1 auto; }
  :global(.dj-view-tabs .ef-tabs-list--underline) { border-bottom-color: transparent; }
  .dj-start-ctrl {
    display: inline-flex; align-items: center; gap: 0.35rem;
    padding-bottom: 0.3rem; flex-shrink: 0;
  }
  :global(.dj-start-icon) { color: var(--ink-muted); flex-shrink: 0; }
  .dj-loading-empty { flex-direction: row; }
</style>
