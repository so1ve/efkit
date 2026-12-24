<script lang="ts">
  import { Flag, Flame, Zap } from "@lucide/svelte";
  import type {
    ChainStageSpan,
    CueInstructionReport,
    OperatorPanelReport,
  } from "#lib/domains/combat/api.gen";
  import type { CueDropTarget } from "#lib/domains/combat/timeline-editor";
  import { ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import type { CombatStepDragPayload } from "#lib/utils/dnd.svelte";
  import { formatWan } from "#lib/utils/format";
  import CueGapPill from "./CueGapPill.svelte";
  import CueOrbItem from "./CueOrbItem.svelte";
  import type { TrackRow } from "./track-rows";

  let {
    row,
    cueByProgramIdx,
    controllerChains,
    panels,
    selectedStepIndex,
    onSelectStep,
    onDropCue,
  }: {
    row: TrackRow;
    cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>;
    controllerChains: readonly ChainStageSpan[];
    panels: readonly OperatorPanelReport[];
    selectedStepIndex: number | null;
    onSelectStep: (programIndex: number) => void;
    onDropCue: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
  } = $props();

  const stanceByOp = $derived.by(() => {
    const map = new Map<string, string | null>();
    for (const p of panels) map.set(p.operatorId, p.stanceBadge ? ROLE_BADGE_LABELS[p.stanceBadge] : null);
    return map;
  });
</script>

<div class={["crr-round", `is-${row.rowKind}`]}>
  <div class="crr-head">
    <div class="crr-title">
      <span class={["crr-ic", `is-${row.rowKind}`]}>
        {#if row.rowKind === "burst"}
          <Flame size={12} />
        {:else if row.rowKind === "charge"}
          <Zap size={12} />
        {:else}
          <Flag size={12} />
        {/if}
      </span>
      <strong>{row.title}</strong>
    </div>

    <div class="crr-meta tabular-nums">
      <span>{(row.startElapsedMs / 1000).toFixed(1)}s - {(row.endElapsedMs / 1000).toFixed(1)}s</span>
      <b>{row.indices.length}步{row.totalDamage > 0 ? ` / ${formatWan(row.totalDamage)}` : ""}</b>
    </div>

  </div>

  <div class="crr-flow">
    {#each row.indices as pIdx (`cue-item-${pIdx}`)}
      {const cue = $derived(cueByProgramIdx.get(pIdx))}
      {#if cue}
        {const prevCue = $derived(cueByProgramIdx.get(pIdx - 1))}
        {const gapStartCombatMs = $derived(
          prevCue?.isOffField && !prevCue.blockedReason && prevCue.action !== "hold"
            ? prevCue.pressCombatMs
            : prevCue?.releaseCombatMs ?? 0,
        )}
        {const gapMs = $derived(cue.pressCombatMs - gapStartCombatMs)}
        {const showGap = $derived(gapMs >= 2400)}
        {const needsSp = $derived(cue.spCost > 0 && (prevCue?.spAfter ?? cue.spBefore) < cue.spCost - 0.5)}
        {const heavyCount = $derived(
          showGap
            ? controllerChains.filter(
                (ch) =>
                  ch.isFinalStrike &&
                  ch.hitCombatMs > gapStartCombatMs &&
                  ch.hitCombatMs <= cue.pressCombatMs,
              ).length
            : 0,
        )}
        <div class="crr-step-wrap">
          {#if showGap}
            <CueGapPill {gapMs} {heavyCount} {needsSp} />
          {/if}
          <CueOrbItem
            {cue}
            selected={selectedStepIndex === pIdx}
            activeStance={stanceByOp.get(cue.operatorId) ?? null}
            onSelect={onSelectStep}
            onDrop={onDropCue}
          />
        </div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .crr-round {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    margin-inline: -0.75rem;
    padding: 0.625rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
    border-left: 3px solid color-mix(in srgb, var(--ink) 50%, transparent);
  }
  @media (min-width: 640px) {
    .crr-round {
      flex-direction: row;
      align-items: stretch;
      gap: 0.75rem;
      margin-inline: -1rem;
      padding: 0.625rem 1rem;
    }
  }
  .crr-round.is-charge {
    border-left-color: color-mix(in srgb, var(--auto) 55%, transparent);
    background: color-mix(in srgb, var(--auto-bg) 15%, transparent);
  }
  .crr-round.is-burst {
    border-left-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 22%, transparent);
  }
  .crr-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  @media (min-width: 640px) {
    .crr-head {
      width: 8rem;
      flex-shrink: 0;
      flex-direction: column;
      flex-wrap: nowrap;
      align-items: flex-start;
      justify-content: flex-start;
      gap: 0.2rem;
      border-right: 1px solid var(--border-subtle);
      padding-top: 0.2rem;
      padding-right: 0.625rem;
    }
  }
  .crr-title {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.75rem;
    white-space: nowrap;
  }
  .crr-ic {
    display: inline-flex;
    width: 1.25rem;
    height: 1.25rem;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    background: var(--ink);
    color: var(--surface);
  }
  .crr-ic.is-charge { background: var(--auto-bg); color: var(--auto); }
  .crr-ic.is-burst { background: var(--accent-bright); color: var(--accent-ink); }
  .crr-meta {
    display: flex;
    gap: 0.375rem;
    font-size: 0.656rem;
    color: var(--ink-muted);
    white-space: nowrap;
  }
  @media (min-width: 640px) {
    .crr-meta { flex-direction: column; gap: 2px; padding-left: 1.6rem; }
  }
  .crr-meta b { font-weight: 600; color: var(--ink-secondary); }
  .crr-flow {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    column-gap: 0.25rem;
    row-gap: 0.625rem;
    min-width: 0;
    flex: 1;
  }
  .crr-step-wrap { display: flex; flex-shrink: 0; align-items: flex-start; gap: 0.25rem; }
</style>
