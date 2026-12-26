<script lang="ts">
  import { Tooltip } from "bits-ui";
  import { Flag, Flame, Zap } from "@lucide/svelte";
  import type {
    ComboTriggerKind,
    CueInstructionReport,
    OperatorPanelReport,
    SlotRoleReport,
    TailExecutionReport,
  } from "#lib/domains/combat/api.gen";
  import type { CueDropTarget } from "#lib/domains/combat/timeline-editor";
  import { ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import {
    formatTailSpanCard,
    shouldShowCueWaitPill,
  } from "#lib/i18n/combat-reports";
  import type { CombatStepDragPayload } from "#lib/utils/dnd.svelte";
  import { formatWan } from "#lib/utils/format";
  import CueGapPill from "./CueGapPill.svelte";
  import CueOrbItem from "./CueOrbItem.svelte";
  import type { TrackRow } from "./track-rows";

  let {
    row,
    cueByProgramIdx,
    squadOperatorIds,
    resolvedRoles,
    panels,
    tailSpan,
    selectedStepIndex,
    onSelectStep,
    onDropCue,
  }: {
    row: TrackRow;
    cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>;
    squadOperatorIds: readonly string[];
    resolvedRoles: readonly SlotRoleReport[];
    panels: readonly OperatorPanelReport[];
    tailSpan?: TailExecutionReport;
    selectedStepIndex: number | null;
    onSelectStep: (programIndex: number) => void;
    onDropCue: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
  } = $props();

  let tailTipOpen = $state(false);

  const stanceByOp = $derived.by(() => {
    const map = new Map<string, string | null>();
    for (const p of panels) map.set(p.operatorId, p.stanceBadge ? ROLE_BADGE_LABELS[p.stanceBadge] : null);
    return map;
  });

  const comboTriggerBySlot = $derived.by(() => {
    const map = new Map<number, ComboTriggerKind>();
    for (const r of resolvedRoles) map.set(r.slot, r.comboTrigger);
    return map;
  });

  const tailCard = $derived(
    tailSpan && tailSpan.durationCombatMs >= 600 ? formatTailSpanCard(tailSpan) : null,
  );

  function areSimultaneousCombos(
    a: CueInstructionReport | undefined,
    b: CueInstructionReport | undefined,
  ): boolean {
    if (!a || !b || a.blockedReason || b.blockedReason) return false;
    if (shouldShowCueWaitPill(b)) return false;
    if (a.action !== "combo" || b.action !== "combo") return false;
    if (a.linkage?.kind !== "combo_from_trigger" || b.linkage?.kind !== "combo_from_trigger") {
      return false;
    }
    return a.linkage.triggerEventSeq > 0 && a.linkage.triggerEventSeq === b.linkage.triggerEventSeq;
  }

  function isDirectLinkFromPrev(
    prevPIdx: number | undefined,
    prevCue: CueInstructionReport | undefined,
    cue: CueInstructionReport,
  ): boolean {
    if (prevPIdx == null || !prevCue || cue.blockedReason || prevCue.blockedReason) return false;
    if (shouldShowCueWaitPill(cue) || areSimultaneousCombos(prevCue, cue)) return false;
    const lk = cue.linkage;
    if (!lk) return false;
    if (lk.kind === "combo_from_trigger") {
      return lk.sourceProgramIndex === prevPIdx;
    }
    if (lk.kind === "derived_follow_up") {
      return lk.parentProgramIndex === prevPIdx || (lk.parentProgramIndex == null && prevCue.slot === cue.slot);
    }
    if (lk.kind === "field_interaction") {
      return lk.fieldProgramIndex === prevPIdx;
    }
    return false;
  }
  interface DisplayStepEntry {
    pIdx: number;
    cue: CueInstructionReport;
    showGap: boolean;
    simulRole: "start" | "mid" | "end" | null;
    simulNext: boolean;
    directPrev: boolean;
  }

  const displayGroups = $derived.by(
    (): Array<{ key: string; isSimul: boolean; items: DisplayStepEntry[] }> => {
      const entries: DisplayStepEntry[] = [];
      for (let idxInRow = 0; idxInRow < row.indices.length; idxInRow += 1) {
        const pIdx = row.indices[idxInRow];
        const cue = cueByProgramIdx.get(pIdx);
        if (!cue) continue;
        const prevPIdx = idxInRow > 0 ? row.indices[idxInRow - 1] : undefined;
        const nextPIdx = idxInRow + 1 < row.indices.length ? row.indices[idxInRow + 1] : undefined;
        const prevCue = prevPIdx != null ? cueByProgramIdx.get(prevPIdx) : undefined;
        const nextCue = nextPIdx != null ? cueByProgramIdx.get(nextPIdx) : undefined;
        const showGap = shouldShowCueWaitPill(cue);
        const simulPrev = areSimultaneousCombos(prevCue, cue);
        const simulNext = areSimultaneousCombos(cue, nextCue);
        const simulRole: "start" | "mid" | "end" | null =
          !simulPrev && simulNext
            ? "start"
            : simulPrev && simulNext
              ? "mid"
              : simulPrev && !simulNext
                ? "end"
                : null;
        const directPrev = isDirectLinkFromPrev(prevPIdx, prevCue, cue);
        entries.push({ pIdx, cue, showGap, simulRole, simulNext, directPrev });
      }

      const groups: Array<{ key: string; isSimul: boolean; items: DisplayStepEntry[] }> = [];
      for (const entry of entries) {
        if (entry.simulRole === "start") {
          groups.push({ key: `simul-${entry.pIdx}`, isSimul: true, items: [entry] });
        } else if ((entry.simulRole === "mid" || entry.simulRole === "end") && groups.at(-1)?.isSimul) {
          groups[groups.length - 1].items.push(entry);
        } else {
          groups.push({ key: `step-${entry.pIdx}`, isSimul: false, items: [entry] });
        }
      }
      return groups;
    },
  );
</script>

{#snippet stepNode(item: DisplayStepEntry)}
  <div class="crr-step-wrap">
    {#if item.showGap && item.cue.waitBefore}
      <CueGapPill
        wait={item.cue.waitBefore}
        targetOperatorId={item.cue.operatorId}
        {squadOperatorIds}
        {cueByProgramIdx}
        hasStanceRail={item.cue.activeStanceOwnerSlot != null}
      />
    {:else if item.directPrev}
      <span
        class={["crr-conn", item.cue.linkage?.kind === "combo_from_trigger" ? "is-combo" : "is-derived"]}
        aria-hidden="true"
      >─▸</span>
    {/if}
    <CueOrbItem
      cue={item.cue}
      selected={selectedStepIndex === item.pIdx}
      rowKind={row.rowKind}
      activeStance={stanceByOp.get(item.cue.operatorId) ?? null}
      fallbackComboTrigger={comboTriggerBySlot.get(item.cue.slot)}
      simulGroupRole={item.simulRole}
      onSelect={onSelectStep}
      onDrop={onDropCue}
    />
    {#if item.simulNext}
      <span class="crr-conn is-simul" title="同次触发并发连携" aria-hidden="true">═</span>
    {/if}
  </div>
{/snippet}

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
    {#each displayGroups as grp (grp.key)}
      {#if grp.isSimul}
        <div class="crr-simul-group">
          {#each grp.items as item (`cue-item-${item.pIdx}`)}
            {@render stepNode(item)}
          {/each}
        </div>
      {:else}
        {#each grp.items as item (`cue-item-${item.pIdx}`)}
          {@render stepNode(item)}
        {/each}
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
  .crr-simul-group {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    align-items: flex-start;
    column-gap: 0.15rem;
    row-gap: 0.5rem;
  }
  .crr-step-wrap {
    display: flex;
    flex-shrink: 0;
    align-items: flex-start;
    gap: 0.15rem;
  }
  .crr-conn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding-top: 1.95rem;
    font-size: 10px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -1px;
    user-select: none;
  }
  .crr-conn.is-combo,
  .crr-conn.is-simul {
    color: var(--ok);
  }
  .crr-conn.is-simul {
    font-size: 12px;
    letter-spacing: 0;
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
