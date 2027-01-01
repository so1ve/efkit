<script lang="ts">
  import {
    Ban,
    ClipboardList,
    Loader2,
    Lock,
    Play,
    RefreshCw,
    Square,
    Swords,
    UserCheck,
    X,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import type {
    MultiTeamSplitReport,
    SearchProgress,
    SolveFidelity,
    SolveResponse,
    SquadRecommendation,
  } from "#lib/domains/combat/api.gen";
  import {
    startSolveSession,
    type SolveSessionHandle,
  } from "#lib/domains/combat/combat-worker-client";
  import { buildSquadMemberPreviewsFromIds } from "#lib/domains/combat/presets";
  import { buildOpenDiscoveryQuery } from "#lib/domains/combat/query";
  import { extractBestTierReport } from "#lib/domains/combat/results";
  import type { RosterStage } from "#lib/domains/combat/types";
  import {
    ALL_OPERATOR_IDS,
    OPERATOR_META,
    resolveOperatorId,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import type { ProfileRosterMap } from "#lib/domains/roster/profile";
  import {
    formatCombatError,
    ROSTER_STAGE_LABELS,
    SEARCH_STAGE_LABELS,
  } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { appHistory, toastWithUndo } from "#lib/stores/history.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { formatWan } from "#lib/utils/format";

  type PoolScope = "owned" | "all";
  type RankingView = "raw" | "diversified";

  const STAGE_OPTIONS: readonly { value: RosterStage; label: string }[] = [
    { value: "actual", label: ROSTER_STAGE_LABELS.actual },
    { value: "planned", label: ROSTER_STAGE_LABELS.planned },
    { value: "maxed", label: ROSTER_STAGE_LABELS.maxed },
  ];

  const TEAM_COUNT_OPTIONS: readonly { value: "1" | "2" | "3"; label: string }[] = [
    { value: "1", label: "单队" },
    { value: "2", label: "拆 2 队" },
    { value: "3", label: "拆 3 队" },
  ];

  const FIDELITY_OPTIONS: readonly { value: SolveFidelity; label: string }[] = [
    { value: "fast", label: "极速" },
    { value: "balanced", label: "均衡" },
    { value: "full", label: "深度" },
  ];

  const RANKING_OPTIONS: readonly { value: RankingView; label: string }[] = [
    { value: "diversified", label: "多样推荐" },
    { value: "raw", label: "最高输出" },
  ];

  let {
    roster,
    onClose,
  }: {
    roster?: Partial<ProfileRosterMap>;
    onClose: () => void;
  } = $props();

  let poolScope = $state<PoolScope>(rosterStore.hasPersonalData ? "owned" : "all");
  let lockedOperators = $state<OperatorId[]>([]);
  let excludedOperators = $state<OperatorId[]>([]);
  let teamCountKey = $state<"1" | "2" | "3">("1");
  let fidelity = $state<SolveFidelity>("balanced");
  let boxStage = $state<RosterStage>("actual");
  let strictWeaponCopies = $state(true);
  let optimizeFormation = $state(true);
  let rankingView = $state<RankingView>("diversified");
  let lockPickerVal = $state<string>("__pick__");
  let excludePickerVal = $state<string>("__pick__");

  let running = $state(false);
  let progress = $state<SearchProgress | null>(null);
  let response = $state<SolveResponse | null>(null);
  let errorMsg = $state<string | null>(null);

  let activeHandle: SolveSessionHandle | null = null;
  let runSeq = 0;

  $effect(() => {
    return () => {
      cancelDiscovery();
    };
  });

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const teamCount = $derived(Number(teamCountKey) as 1 | 2 | 3);
  const requiredPoolSize = $derived(teamCount * 4);
  const isTimedScenario = $derived(
    combatStore.state.scenario === "timed" || combatStore.state.scenario === "hot_burst",
  );

  const availablePool = $derived.by((): OperatorId[] => {
    if (poolScope === "owned" && hasPersonalData && roster) {
      return ALL_OPERATOR_IDS.filter((id) => Boolean(roster[id]?.owned)).sort(
        (a, b) =>
          (OPERATOR_META[b].rarity - OPERATOR_META[a].rarity) ||
          (roster[b]?.level ?? 0) - (roster[a]?.level ?? 0),
      );
    }
    return [...ALL_OPERATOR_IDS].sort(
      (a, b) => OPERATOR_META[b].rarity - OPERATOR_META[a].rarity,
    );
  });

  const effectivePoolCount = $derived(
    availablePool.filter((id) => !excludedOperators.includes(id)).length,
  );
  const canRun = $derived(effectivePoolCount >= requiredPoolSize);

  const lockableOptions = $derived([
    { value: "__pick__", label: `锁定干员 (${lockedOperators.length}/3)` },
    ...availablePool
      .filter((id) => !lockedOperators.includes(id) && !excludedOperators.includes(id))
      .map((id) => ({
        value: id,
        label: `${OPERATOR_META[id].name} (${OPERATOR_META[id].rarity}★)`,
      })),
  ]);

  const excludableOptions = $derived([
    { value: "__pick__", label: `排除干员 (${excludedOperators.length})` },
    ...availablePool
      .filter((id) => !lockedOperators.includes(id) && !excludedOperators.includes(id))
      .map((id) => ({
        value: id,
        label: `${OPERATOR_META[id].name} (${OPERATOR_META[id].rarity}★)`,
      })),
  ]);

  const displayedSingleRecs = $derived.by((): readonly SquadRecommendation[] => {
    if (response) {
      return rankingView === "raw" ? response.rawTop : response.diversifiedTop;
    }
    if (running && progress?.partialTop.length) {
      return progress.partialTop;
    }
    return [];
  });

  const displayedSplits = $derived.by((): readonly MultiTeamSplitReport[] => {
    return response?.multiTeamSplits ?? [];
  });

  function addLocked(raw: string) {
    lockPickerVal = "__pick__";
    const id = resolveOperatorId(raw);
    if (!id || lockedOperators.length >= 3 || lockedOperators.includes(id)) return;
    lockedOperators = [...lockedOperators, id];
    excludedOperators = excludedOperators.filter((x) => x !== id);
  }

  function removeLocked(id: OperatorId) {
    lockedOperators = lockedOperators.filter((x) => x !== id);
  }

  function addExcluded(raw: string) {
    excludePickerVal = "__pick__";
    const id = resolveOperatorId(raw);
    if (!id || excludedOperators.includes(id)) return;
    excludedOperators = [...excludedOperators, id];
    lockedOperators = lockedOperators.filter((x) => x !== id);
  }

  function removeExcluded(id: OperatorId) {
    excludedOperators = excludedOperators.filter((x) => x !== id);
  }

  function cancelDiscovery() {
    runSeq += 1;
    if (activeHandle) {
      activeHandle.cancel();
      activeHandle = null;
    }
    running = false;
  }

  async function startDiscovery() {
    if (!canRun) return;
    cancelDiscovery();
    const seq = ++runSeq;
    running = true;
    progress = null;
    response = null;
    errorMsg = null;

    const useOwnedBox = poolScope === "owned" && hasPersonalData;
    const baseState = {
      ...combatStore.state,
      progressionSource: useOwnedBox ? ("roster" as const) : combatStore.state.progressionSource,
      rosterStage: boxStage,
    };

    const query = buildOpenDiscoveryQuery({
      state: baseState,
      requiredOperators: lockedOperators,
      excludedOperators,
      teamCount,
      ownedOnly: useOwnedBox,
      strictWeaponCopies: useOwnedBox && strictWeaponCopies && rosterStore.ownedWeaponCount > 0,
      optimizeFormation,
      fidelity,
      topK: teamCount === 1 ? 6 : 4,
      roster: useOwnedBox ? combatStore.combatRoster : undefined,
      weapons: useOwnedBox ? combatStore.combatWeapons : undefined,
      plannedGoals: useOwnedBox ? combatStore.plannedGoalsOverlay : undefined,
    });

    const handle = startSolveSession(query, {
      priority: "discovery",
      isStale: () => seq !== runSeq,
      onProgress: (p) => {
        if (seq !== runSeq) return;
        progress = p;
      },
    });
    activeHandle = handle;

    try {
      const res = await handle.promise;
      if (seq !== runSeq) return;
      if (!res) {
        running = false;
        return;
      }
      response = res;
      if (!res.ok && res.error) {
        errorMsg = formatCombatError(res.error, "自由配队求解失败");
      }
    } catch (err) {
      if (seq !== runSeq) return;
      errorMsg = err instanceof Error ? err.message : "自由配队求解异常";
    } finally {
      if (seq === runSeq) {
        running = false;
        activeHandle = null;
      }
    }
  }

  function resolveRecOpIds(rec: SquadRecommendation): OperatorId[] {
    return rec.operatorIds
      .map((id) => resolveOperatorId(id))
      .filter((id): id is OperatorId => id !== null);
  }

  function formatMetric(value: number): string {
    return isTimedScenario ? `${formatWan(value)} 总伤` : `${formatWan(value)}/s`;
  }

  function applyRecommendation(rec: SquadRecommendation, customLabel?: string) {
    cancelDiscovery();
    const ids = resolveRecOpIds(rec);
    if (ids.length !== 4) return;
    const label =
      customLabel ?? `载入自由配队「${ids.map((id) => OPERATOR_META[id].name).join(" / ")}」`;
    const useOwnedBox = poolScope === "owned" && hasPersonalData;
    const txId = appHistory.transaction({ label }, () => {
      combatStore.applyDiscoveredSquad(rec, label);
      if (useOwnedBox) {
        combatStore.setRosterStage(boxStage);
        if (rosterStore.ownedWeaponCount > 0) {
          combatStore.setWeaponPoolMode("owned");
          combatStore.setWeaponCopyStrict(strictWeaponCopies);
        }
      }
    });
    if (txId) {
      toastWithUndo(`已${label}`, txId, "success");
    }
    onClose();
  }

  function sendToPlanner(rec: SquadRecommendation) {
    const ids = resolveRecOpIds(rec);
    const tier = extractBestTierReport(rec, combatStore.state.activeTier);
    const members = ids.map((opId, idx) => ({
      operatorId: opId,
      weaponId:
        tier?.squadLoadout[idx]?.weaponId ||
        rec.squadInputs[idx]?.weaponId ||
        undefined,
    }));
    const title = ids.map((id) => OPERATOR_META[id].name).join(" / ");
    plannerStore.importSquadMembers(members, title);
  }
</script>

<div class="btb-pane">
  <div class="btb-controls">
    <div class="btb-row">
      <SegmentedControl
        value={poolScope}
        options={[
          { value: "owned", label: `我的名册 (${hasPersonalData ? availablePool.length : 0})` },
          { value: "all", label: `全干员 (${ALL_OPERATOR_IDS.length})` },
        ]}
        size="xs"
        ariaLabel="候选干员范围"
        onchange={(next) => {
          poolScope = next;
          lockedOperators = [];
          excludedOperators = [];
        }}
      />

      <SegmentedControl
        value={teamCountKey}
        options={TEAM_COUNT_OPTIONS}
        size="xs"
        ariaLabel="拆分队数"
        onchange={(next) => {
          teamCountKey = next;
        }}
      />

      <SegmentedControl
        value={fidelity}
        options={FIDELITY_OPTIONS}
        size="xs"
        ariaLabel="搜索精度"
        onchange={(next) => {
          fidelity = next;
        }}
      />

      {#if poolScope === "owned" && hasPersonalData}
        <SegmentedControl
          value={boxStage}
          options={STAGE_OPTIONS}
          size="xs"
          ariaLabel="练度阶段"
          onchange={(next) => {
            boxStage = next;
          }}
        />
      {/if}
    </div>

    <div class="btb-row btb-row--secondary">
      <SelectMenu
        value={lockPickerVal}
        options={lockableOptions}
        compact
        surface="raised"
        disabled={lockedOperators.length >= 3 || !canRun}
        ariaLabel="锁定必选干员"
        onchange={addLocked}
      />

      <SelectMenu
        value={excludePickerVal}
        options={excludableOptions}
        compact
        surface="raised"
        ariaLabel="排除干员"
        onchange={addExcluded}
      />

      <button
        type="button"
        aria-pressed={optimizeFormation}
        class={["ef-btn ef-btn--xs", optimizeFormation && "ef-btn--accent"]}
        onclick={() => (optimizeFormation = !optimizeFormation)}
      >
        自动站位
      </button>

      {#if poolScope === "owned" && hasPersonalData && rosterStore.ownedWeaponCount > 0}
        <button
          type="button"
          aria-pressed={strictWeaponCopies}
          class={["ef-btn ef-btn--xs", strictWeaponCopies && "ef-btn--accent"]}
          onclick={() => (strictWeaponCopies = !strictWeaponCopies)}
        >
          严格武器份数
        </button>
      {/if}

      <div class="btb-run-wrap">
        {#if running}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--danger"
            onclick={cancelDiscovery}
          >
            <Square size={10} />
            <span>停止</span>
          </button>
        {:else}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--primary"
            disabled={!canRun}
            onclick={startDiscovery}
          >
            {#if response}
              <RefreshCw size={11} />
              <span>重新推演</span>
            {:else}
              <Play size={11} />
              <span>开始推演</span>
            {/if}
          </button>
        {/if}
      </div>
    </div>

    {#if lockedOperators.length > 0 || excludedOperators.length > 0}
      <div class="btb-chips">
        {#each lockedOperators as opId (opId)}
          <span class="btb-chip btb-chip--lock">
            <Lock size={10} />
            <OperatorAvatar name={opId} size="xs" />
            <span>{OPERATOR_META[opId].name}</span>
            <button
              type="button"
              class="btb-chip-x"
              aria-label="取消锁定 {OPERATOR_META[opId].name}"
              onclick={() => removeLocked(opId)}
            >
              <X size={10} />
            </button>
          </span>
        {/each}
        {#each excludedOperators as opId (opId)}
          <span class="btb-chip btb-chip--excl">
            <Ban size={10} />
            <OperatorAvatar name={opId} size="xs" />
            <span>{OPERATOR_META[opId].name}</span>
            <button
              type="button"
              class="btb-chip-x"
              aria-label="取消排除 {OPERATOR_META[opId].name}"
              onclick={() => removeExcluded(opId)}
            >
              <X size={10} />
            </button>
          </span>
        {/each}
      </div>
    {/if}
  </div>

  <ProgressBar active={running} label="后台正在推演配队方案" />

  <ScrollArea class="btb-scroll" contentClass="btb-list">
    {#if poolScope === "owned" && (!hasPersonalData || effectivePoolCount < requiredPoolSize)}
      <div class="ef-empty btb-empty">
        <strong>需要至少 {requiredPoolSize} 名可用干员（当前 {effectivePoolCount} 名）</strong>
        <div class="btb-empty-acts">
          <button
            type="button"
            class="ef-btn ef-btn--sm ef-btn--primary"
            onclick={() => {
              onClose();
              syncHubStore.openHub("skland");
            }}
          >
            <UserCheck size={13} />
            <span>森空岛同步</span>
          </button>
          <button
            type="button"
            class="ef-btn ef-btn--sm"
            onclick={() => {
              poolScope = "all";
            }}
          >
            切换全干员推演
          </button>
        </div>
      </div>
    {:else if errorMsg}
      <div class="ef-empty btb-empty">
        <strong>{errorMsg}</strong>
        <button type="button" class="ef-btn ef-btn--sm" onclick={startDiscovery}>
          <RefreshCw size={12} />
          <span>重试</span>
        </button>
      </div>
    {:else if !running && !response}
      <div class="ef-empty btb-empty">
        <strong>
          {teamCount === 1
            ? `从 ${effectivePoolCount} 名干员中自由组合最优 4 人配队`
            : `从 ${effectivePoolCount} 名干员中拆分 ${teamCount} 支互不冲突队伍`}
        </strong>
        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--primary"
          disabled={!canRun}
          onclick={startDiscovery}
        >
          <Play size={12} />
          <span>开始推演</span>
        </button>
      </div>
    {:else}
      {#if running && progress}
        <div class="btb-progress tabular-nums">
          <span class="ef-spin"><Loader2 size={13} /></span>
          <span>
            {SEARCH_STAGE_LABELS[progress.stage]}
            ({progress.completedUnits}/{progress.totalUnits}，已筛 {progress.candidatesScreened} 队，{progress.simsEvaluated} 次仿真)
          </span>
        </div>
      {:else if response}
        <div class="btb-summary-bar tabular-nums">
          <span class="btb-summary-meta">
            {response.cancelled ? "已提前停止" : "已完成"} / 筛选 {response.candidatesScreened} 队 / {response.simsEvaluated} 次实算
          </span>
          {#if teamCount === 1 && response.rawTop.length > 1}
            <SegmentedControl
              value={rankingView}
              options={RANKING_OPTIONS}
              size="xs"
              ariaLabel="排序视图"
              onchange={(next) => {
                rankingView = next;
              }}
            />
          {/if}
        </div>
      {/if}

      {#if teamCount >= 2 && displayedSplits.length > 0}
        {#each displayedSplits as split (split.rank)}
          <div class="btb-card tabular-nums">
            <div class="btb-head">
              <div class="btb-title">
                <span class={["ef-badge font-display-num", split.rank === 1 ? "ef-badge--solid-accent" : "ef-badge--dark"]}>
                  方案 #{split.rank}
                </span>
                <strong>{teamCount} 队总计</strong>
              </div>
              <div class="btb-kpi">
                <strong class="font-display-num">{formatMetric(split.combinedMetric)}</strong>
              </div>
            </div>

            <div class="btb-split-teams">
              {#each split.teams as teamRec, teamIdx (`${split.rank}-${teamIdx}`)}
                {const ids = $derived(resolveRecOpIds(teamRec))}
                {const tier = $derived(extractBestTierReport(teamRec, combatStore.state.activeTier))}
                {const previews = $derived(
                  buildSquadMemberPreviewsFromIds(
                    ids,
                    (resolveOperatorId(tier?.mainControlOperatorId) ?? null),
                  ),
                )}
                <div class="btb-split-row">
                  <div class="btb-split-head">
                    <span class="ef-badge">第 {teamIdx + 1} 队</span>
                    <strong class="font-display-num">{formatMetric(teamRec.primaryMetric)}</strong>
                    <div class="btb-acts">
                      <button
                        type="button"
                        class="ef-btn ef-btn--xs"
                        onclick={() => sendToPlanner(teamRec)}
                      >
                        <ClipboardList size={11} />
                        <span>养成</span>
                      </button>
                      <button
                        type="button"
                        class="ef-btn ef-btn--xs ef-btn--primary"
                        onclick={() =>
                          applyRecommendation(teamRec, `载入方案 #${split.rank} 第 ${teamIdx + 1} 队`)}
                      >
                        <Swords size={11} />
                        <span>载入此队</span>
                      </button>
                    </div>
                  </div>
                  <SquadLineupStrip members={previews} size="sm" showWeapons {roster} />
                </div>
              {/each}
            </div>
          </div>
        {/each}
      {:else if displayedSingleRecs.length > 0}
        {#each displayedSingleRecs as rec, rankIdx (`${rec.operatorIds.join(",")}-${rankIdx}`)}
          {const ids = $derived(resolveRecOpIds(rec))}
          {const tier = $derived(extractBestTierReport(rec, combatStore.state.activeTier))}
          {const lockedSet = $derived(new Set<OperatorId>(lockedOperators))}
          {const previews = $derived(
            buildSquadMemberPreviewsFromIds(
              ids,
              resolveOperatorId(tier?.mainControlOperatorId) ?? null,
              lockedSet.size > 0 ? lockedSet : undefined,
            ),
          )}
          <div class="btb-card tabular-nums">
            <div class="btb-head">
              <div class="btb-title">
                <span class={["ef-badge font-display-num", rankIdx === 0 ? "ef-badge--solid-accent" : "ef-badge--dark"]}>
                  #{rankIdx + 1}
                </span>
                <strong>{ids.map((id) => OPERATOR_META[id].name).join(" / ")}</strong>
                {#if rec.status === "unresolved"}
                  <span class="ef-badge ef-badge--warn">未闭合</span>
                {/if}
              </div>
              <div class="btb-kpi">
                {#if rec.status === "solved"}
                  <strong class="font-display-num">{formatMetric(rec.primaryMetric)}</strong>
                  {#if tier}
                    <span>停表 {formatWan(tier.combatDps)}/s</span>
                  {/if}
                {:else}
                  <span class="ef-badge ef-badge--warn">暂未闭环</span>
                {/if}
              </div>
            </div>

            <SquadLineupStrip members={previews} size="sm" showWeapons {roster} />

            <div class="btb-foot">
              <span class="btb-meta">
                {rec.simsEvaluated > 0 ? `${rec.simsEvaluated} 次仿真验证` : ""}
              </span>
              <div class="btb-acts">
                <button
                  type="button"
                  class="ef-btn ef-btn--xs"
                  onclick={() => sendToPlanner(rec)}
                >
                  <ClipboardList size={11} />
                  <span>送入养成</span>
                </button>
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--primary"
                  onclick={() => applyRecommendation(rec)}
                >
                  <Swords size={11} />
                  <span>载入配队</span>
                </button>
              </div>
            </div>
          </div>
        {/each}
      {:else if !running && response}
        <div class="ef-empty btb-empty">
          <strong>当前约束下未找到可行组合</strong>
        </div>
      {/if}
    {/if}
  </ScrollArea>
</div>

<style>
  .btb-pane {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 18rem;
    overflow: hidden;
  }
  .btb-controls {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem 0.625rem;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--surface-raised);
    flex-shrink: 0;
  }
  .btb-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .btb-row--secondary {
    padding-top: 0.1rem;
  }
  .btb-run-wrap { margin-left: auto; }
  .btb-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
  .btb-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.12rem 0.35rem 0.12rem 0.28rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .btb-chip--lock {
    border-color: color-mix(in srgb, var(--accent) 48%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface));
  }
  .btb-chip--excl {
    border-color: color-mix(in srgb, var(--danger) 42%, var(--border));
    color: var(--ink-secondary);
  }
  .btb-chip-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0.1rem;
    border-radius: var(--radius-xs);
    color: var(--ink-muted);
  }
  .btb-chip-x:hover { color: var(--ink); background: var(--surface-subtle); }
  :global(.btb-scroll) {
    flex: 1;
    min-height: 0;
  }
  :global(.btb-list) {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.625rem;
  }
  .btb-empty {
    padding: 2rem 1.25rem;
    gap: 0.55rem;
  }
  .btb-empty strong { font-size: 0.85rem; color: var(--ink); }
  .btb-empty-acts { display: flex; flex-wrap: wrap; justify-content: center; gap: 0.4rem; }
  .btb-progress {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.4rem 0.6rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    font-size: 0.72rem;
    color: var(--ink-secondary);
  }
  .btb-summary-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
  .btb-summary-meta {
    font-size: 0.72rem;
    color: var(--ink-muted);
  }
  .btb-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.65rem 0.75rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  .btb-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
  .btb-title {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.78rem;
    color: var(--ink);
  }
  .btb-kpi {
    display: inline-flex;
    align-items: baseline;
    gap: 0.45rem;
    font-size: 0.72rem;
    color: var(--ink-muted);
  }
  .btb-kpi strong {
    font-size: 0.95rem;
    color: var(--ink);
  }
  .btb-split-teams {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }
  .btb-split-row {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding-top: 0.45rem;
    border-top: 1px solid var(--border-subtle);
  }
  .btb-split-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.75rem;
    color: var(--ink);
  }
  .btb-split-head .btb-acts { margin-left: auto; }
  .btb-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
  }
  .btb-meta {
    font-size: 0.6875rem;
    color: var(--ink-muted);
    flex: 1;
    min-width: 8rem;
  }
  .btb-acts {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }
</style>
