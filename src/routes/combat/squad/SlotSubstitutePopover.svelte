<script lang="ts">
  import { ArrowLeftRight, Loader2, UserCheck } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { TierSolutionReport } from "#lib/domains/combat/api.gen";
  import {
    buildProbeSolveRequest,
    generateSlotSubstituteCandidates,
    type SlotSubstituteCandidate,
  } from "#lib/domains/combat/box-builder";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import { solveCombatAsync } from "#lib/domains/combat/combat-worker-client";
  import { createSlotUserInput, resolveSquadLoadout } from "#lib/domains/combat/loadout";
  import { analyzeSquadSynergy } from "#lib/domains/combat/synergy/analyze";
  import type { SquadSynergyReport } from "#lib/domains/combat/synergy/types";
  import type { RosterStage, SlotUserInput } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { ELEM_LABELS, ROSTER_STAGE_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { formatWan, rarityColorVar } from "#lib/utils/format";
  import { mapTuple4 } from "#lib/utils/math";

  interface EvaluatedSubstitute {
    readonly candidate: SlotSubstituteCandidate;
    readonly solution: TierSolutionReport;
    readonly synergy: SquadSynergyReport | null;
    readonly feasible: boolean;
    readonly elapsedDps: number;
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
  let running = $state(false);
  let completed = $state(0);
  let total = $state(0);
  let baselineDps = $state<number | null>(null);
  let results = $state<EvaluatedSubstitute[]>([]);
  let runSeq = 0;

  const activeIdx = $derived(slotIndex ?? 0);
  const currentSlot = $derived(combatStore.resolvedSquad[activeIdx]);
  const targetName = $derived(OPERATOR_META[currentSlot.operatorId].name);
  const squadIds = $derived(combatStore.resolvedSquad.map((s) => s.operatorId));

  const candidates = $derived(
    slotIndex !== null
      ? generateSlotSubstituteCandidates(squadIds, activeIdx, rosterStore.roster, 6)
      : [],
  );

  const sortedResults = $derived.by(() =>
    [...results].sort((a, b) => {
      if (a.feasible !== b.feasible) return a.feasible ? -1 : 1;
      return b.elapsedDps - a.elapsedDps;
    }),
  );

  $effect(() => {
    const idx = slotIndex;
    const stage = previewStage;
    const cands = candidates;
    if (idx === null) {
      runSeq += 1;
      running = false;
      return;
    }
    void evaluateCandidates(idx, stage, cands);
    return () => {
      runSeq += 1;
    };
  });

  async function evaluateCandidates(
    idx: number,
    stage: RosterStage,
    cands: readonly SlotSubstituteCandidate[],
  ) {
    const seq = ++runSeq;
    const isStale = () => seq !== runSeq || slotIndex !== idx;
    results = [];
    completed = 0;
    total = cands.length;
    baselineDps = null;

    if (cands.length === 0) {
      running = false;
      return;
    }
    running = true;

    // Resolve apples-to-apples baseline DPS under the selected previewStage
    if (
      combatStore.state.progressionSource === "roster" &&
      combatStore.state.rosterStage === stage &&
      combatStore.activeSolution &&
      !combatStore.isCustom
    ) {
      baselineDps = combatStore.activeSolution.elapsedDps;
    } else {
      const baseReq = buildProbeSolveRequest({
        baseState: combatStore.state,
        squad: combatStore.state.squad,
        rosterStage: stage,
        weaponPoolMode: combatStore.state.weaponPoolMode,
        weaponCopyStrict: combatStore.state.weaponCopyStrict,
        combatRoster: combatStore.combatRoster,
        combatWeapons: combatStore.combatWeapons,
        plannedGoals: combatStore.plannedGoalsOverlay,
        preserveLocks: true,
      });
      const baseResp = await solveCombatAsync(baseReq, { priority: "probe", isStale });
      if (isStale()) return;
      const baseSol =
        baseResp?.tiers.find((t) => t.tier === combatStore.state.activeTier) ??
        baseResp?.tiers.find((t) => t.tier === "standard") ??
        baseResp?.tiers[0] ??
        null;
      baselineDps = baseSol && !baseSol.infeasibleReason ? baseSol.elapsedDps : null;
    }

    const baseSquad = combatStore.state.squad;
    for (const cand of cands) {
      if (isStale()) return;
      const nextSquad = mapTuple4(baseSquad, (slot, sIdx): SlotUserInput => {
        if (sIdx !== idx) return slot;
        return createSlotUserInput(cand.operatorId, {
          rosterEntry: combatStore.combatRoster[cand.operatorId],
          roleIntent: slot.roleIntent,
        });
      });

      const req = buildProbeSolveRequest({
        baseState: {
          ...combatStore.state,
          pinnedMainControl:
            combatStore.state.pinnedMainControl === baseSquad[idx].operatorId
              ? null
              : combatStore.state.pinnedMainControl,
        },
        squad: nextSquad,
        rosterStage: stage,
        weaponPoolMode: combatStore.state.weaponPoolMode,
        weaponCopyStrict: combatStore.state.weaponCopyStrict,
        combatRoster: combatStore.combatRoster,
        combatWeapons: combatStore.combatWeapons,
        plannedGoals: combatStore.plannedGoalsOverlay,
        preserveLocks: true,
      });

      const resp = await solveCombatAsync(req, { priority: "probe", isStale });
      if (isStale()) return;
      completed += 1;
      const sol =
        resp?.tiers.find((t) => t.tier === combatStore.state.activeTier) ??
        resp?.tiers.find((t) => t.tier === "standard") ??
        resp?.tiers[0] ??
        null;
      if (!sol) continue;

      const resolved = resolveSquadLoadout(
        nextSquad,
        sol.squadLoadout,
        combatStore.combatRoster,
        combatStore.state.gearScope,
      );
      const synergy = analyzeSquadSynergy(resolved, sol);
      const feasible = !sol.infeasibleReason && sol.elapsedDps > 0;
      const deltaPct =
        feasible && baselineDps && baselineDps > 0
          ? ((sol.elapsedDps - baselineDps) / baselineDps) * 100
          : null;

      results = [
        ...results,
        {
          candidate: cand,
          solution: sol,
          synergy,
          feasible,
          elapsedDps: sol.elapsedDps,
          deltaPct,
        },
      ];
    }

    if (!isStale()) {
      running = false;
    }
  }

  function applySubstitute(candId: OperatorId) {
    if (slotIndex === null) return;
    const txId = combatStore.replaceSlotOperator(slotIndex, candId);
    toastWithUndo(
      `已将 0${slotIndex + 1} 号位替换为「${OPERATOR_META[candId].name}」`,
      txId,
      "success",
    );
    onClose();
  }
</script>

{#if slotIndex !== null}
  <ResponsiveModal
    open={true}
    title="为 0{activeIdx + 1} 号位「{targetName}」找已有平替"
    maxWidth="36rem"
    {onClose}
  >
    <div class="ssp-root">
      <ProgressBar active={running} label="正在实算平替干员排轴" />

      <div class="ssp-bar tabular-nums">
        <div class="ssp-bar-left">
          <span class="ssp-bar-lbl">练度对比</span>
          <SegmentedControl
            value={previewStage}
            options={STAGE_OPTIONS}
            size="xs"
            ariaLabel="平替对比练度阶段"
            onchange={(next) => (previewStage = next)}
          />
        </div>
        {#if baselineDps !== null && baselineDps > 0}
          <span class="ssp-base">
            原阵容实机 <strong>{formatWan(baselineDps)}/s</strong>
          </span>
        {/if}
      </div>

      {#if candidates.length === 0}
        <div class="ef-empty ssp-empty">
          <strong>暂无可替换的已持有干员</strong>
          <span>请先同步森空岛或在干员名册中标记你拥有的干员。</span>
          <button
            type="button"
            class="ef-btn ef-btn--sm ef-btn--primary"
            onclick={() => {
              onClose();
              syncHubStore.openHub("skland");
            }}
          >
            <UserCheck size={13} />
            <span>同步我的 BOX</span>
          </button>
        </div>
      {:else}
        {#if running}
          <div class="ssp-status tabular-nums">
            <span class="ef-spin"><Loader2 size={13} /></span>
            <span>正在按真实引擎实算平替效果 ({completed} / {total})...</span>
          </div>
        {/if}

        <div class="ssp-list tabular-nums">
          {#each sortedResults as entry, idx (entry.candidate.operatorId)}
            {const op = $derived(getCombatOperator(entry.candidate.operatorId))}
            {const opName = $derived(OPERATOR_META[entry.candidate.operatorId].name)}
            {const rosterEntry = $derived(rosterStore.roster[entry.candidate.operatorId])}
            <div class={["ssp-row", idx === 0 && entry.feasible && "is-best"]}>
              <div class="ssp-op">
                <OperatorAvatar name={entry.candidate.operatorId} size="sm" />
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
                  <div class="ssp-tags">
                    {#each entry.candidate.reasons as r (r)}
                      <span class="ef-badge">{r}</span>
                    {/each}
                    {#if entry.synergy}
                      <span class={["ef-badge", `ef-badge--${entry.synergy.verdictTone}`]}>
                        契合 {entry.synergy.compatibilityScore}%
                      </span>
                    {/if}
                  </div>
                </div>
              </div>

              <div class="ssp-metrics">
                {#if entry.feasible}
                  <div class="ssp-dps">
                    <strong class="font-display-num">{formatWan(entry.elapsedDps)}/s</strong>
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
                  onclick={() => applySubstitute(entry.candidate.operatorId)}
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
  .ssp-bar-left {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }
  .ssp-bar-lbl { font-weight: 600; color: var(--ink-secondary); }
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
  .ssp-tags { display: flex; flex-wrap: wrap; gap: 0.25rem; }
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
