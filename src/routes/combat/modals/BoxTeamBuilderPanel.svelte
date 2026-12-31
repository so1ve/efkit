<script lang="ts">
  import {
    ClipboardList,
    Loader2,
    Play,
    RefreshCw,
    Square,
    Swords,
    UserCheck,
  } from "@lucide/svelte";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import {
    buildProbeSolveRequest,
    buildProbeSquadFromIds,
    generateBoxSquadCandidates,
    getOwnedCombatOperators,
    type BoxSquadCandidate,
  } from "#lib/domains/combat/box-builder";
  import { buildSquadMemberPreviewsFromIds } from "#lib/domains/combat/presets";
  import {
    runCombatProbeBatch,
    type CombatProbeJob,
    type CombatProbeOutcome,
  } from "#lib/domains/combat/probe-batch";
  import type { RosterStage } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import type { ProfileRosterMap } from "#lib/domains/roster/profile";
  import { ROSTER_STAGE_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { appHistory, toastWithUndo } from "#lib/stores/history.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { formatWan } from "#lib/utils/format";

  type BoxBuildResult = CombatProbeOutcome<BoxSquadCandidate>;

  const STAGE_OPTIONS: readonly { value: RosterStage; label: string }[] = [
    { value: "actual", label: ROSTER_STAGE_LABELS.actual },
    { value: "planned", label: ROSTER_STAGE_LABELS.planned },
    { value: "maxed", label: ROSTER_STAGE_LABELS.maxed },
  ];

  let {
    roster,
    onClose,
  }: {
    roster?: Partial<ProfileRosterMap>;
    onClose: () => void;
  } = $props();

  let anchorOperatorId = $state<OperatorId | "__any__">("__any__");
  let boxStage = $state<RosterStage>("actual");
  let boxOnlyOwnedWeapons = $state(true);
  let boxStrictCopy = $state(true);
  let boxRunning = $state(false);
  let boxCompleted = $state(0);
  let boxTotal = $state(0);
  let boxCurrentLabel = $state("");
  let boxResults = $state<BoxBuildResult[]>([]);
  let boxRunSeq = 0;

  $effect(() => {
    return () => {
      boxRunSeq += 1;
    };
  });

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const ownedOperators = $derived(
    hasPersonalData && roster ? getOwnedCombatOperators(roster) : [],
  );

  const anchorOptions = $derived([
    { value: "__any__" as const, label: "不限核心干员" },
    ...ownedOperators.map((id) => ({
      value: id,
      label: `${OPERATOR_META[id].name} (${OPERATOR_META[id].rarity}★)`,
    })),
  ]);

  const topBoxResults = $derived.by(() =>
    [...boxResults]
      .sort((a, b) => {
        if (a.feasible !== b.feasible) return a.feasible ? -1 : 1;
        return b.elapsedDps - a.elapsedDps;
      })
      .slice(0, 3),
  );

  function stopBoxBuilder() {
    boxRunSeq += 1;
    boxRunning = false;
    boxCurrentLabel = "";
  }

  async function runBoxBuilder() {
    if (!hasPersonalData || !roster || ownedOperators.length < 4) return;
    const runSeq = ++boxRunSeq;
    const selectedAnchor = anchorOperatorId === "__any__" ? null : anchorOperatorId;
    const candidates = generateBoxSquadCandidates(roster, {
      anchorOperatorId: selectedAnchor,
      maxCandidates: 8,
    });
    boxResults = [];
    boxCompleted = 0;
    boxTotal = candidates.length;
    boxRunning = candidates.length > 0;
    boxCurrentLabel = "";
    if (candidates.length === 0) return;

    const isStale = () => runSeq !== boxRunSeq;
    const useOwnedPool = boxOnlyOwnedWeapons && rosterStore.ownedWeaponCount > 0;

    const jobs: CombatProbeJob<BoxSquadCandidate>[] = candidates.map((candidate) => {
      const squad = buildProbeSquadFromIds(
        candidate.operatorIds,
        combatStore.combatRoster,
      );
      return {
        meta: candidate,
        label: candidate.label,
        squad,
        gearScope: "weapons_and_equips",
        request: buildProbeSolveRequest({
          baseState: combatStore.state,
          squad,
          rosterStage: boxStage,
          weaponPoolMode: useOwnedPool ? "owned" : "all",
          weaponCopyStrict: useOwnedPool && boxStrictCopy,
          combatRoster: combatStore.combatRoster,
          combatWeapons: combatStore.combatWeapons,
          plannedGoals: combatStore.plannedGoalsOverlay,
        }),
      };
    });

    await runCombatProbeBatch({
      jobs,
      progression: {
        source: "roster",
        rosterStage: boxStage,
        roster: combatStore.combatRoster,
        weapons: combatStore.combatWeapons,
        plannedGoals: combatStore.plannedGoalsOverlay,
      },
      preferredTier: "standard",
      isStale,
      onBeforeJob: (job) => {
        boxCurrentLabel = job.label ?? "";
      },
      onAfterJob: (completed) => {
        boxCompleted = completed;
      },
      onResult: (outcome) => {
        boxResults = [...boxResults, outcome];
      },
    });

    if (!isStale()) {
      boxRunning = false;
      boxCurrentLabel = "";
    }
  }

  function applyBoxResult(entry: BoxBuildResult) {
    stopBoxBuilder();
    const label = `载入 BOX 推荐「${entry.meta.label}」`;
    const txId = appHistory.transaction({ label }, () => {
      combatStore.loadSquadOperators(entry.meta.operatorIds, label);
      combatStore.setRosterStage(boxStage);
      if (boxOnlyOwnedWeapons && rosterStore.ownedWeaponCount > 0) {
        combatStore.setWeaponPoolMode("owned");
        combatStore.setWeaponCopyStrict(boxStrictCopy);
      }
    });
    if (txId) {
      toastWithUndo(`已${label}`, txId, "success");
    }
    onClose();
  }

  function sendBoxResultToPlanner(entry: BoxBuildResult) {
    const members = entry.meta.operatorIds.map((opId, idx) => ({
      operatorId: opId,
      weaponId: entry.solution.squadLoadout[idx]?.weaponId || undefined,
    }));
    plannerStore.importSquadMembers(members, entry.meta.label);
  }
</script>

<div class="btb-pane">
  {#if hasPersonalData && ownedOperators.length >= 4}
    <div class="btb-controls">
      <div class="btb-row">
        <SelectMenu
          value={anchorOperatorId}
          options={anchorOptions}
          compact
          surface="raised"
          ariaLabel="选择核心干员"
          onchange={(val) => {
            anchorOperatorId = val;
          }}
        />
        <SegmentedControl
          value={boxStage}
          options={STAGE_OPTIONS}
          size="xs"
          ariaLabel="推演练度阶段"
          onchange={(next) => {
            boxStage = next;
          }}
        />
        <button
          type="button"
          aria-pressed={boxOnlyOwnedWeapons}
          class={["ef-btn ef-btn--xs", boxOnlyOwnedWeapons && "ef-btn--accent"]}
          disabled={rosterStore.ownedWeaponCount === 0}
          onclick={() => (boxOnlyOwnedWeapons = !boxOnlyOwnedWeapons)}
        >
          仅用已有武器
        </button>
        {#if boxOnlyOwnedWeapons && rosterStore.ownedWeaponCount > 0}
          <button
            type="button"
            aria-pressed={boxStrictCopy}
            class={["ef-btn ef-btn--xs", boxStrictCopy && "ef-btn--accent"]}
            onclick={() => (boxStrictCopy = !boxStrictCopy)}
          >
            严格互斥
          </button>
        {/if}
        <div class="btb-run-wrap">
          {#if boxRunning}
            <button
              type="button"
              class="ef-btn ef-btn--xs ef-btn--danger"
              onclick={stopBoxBuilder}
            >
              <Square size={10} />
              <span>停止 ({boxCompleted}/{boxTotal})</span>
            </button>
          {:else}
            <button
              type="button"
              class="ef-btn ef-btn--xs ef-btn--primary"
              onclick={runBoxBuilder}
            >
              {#if boxResults.length > 0}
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
    </div>
  {/if}

  <ProgressBar active={boxRunning} label="正在按你的干员名册推演最优配队" />

  <ScrollArea class="btb-scroll" contentClass="btb-list">
    {#if !hasPersonalData || ownedOperators.length < 4}
      <div class="ef-empty btb-empty">
        <strong>需要至少 4 名已持有干员才能自动组队</strong>
        <span>同步森空岛或在干员名册中勾选已持有干员后，系统会自动筛选并实算排轴输出最高的 3 套阵容。</span>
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
            <span>森空岛一键同步</span>
          </button>
          <a href="/operators" class="ef-btn ef-btn--sm" onclick={onClose}>
            前往干员名册
          </a>
        </div>
      </div>
    {:else if boxResults.length === 0 && !boxRunning}
      <div class="ef-empty btb-empty">
        <strong>按你的 {ownedOperators.length} 名已持有干员实算排轴</strong>
        <span>先基于体系与属性预筛候选阵容，再调用后台引擎实算并流式输出 Top 3 阵容。</span>
        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--primary"
          onclick={runBoxBuilder}
        >
          <Play size={12} />
          <span>开始推演 Top 3</span>
        </button>
      </div>
    {:else}
      {#if boxRunning}
        <div class="btb-progress tabular-nums">
          <span class="ef-spin"><Loader2 size={13} /></span>
          <span>正在推演 ({boxCompleted} / {boxTotal})：{boxCurrentLabel}</span>
        </div>
      {/if}

      {#each topBoxResults as entry, rankIdx (entry.meta.key)}
        {const highlighted = $derived(
          entry.meta.substitutedOperatorId
            ? new Set<OperatorId>([entry.meta.substitutedOperatorId])
            : undefined,
        )}
        {const previews = $derived(
          buildSquadMemberPreviewsFromIds(
            entry.meta.operatorIds,
            (entry.solution.mainControlOperatorId as OperatorId) || null,
            highlighted,
          ),
        )}
        <div class="btb-card tabular-nums">
          <div class="btb-head">
            <div class="btb-title">
              <span class={["ef-badge font-display-num", rankIdx === 0 ? "ef-badge--solid-accent" : "ef-badge--dark"]}>
                #{rankIdx + 1}
              </span>
              <strong>{entry.meta.label}</strong>
              {#if entry.meta.source === "preset_4_4"}
                <span class="ef-badge ef-badge--ok">完整预设</span>
              {:else if entry.meta.source === "preset_3_4_sub"}
                <span class="ef-badge ef-badge--auto">平替补全</span>
              {:else}
                <span class="ef-badge">智能自组</span>
              {/if}
            </div>
            <div class="btb-kpi">
              {#if entry.feasible}
                <strong class="font-display-num">{formatWan(entry.elapsedDps)}/s</strong>
                <span>停表 {formatWan(entry.solution.combatDps)}/s</span>
              {:else}
                <span class="ef-badge ef-badge--warn">当前练度未能闭环</span>
              {/if}
              {#if entry.synergy}
                <span class={["ef-badge", `ef-badge--${entry.synergy.verdictTone}`]}>
                  契合 {entry.synergy.compatibilityScore}%
                </span>
              {/if}
            </div>
          </div>

          <SquadLineupStrip members={previews} size="sm" showWeapons {roster} />

          <div class="btb-foot">
            <span class="btb-meta">
              {#if entry.synergy}
                {entry.synergy.summary}
              {/if}
            </span>
            <div class="btb-acts">
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                onclick={() => sendBoxResultToPlanner(entry)}
              >
                <ClipboardList size={11} />
                <span>送入养成</span>
              </button>
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--primary"
                onclick={() => applyBoxResult(entry)}
              >
                <Swords size={11} />
                <span>载入配队</span>
              </button>
            </div>
          </div>
        </div>
      {/each}
    {/if}
  </ScrollArea>
</div>

<style>
  .btb-pane {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 16rem;
    overflow: hidden;
  }
  .btb-controls {
    padding: 0.45rem 0.625rem;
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
  .btb-run-wrap { margin-left: auto; }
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
  .btb-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
  }
  .btb-meta {
    font-size: 0.6875rem;
    color: var(--ink-secondary);
    flex: 1;
    min-width: 12rem;
  }
  .btb-acts {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }
</style>
