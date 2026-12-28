<script lang="ts">
  import { Tooltip } from "bits-ui";
  import { ChevronDown, ChevronUp, Flag, Flame, Repeat, Zap } from "@lucide/svelte";
  import type {
    BuffCoverageSpan,
    CueInstructionReport,
    OperatorPanelReport,
    TailExecutionReport,
  } from "#lib/domains/combat/api.gen";
  import type { CueDropTarget } from "#lib/domains/combat/timeline-editor";
  import { COMBAT_TRACK_LABELS, ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { formatTailSpanCard } from "#lib/i18n/combat-reports";
  import type { CombatStepDragPayload } from "#lib/utils/dnd.svelte";
  import { formatWan } from "#lib/utils/format";
  import CueGapPill from "./CueGapPill.svelte";
  import CueOrbItem from "./CueOrbItem.svelte";
  import {
    buildCausalBeats,
    type CausalBeatStep,
    type CueDisplayRow,
  } from "./track-rows";

  let {
    row,
    cueByProgramIdx,
    squadOperatorIds,
    panels,
    buffSpans,
    coveredStepIndices,
    tailSpan,
    selectedStepIndex,
    onSelectStep,
    onDropCue,
    onToggleLoop,
  }: {
    row: CueDisplayRow;
    cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>;
    squadOperatorIds: readonly string[];
    panels: readonly OperatorPanelReport[];
    buffSpans?: readonly BuffCoverageSpan[];
    coveredStepIndices?: ReadonlySet<number>;
    tailSpan?: TailExecutionReport;
    selectedStepIndex: number | null;
    onSelectStep: (programIndex: number) => void;
    onDropCue: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
    onToggleLoop?: (sectionKey: string) => void;
  } = $props();

  let tailTipOpen = $state(false);

  const stanceByOp = $derived.by(() => {
    const map = new Map<string, string | null>();
    for (const p of panels) {
      map.set(p.operatorId, p.stanceBadge ? ROLE_BADGE_LABELS[p.stanceBadge] : null);
    }
    return map;
  });

  const tailCard = $derived(
    tailSpan && tailSpan.durationCombatMs >= 600 ? formatTailSpanCard(tailSpan) : null,
  );

  const causalBeats = $derived(buildCausalBeats(row.indices, cueByProgramIdx));

  const burstTimeStopMeta = $derived.by(() => {
    if (row.rowKind !== "burst") return null;
    const elapsedDur = Math.max(0, row.endElapsedMs - row.startElapsedMs);
    const combatDur = Math.max(0, row.endCombatMs - row.startCombatMs);
    const frozenMs = elapsedDur - combatDur;
    if (combatDur <= 0 || frozenMs < 1000) return null;
    return { combatDur, frozenMs };
  });

  const collapsedLoopMeta = $derived.by(() => {
    if (!row.isCollapsedLoop || !row.repeatCount) return null;
    const rounds = row.collapsedRoundProgramIndices;
    const totalSteps = rounds
      ? rounds.reduce((sum, r) => sum + r.length, 0)
      : row.indices.length * row.repeatCount;
    let firstPress: number | null = null;
    let lastPress: number | null = null;
    if (rounds) {
      for (const r of rounds) {
        for (const pIdx of r) {
          const pn = cueByProgramIdx.get(pIdx)?.pressNumber;
          if (pn != null) {
            if (firstPress == null) firstPress = pn;
            lastPress = pn;
          }
        }
      }
    }
    const pressRange =
      firstPress != null && lastPress != null && lastPress >= firstPress
        ? COMBAT_TRACK_LABELS.collapsedPressRange(firstPress, lastPress)
        : null;
    return { totalSteps, pressRange };
  });
</script>

{#snippet stepNode(item: CausalBeatStep, reactive: boolean, showInlineGap: boolean, showPrevArrow: boolean)}
  <div class="crr-step-wrap">
    {#if showInlineGap && item.showGap && item.cue.waitBefore}
      <CueGapPill
        wait={item.cue.waitBefore}
        targetCue={item.cue}
        {squadOperatorIds}
        {cueByProgramIdx}
        hasStanceRail={item.cue.activeStanceOwnerSlot != null}
      />
    {:else if reactive && showPrevArrow && item.directPrev}
      <span
        class={["crr-conn", item.cue.linkage?.kind === "combo_from_trigger" ? "is-combo" : "is-derived"]}
        aria-hidden="true"
      >→</span>
    {/if}
    <CueOrbItem
      cue={item.cue}
      selected={selectedStepIndex === item.pIdx}
      buffCovered={coveredStepIndices?.has(item.pIdx) ?? false}
      {buffSpans}
      rowKind={row.rowKind}
      activeStance={stanceByOp.get(item.cue.operatorId) ?? null}
      simulGroupRole={item.simulRole}
      isReactiveFollowup={reactive}
      collapsedRoundProgramIndices={row.isCollapsedLoop ? row.collapsedRoundProgramIndices : undefined}
      onSelect={onSelectStep}
      onDrop={onDropCue}
    />
    {#if item.simulNext}
      <span class="crr-conn is-simul" title={COMBAT_TRACK_LABELS.simultaneousComboTitle} aria-hidden="true">═</span>
    {/if}
  </div>
{/snippet}

<div class={["crr-round", `is-${row.rowKind}`]}>
  <div class="crr-head">
    <div class="crr-title">
      <span class={["crr-ic", `is-${row.rowKind}`]}>
        {#if row.rowKind === "burst"}
          <Flame size={12} />
        {:else if row.isCollapsedLoop}
          <Repeat size={12} />
        {:else if row.rowKind === "charge"}
          <Zap size={12} />
        {:else}
          <Flag size={12} />
        {/if}
      </span>
      <strong>{row.title}</strong>
      {#if row.isCollapsedLoop && row.repeatCount}
        <span class="crr-rep-badge font-display-num">×{row.repeatCount}</span>
      {/if}
    </div>

    <div class="crr-meta tabular-nums">
      {#if row.isCollapsedLoop && row.roundDurationMs != null && row.repeatCount && collapsedLoopMeta}
        <span>{COMBAT_TRACK_LABELS.perRoundTiming((row.roundDurationMs / 1000).toFixed(1), ((row.endElapsedMs - row.startElapsedMs) / 1000).toFixed(1))}</span>
        <b>{COMBAT_TRACK_LABELS.perRoundSteps(row.indices.length, collapsedLoopMeta.totalSteps)}</b>
        {#if collapsedLoopMeta.pressRange || row.totalDamage > 0}
          <span>{[collapsedLoopMeta.pressRange, row.totalDamage > 0 ? formatWan(row.totalDamage) : ""].filter(Boolean).join(" / ")}</span>
        {/if}
      {:else}
        <span>{(row.startElapsedMs / 1000).toFixed(1)}s - {(row.endElapsedMs / 1000).toFixed(1)}s</span>
        {#if burstTimeStopMeta}
          <span class="crr-cb-note" title="终结技播片期间停表，增益倒计时冻结">
            停表 {(burstTimeStopMeta.combatDur / 1000).toFixed(1)}s (时停 {(burstTimeStopMeta.frozenMs / 1000).toFixed(1)}s)
          </span>
        {/if}
        <b>{row.indices.length}步{row.totalDamage > 0 ? ` / ${formatWan(row.totalDamage)}` : ""}</b>
      {/if}
      {#if row.canToggleLoop && onToggleLoop && row.repeatCount}
        <button
          type="button"
          class="crr-loop-btn"
          aria-expanded={!row.isCollapsedLoop}
          onclick={() => onToggleLoop(row.sectionKey)}
        >
          {#if row.isCollapsedLoop}
            <ChevronDown size={11} /><span>{COMBAT_TRACK_LABELS.expandRounds(row.repeatCount)}</span>
          {:else}
            <ChevronUp size={11} /><span>{COMBAT_TRACK_LABELS.collapseTemplate(row.repeatCount)}</span>
          {/if}
        </button>
      {/if}
    </div>
  </div>

  <div class="crr-flow">
    {#each causalBeats as beat (beat.key)}
      {#if beat.followups.length > 0}
        {#if beat.lead.showGap && beat.lead.cue.waitBefore}
          <div class="crr-step-wrap">
            <CueGapPill
              wait={beat.lead.cue.waitBefore}
              targetCue={beat.lead.cue}
              {squadOperatorIds}
              {cueByProgramIdx}
              hasStanceRail={beat.lead.cue.activeStanceOwnerSlot != null}
            />
          </div>
        {/if}
        <div class={["crr-beat", beat.hasComboFollowup && "has-combo"]}>
          {@render stepNode(beat.lead, beat.causeKind === "simul_only", false, false)}
          {#if beat.causeKind === "simul_only"}
            {#each beat.followups as fstep (`cue-item-${fstep.pIdx}`)}
              {@render stepNode(fstep, true, true, false)}
            {/each}
          {:else}
            <span class="crr-cause" title={COMBAT_TRACK_LABELS.causalTitle} aria-hidden="true">
              <small>
                {beat.causeKind === "combo"
                  ? COMBAT_TRACK_LABELS.causalComboLead
                  : beat.causeKind === "plunge"
                    ? COMBAT_TRACK_LABELS.causalPlungeLead
                    : COMBAT_TRACK_LABELS.causalDerivedLead}
              </small>
              <i>⇒</i>
            </span>
            <div class="crr-react-chain">
              {#each beat.followups as fstep, fIdx (`cue-item-${fstep.pIdx}`)}
                {@render stepNode(fstep, true, true, fIdx > 0)}
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        {@render stepNode(beat.lead, false, true, false)}
      {/if}
    {/each}

    {#if tailCard && tailSpan}
      <Tooltip.Provider>
        <Tooltip.Root bind:open={tailTipOpen} delayDuration={140} disableCloseOnTriggerClick>
          <Tooltip.Trigger
            type="button"
            class={["crr-tail-card", tailSpan.activeStanceKey != null && "has-rail"]}
            onclick={() => (tailTipOpen = !tailTipOpen)}
          >
            <div class="crr-tail-top">
              <span class="crr-tail-badge font-display-num">{tailCard.badge}</span>
              {#if tailSpan.tailDamage > 0}
                <strong class="font-display-num crr-tail-dmg">{formatWan(tailSpan.tailDamage)}</strong>
              {/if}
            </div>
            <span class="crr-tail-sum">{tailCard.summary}</span>
          </Tooltip.Trigger>
          <Tooltip.Portal>
            <Tooltip.Content side="top" sideOffset={6} collisionPadding={10} class="ef-tooltip-content">
              <div class="crr-tail-tip">
                <strong>行末驻场收尾详情</strong>
                {#each tailCard.detailLines as line (line)}
                  <span>{line}</span>
                {/each}
                {#if tailSpan.tailDamage > 0}
                  <span class="crr-tail-tip-dmg">收尾阶段伤害：{formatWan(tailSpan.tailDamage)}</span>
                {/if}
              </div>
            </Tooltip.Content>
          </Tooltip.Portal>
        </Tooltip.Root>
      </Tooltip.Provider>
    {/if}
  </div>
</div>

<style>
  .crr-round {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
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
    gap: 0.4rem 0.5rem;
  }
  @media (min-width: 640px) {
    .crr-head {
      width: 10.25rem;
      flex-shrink: 0;
      flex-direction: column;
      flex-wrap: nowrap;
      align-items: flex-start;
      justify-content: flex-start;
      gap: 0.25rem;
      border-right: 1px solid var(--border-subtle);
      padding-top: 0.15rem;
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
  .crr-rep-badge {
    border-radius: 4px;
    border: 1px solid var(--auto-border);
    background: var(--auto-bg);
    padding: 0 5px;
    font-size: 0.6875rem;
    font-weight: 800;
    line-height: 1.35;
    color: var(--auto);
  }
  .crr-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.656rem;
    color: var(--ink-muted);
  }
  @media (min-width: 640px) {
    .crr-meta {
      flex-direction: column;
      align-items: flex-start;
      gap: 3px;
      padding-left: 1.6rem;
    }
  }
  .crr-meta b { font-weight: 600; color: var(--ink-secondary); }
  .crr-cb-note { font-size: 0.625rem; color: var(--accent-text); }
  .crr-loop-btn {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 1px 6px;
    font-family: inherit;
    font-size: 0.64rem;
    font-weight: 600;
    line-height: 1.4;
    color: var(--ink-secondary);
    white-space: nowrap;
    cursor: pointer;
  }
  .crr-loop-btn:hover {
    border-color: var(--auto);
    color: var(--ink);
  }
  .crr-loop-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .crr-flow {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    column-gap: 0.45rem;
    row-gap: 0.625rem;
    min-width: 0;
    flex: 1;
  }
  .crr-beat {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    align-items: flex-start;
    column-gap: 0.15rem;
    row-gap: 0.45rem;
    border-radius: 7px;
    border: 1px solid color-mix(in srgb, var(--border-strong) 75%, transparent);
    background: color-mix(in srgb, var(--surface) 78%, var(--surface-subtle));
    padding: 3px 5px 2px;
  }
  .crr-beat.has-combo {
    border-color: color-mix(in srgb, var(--ok) 32%, var(--border));
  }
  .crr-cause {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    padding: 1.25rem 2px 0;
    user-select: none;
  }
  .crr-cause small {
    font-size: 8.5px;
    font-weight: 700;
    line-height: 1;
    color: var(--ok);
    white-space: nowrap;
  }
  .crr-beat:not(.has-combo) .crr-cause small,
  .crr-beat:not(.has-combo) .crr-cause i {
    color: var(--accent-text);
  }
  .crr-cause i {
    font-style: normal;
    font-size: 11px;
    font-weight: 800;
    line-height: 1;
    color: var(--ok);
  }
  .crr-react-chain {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    align-items: flex-start;
    column-gap: 0.1rem;
    row-gap: 0.45rem;
    border-left: 1px dashed color-mix(in srgb, var(--ok) 35%, var(--border));
    padding-left: 3px;
  }
  .crr-step-wrap {
    display: flex;
    flex-shrink: 0;
    align-items: flex-start;
    gap: 0.12rem;
  }
  .crr-conn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding-top: 1.8rem;
    font-size: 10px;
    font-weight: 800;
    line-height: 1;
    user-select: none;
  }
  .crr-conn.is-combo,
  .crr-conn.is-simul {
    color: var(--ok);
  }
  .crr-conn.is-simul {
    font-size: 12px;
  }
  .crr-conn.is-derived {
    color: var(--accent-text);
  }
  :global(.crr-tail-card) {
    display: flex;
    max-width: 10.25rem;
    flex-shrink: 0;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    margin-top: 1.15rem;
    border-radius: 6px;
    border: 1px dashed color-mix(in srgb, var(--accent) 65%, var(--border-strong));
    background: color-mix(in srgb, var(--accent-bg) 24%, var(--surface));
    padding: 5px 7px;
    font-family: inherit;
    text-align: left;
    cursor: help;
    user-select: none;
  }
  :global(.crr-tail-card.has-rail) {
    border-bottom: 2px solid var(--accent);
  }
  :global(.crr-tail-card:hover),
  :global(.crr-tail-card:focus-visible) {
    border-color: var(--accent);
  }
  :global(.crr-tail-card:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .crr-tail-top {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.35rem;
  }
  .crr-tail-badge {
    border-radius: 3px;
    background: var(--accent-bg);
    padding: 1px 4px;
    font-size: 9.5px;
    font-weight: 800;
    color: var(--ink);
    white-space: nowrap;
  }
  .crr-tail-dmg {
    font-size: 10px;
    font-weight: 700;
    color: var(--accent-text);
    white-space: nowrap;
  }
  .crr-tail-sum {
    font-size: 10px;
    font-weight: 700;
    line-height: 1.25;
    color: var(--ink);
  }
  .crr-tail-tip {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.7rem;
    color: var(--ink-secondary);
  }
  .crr-tail-tip strong {
    font-size: 0.75rem;
    color: var(--ink);
  }
  .crr-tail-tip-dmg {
    margin-top: 2px;
    font-weight: 700;
    color: var(--ink);
  }
</style>
