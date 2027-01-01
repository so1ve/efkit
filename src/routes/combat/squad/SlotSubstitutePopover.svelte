<script lang="ts">
  import { ArrowLeftRight, Loader2, Square, UserCheck } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { SearchProgress, SquadRecommendation } from "#lib/domains/combat/api.gen";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import {
    startSolveSession,
    type SolveSessionHandle,
  } from "#lib/domains/combat/combat-worker-client";
  import { buildSlotSubstituteQuery } from "#lib/domains/combat/query";
  import { resolveMetricForScenario } from "#lib/domains/combat/results";
  import type { RosterStage } from "#lib/domains/combat/types";
  import {
    OPERATOR_META,
    resolveOperatorId,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import {
    ELEM_LABELS,
    ROSTER_STAGE_LABELS,
    SEARCH_STAGE_LABELS,
  } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { formatWan, rarityColorVar } from "#lib/utils/format";

  interface SubstituteRow {
    readonly operatorId: OperatorId;
    readonly metric: number;
    readonly feasible: boolean;
    readonly deltaPct: number | null;
  }

  const STAGE_OPTIONS: readonly { value: RosterStage; label: string }[] = [
    { value: "actual", label: ROSTER_STAGE_LABELS.actual },
    { value: "planned", label: ROSTER_STAGE_LABELS.planned },
    { value: "maxed", label: ROSTER_STAGE_LABELS.maxed },
  ];

  let {
    slotIndex,
    onClose,
  }: {
    slotIndex: number | null;
    onClose: () => void;
  } = $props();

  let previewStage = $state<RosterStage>("actual");
  let ownedOnly = $state(rosterStore.hasPersonalData);
  let running = $state(false);
  let progress = $state<SearchProgress | null>(null);
  let rows = $state<SubstituteRow[]>([]);
  let activeHandle: SolveSessionHandle | null = null;
  let runSeq = 0;

  const activeIdx = $derived(slotIndex ?? 0);
  const currentSlot = $derived(combatStore.resolvedSquad[activeIdx]);
  const targetName = $derived(OPERATOR_META[currentSlot.operatorId].name);
  const isTimedScenario = $derived(
    combatStore.state.scenario === "timed" || combatStore.state.scenario === "hot_burst",
  );
  const baselineMetric = $derived(
    combatStore.activeSolution?.feasible
      ? resolveMetricForScenario(combatStore.state.scenario, combatStore.activeSolution)
      : null,
  );
  const otherSquadOps = $derived(
    new Set(
      combatStore.state.squad
        .filter((_, i) => i !== activeIdx)
        .map((s) => s.operatorId),
    ),
  );

  function cancelProbe() {
    runSeq += 1;
    if (activeHandle) {
      activeHandle.cancel();
      activeHandle = null;
    }
    running = false;
  }

  function extractRows(recs: readonly SquadRecommendation[]): SubstituteRow[] {
    const out: SubstituteRow[] = [];
    const seen = new Set<OperatorId>();
    for (const rec of recs) {
      const subId = rec.operatorIds
        .map((id) => resolveOperatorId(id))
        .find((id): id is OperatorId => id !== null && !otherSquadOps.has(id));
      if (!subId || seen.has(subId)) continue;
      seen.add(subId);
      const feasible = rec.status === "solved" && rec.primaryMetric > 0;
      const deltaPct =
        feasible && baselineMetric && baselineMetric > 0
          ? ((rec.primaryMetric - baselineMetric) / baselineMetric) * 100
          : null;
      out.push({
        operatorId: subId,
        metric: rec.primaryMetric,
        feasible,
        deltaPct,
      });
    }
    return out;
  }

  $effect(() => {
    const idx = slotIndex;
    const stage = previewStage;
    const owned = ownedOnly;
    if (idx === null) {
      cancelProbe();
      return;
    }
    void runSubstituteSearch(idx, stage, owned);
    return () => {
      cancelProbe();
    };
  });

  async function runSubstituteSearch(idx: number, stage: RosterStage, owned: boolean) {
    cancelProbe();
    const seq = ++runSeq;
    running = true;
    progress = null;
    rows = [];

    const stateForQuery = {
      ...combatStore.state,
      rosterStage: stage,
    };
    const query = buildSlotSubstituteQuery({
      state: stateForQuery,
      slotIndex: idx,
      roster: combatStore.combatRoster,
      weapons: combatStore.combatWeapons,
      plannedGoals: combatStore.plannedGoalsOverlay,
      ownedOnly: owned && rosterStore.hasPersonalData,
      topK: 8,
      fidelity: "fast",
    });

    const handle = startSolveSession(query, {
      priority: "probe",
      isStale: () => seq !== runSeq || slotIndex !== idx,
      onProgress: (p) => {
        if (seq !== runSeq) return;
        progress = p;
        if (p.partialTop.length > 0) {
          rows = extractRows(p.partialTop);
        }
      },
    });
    activeHandle = handle;

    try {
      const res = await handle.promise;
      if (seq !== runSeq || !res) return;
      rows = extractRows(res.rawTop);
    } finally {
      if (seq === runSeq) {
        running = false;
        activeHandle = null;
      }
    }
  }

  function applySubstitute(candId: OperatorId) {
    if (slotIndex === null) return;
    cancelProbe();
    const txId = combatStore.replaceSlotOperator(slotIndex, candId);
    toastWithUndo(
      `已将 0${slotIndex + 1} 号位替换为「${OPERATOR_META[candId].name}」`,
      txId,
      "success",
    );
    onClose();
  }

  function formatMetric(value: number): string {
    return isTimedScenario ? `${formatWan(value)}` : `${formatWan(value)}/s`;
  }
</script>

{#if slotIndex !== null}
  <ResponsiveModal
    open={true}
    title="为 0{activeIdx + 1} 号位「{targetName}」查找平替"
    maxWidth="36rem"
    {onClose}
  >
    <div class="ssp-root">
      <ProgressBar active={running} label="正在实算平替干员排轴" />

      <div class="ssp-bar tabular-nums">
        <div class="ssp-bar-left">
          <SegmentedControl
            value={ownedOnly ? "owned" : "all"}
            options={[
              { value: "owned", label: "已有干员" },
              { value: "all", label: "全干员" },
            ]}
            size="xs"
            ariaLabel="平替范围"
            onchange={(v) => (ownedOnly = v === "owned")}
          />
          <SegmentedControl
            value={previewStage}
            options={STAGE_OPTIONS}
            size="xs"
            ariaLabel="平替对比练度阶段"
            onchange={(next) => (previewStage = next)}
          />
        </div>
        <div class="ssp-bar-right">
          {#if baselineMetric !== null && baselineMetric > 0}
            <span class="ssp-base">
              当前 <strong>{formatMetric(baselineMetric)}</strong>
            </span>
          {/if}
          {#if running}
            <button type="button" class="ef-btn ef-btn--xs ef-btn--danger" onclick={cancelProbe}>
              <Square size={9} />
              <span>停止</span>
            </button>
          {/if}
        </div>
      </div>

      {#if running}
        <div class="ssp-status tabular-nums">
          <span class="ef-spin"><Loader2 size={13} /></span>
          <span>
            {progress
              ? `${SEARCH_STAGE_LABELS[progress.stage]} (${progress.completedUnits}/${progress.totalUnits})`
              : "正在评估候选平替..."}
          </span>
        </div>
      {/if}

      {#if !running && rows.length === 0}
        <div class="ef-empty ssp-empty">
          <strong>暂无可替换的候选干员</strong>
          {#if ownedOnly && !rosterStore.hasPersonalData}
            <button
              type="button"
              class="ef-btn ef-btn--sm ef-btn--primary"
              onclick={() => {
                onClose();
                syncHubStore.openHub("skland");
              }}
            >
              <UserCheck size={13} />
              <span>同步我的名册</span>
            </button>
          {/if}
        </div>
      {:else}
        <div class="ssp-list tabular-nums">
          {#each rows as entry, idx (entry.operatorId)}
            {const op = $derived(getCombatOperator(entry.operatorId))}
            {const opName = $derived(OPERATOR_META[entry.operatorId].name)}
            {const rosterEntry = $derived(rosterStore.roster[entry.operatorId])}
            <div class={["ssp-row", idx === 0 && entry.feasible && "is-best"]}>
              <div class="ssp-op">
                <OperatorAvatar name={entry.operatorId} size="sm" />
                <div class="ssp-op-meta">
                  <div class="ssp-op-top">
                    <strong>{opName}</strong>
                    {#if op}
                      <span class="ssp-rarity" style:color={rarityColorVar(op.rarity)}>
                        {op.rarity}★
                      </span>
                      <span class="ef-badge">{ELEM_LABELS[op.element]}</span>
                    {/if}
                    {#if rosterEntry?.owned}
                      <span class="ssp-lv">Lv.{rosterEntry.level}</span>
                    {/if}
                  </div>
                </div>
              </div>

              <div class="ssp-metrics">
                {#if entry.feasible}
                  <div class="ssp-dps">
                    <strong class="font-display-num">{formatMetric(entry.metric)}</strong>
                    {#if entry.deltaPct !== null}
                      <span
                        class={[
                          "ssp-delta font-display-num",
                          entry.deltaPct >= 0 ? "is-pos" : "is-neg",
                        ]}
                      >
                        {entry.deltaPct >= 0 ? "+" : ""}{entry.deltaPct.toFixed(1)}%
                      </span>
                    {/if}
                  </div>
                {:else}
                  <span class="ef-badge ef-badge--warn">未能闭环</span>
                {/if}
                <button
                  type="button"
                  class={["ef-btn ef-btn--xs", idx === 0 && entry.feasible && "ef-btn--primary"]}
                  onclick={() => applySubstitute(entry.operatorId)}
                >
                  <ArrowLeftRight size={11} />
                  <span>替换</span>
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </ResponsiveModal>
{/if}

<style>
  .ssp-root {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .ssp-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
    padding: 0.45rem 0.6rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    font-size: 0.72rem;
  }
  .ssp-bar-left,
  .ssp-bar-right {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .ssp-base { color: var(--ink-muted); }
  .ssp-base strong { color: var(--ink); font-weight: 700; }
  .ssp-status {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.72rem;
    color: var(--ink-secondary);
  }
  .ssp-list {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }
  .ssp-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.55rem 0.65rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  .ssp-row.is-best {
    border-color: color-mix(in srgb, var(--accent) 52%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 28%, var(--surface));
  }
  .ssp-op {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    flex: 1;
  }
  .ssp-op-meta {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    min-width: 0;
  }
  .ssp-op-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.78rem;
    color: var(--ink);
  }
  .ssp-rarity { font-size: 0.6875rem; font-weight: 600; }
  .ssp-lv { font-size: 0.6875rem; color: var(--ink-muted); }
  .ssp-metrics {
    display: inline-flex;
    align-items: center;
    gap: 0.55rem;
    flex-shrink: 0;
  }
  .ssp-dps {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    line-height: 1.2;
  }
  .ssp-dps strong { font-size: 0.88rem; color: var(--ink); }
  .ssp-delta { font-size: 0.6875rem; font-weight: 700; }
  .ssp-delta.is-pos { color: var(--ok); }
  .ssp-delta.is-neg { color: var(--ink-muted); }
  .ssp-empty { gap: 0.5rem; }
  .ssp-empty strong { font-size: 0.85rem; color: var(--ink); }
</style>
