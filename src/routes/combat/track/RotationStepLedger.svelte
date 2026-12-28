<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { CueInstructionReport } from "#lib/domains/combat/api.gen";
  import {
    getCuePlayerOps,
    isStanceCapsuleOp,
    shouldShowCueWaitPill,
  } from "#lib/domains/combat/report-metrics";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatCueActionLabel } from "#lib/i18n/combat-action-keys";
  import {
    formatCoverageWarning,
    formatMoveBlockReason,
  } from "#lib/i18n/combat-audit";
  import { formatSpBars, SECTION_KIND_LABELS } from "#lib/i18n/combat-core";
  import {
    formatCueWaitPill,
    formatOrbEffectiveNote,
    formatOrbTopTag,
    formatStanceCapsuleWing,
  } from "#lib/i18n/combat-timeline";
  import { EMPTY_CELL, formatWan } from "#lib/utils/format";

  let {
    cues,
    squadOperatorIds,
    selectedStepIndex,
    onSelectStep,
  }: {
    cues: readonly CueInstructionReport[];
    squadOperatorIds: readonly string[];
    selectedStepIndex: number | null;
    onSelectStep: (programIndex: number) => void;
  } = $props();

  function formatLedgerNote(c: CueInstructionReport): string {
    const stance = getCuePlayerOps(c).find(isStanceCapsuleOp);
    if (stance) {
      const wing = formatStanceCapsuleWing(stance);
      return `[${wing.badge}] ${wing.directive}`;
    }
    return formatOrbEffectiveNote(c);
  }
</script>

<section class="ef-panel ef-panel--clip">
  <div class="ef-resp-cards rsl-mobile tabular-nums">
    {#each cues as c (`m-cue-${c.programIndex}`)}
      {const isSel = $derived(selectedStepIndex === c.programIndex)}
      {const actLabel = $derived(formatCueActionLabel(c.operatorId, c.action, c.actionKey, c.variantKey).actionLabel)}
      {const hintText = $derived(formatLedgerNote(c))}
      {const topTag = $derived(formatOrbTopTag(c))}
      {const waitPill = $derived(shouldShowCueWaitPill(c) && c.waitBefore ? formatCueWaitPill(c.waitBefore, { squadOperatorIds, targetCue: c }) : null)}
      <button type="button" class={["rsl-mcard", isSel && "is-sel"]} onclick={() => onSelectStep(c.programIndex)}>
        <div class="rsl-mtop">
          <div class="rsl-mid">
            <span class="rsl-no font-display-num">{c.pressNumber != null ? `#${c.pressNumber}` : "等"}</span>
            <span class="rsl-t font-display-num">{(c.pressElapsedMs / 1000).toFixed(2)}s</span>
            <OperatorAvatar name={c.operatorId} size="xs" />
            <span class="ef-trunc rsl-act">{resolveOperatorName(c.operatorId)} {actLabel}</span>
          </div>
          <div class="rsl-dmg">
            <strong>{c.totalDamage > 0 ? formatWan(c.totalDamage) : EMPTY_CELL}</strong>
            <span class="rsl-cum font-display-num">归因累{formatWan(c.cumulativeDamage)}</span>
          </div>
        </div>
        <div class="rsl-msub">
          <span class="ef-trunc rsl-note">
            {#if c.blockedReason}
              <strong class="is-danger">{formatMoveBlockReason(c.blockedReason)}</strong>
            {:else if c.coverageWarning}
              <strong class="is-warn">{formatCoverageWarning(c.coverageWarning, c.operatorId)}</strong>
            {:else}
              {[
                waitPill ? `前置${waitPill.top} ${waitPill.bottom}` : "",
                hintText,
                topTag ? topTag.text : "",
                c.grantsLink ? "赋连击" : c.consumedLinkStacks > 0 ? "吃连击" : "",
              ].filter(Boolean).join(" / ") || EMPTY_CELL}
            {/if}
          </span>
          <span class="rsl-sp">技力 {formatSpBars(c.spBefore)} → {formatSpBars(c.spAfter)}</span>
        </div>
      </button>
    {/each}
  </div>

  <div class="ef-resp-table">
    <table class="ef-table rsl-table tabular-nums">
      <thead>
        <tr>
          <th>#</th>
          <th>阶段</th>
          <th>操作时间</th>
          <th>停表时间</th>
          <th>干员与动作</th>
          <th>前置与本步作用</th>
          <th class="is-num">技力变化</th>
          <th class="is-num">本步伤害</th>
          <th class="is-num">按键归因累计</th>
        </tr>
      </thead>
      <tbody>
        {#each cues as c (`d-cue-${c.programIndex}`)}
          {const isSel = $derived(selectedStepIndex === c.programIndex)}
          {const actLabel = $derived(formatCueActionLabel(c.operatorId, c.action, c.actionKey, c.variantKey).actionLabel)}
          {const hintText = $derived(formatLedgerNote(c))}
          {const topTag = $derived(formatOrbTopTag(c))}
          {const waitPill = $derived(shouldShowCueWaitPill(c) && c.waitBefore ? formatCueWaitPill(c.waitBefore, { squadOperatorIds, targetCue: c }) : null)}
          <tr class={["rsl-tr", isSel && "is-cur"]} onclick={() => onSelectStep(c.programIndex)}>
            <td class="rsl-no-td font-display-num">{c.pressNumber != null ? `#${c.pressNumber}` : "等"}</td>
            <td class="rsl-muted">{SECTION_KIND_LABELS[c.section]}</td>
            <td class="rsl-strong font-display-num">{(c.pressElapsedMs / 1000).toFixed(2)}s</td>
            <td class="rsl-sec font-display-num">{(c.pressCombatMs / 1000).toFixed(2)}s</td>
            <td>
              <div class="rsl-op-cell">
                <OperatorAvatar name={c.operatorId} size="xs" />
                <strong>{resolveOperatorName(c.operatorId)} {actLabel}</strong>
                {#if topTag}<span class={["ef-badge", topTag.tone === "charge" && "ef-badge--auto"]}>{topTag.text}</span>{/if}
                {#if !c.blockedReason && c.grantsLink}<span class="ef-badge ef-badge--ok">赋连击</span>{/if}
                {#if !c.blockedReason && c.consumedLinkStacks > 0}<span class="ef-badge ef-badge--accent">吃连击</span>{/if}
              </div>
            </td>
            <td class="rsl-note-td">
              {#if c.blockedReason}
                <strong class="is-danger">{formatMoveBlockReason(c.blockedReason)}</strong>
              {:else if c.coverageWarning}
                <strong class="is-warn">{formatCoverageWarning(c.coverageWarning, c.operatorId)}</strong>
              {:else}
                {#if waitPill}<span class="rsl-wait-chip font-display-num">{waitPill.top} {waitPill.bottom}</span> {/if}{hintText || EMPTY_CELL}
              {/if}
            </td>
            <td class="is-num rsl-sec">{formatSpBars(c.spBefore)} → {formatSpBars(c.spAfter)}</td>
            <td class="is-num rsl-strong font-display-num">{c.totalDamage > 0 ? formatWan(c.totalDamage) : EMPTY_CELL}</td>
            <td class="is-num rsl-sec font-display-num">{formatWan(c.cumulativeDamage)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .rsl-mobile { gap: 0; }
  .rsl-mcard { display: flex; flex-direction: column; gap: 0.25rem; width: 100%; border: 0; border-bottom: 1px solid var(--border-subtle); background: transparent; padding: 0.5rem 0.625rem; text-align: left; }
  .rsl-mcard:last-child { border-bottom: 0; }
  .rsl-mcard.is-sel { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .rsl-mtop, .rsl-msub { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .rsl-mid { display: flex; min-width: 0; align-items: center; gap: 0.35rem; }
  .rsl-no { border-radius: 3px; background: var(--ink); padding: 1px 4px; font-size: 0.625rem; font-weight: 700; color: var(--surface); }
  .rsl-t { font-size: 0.6875rem; font-weight: 700; color: var(--ink-secondary); }
  .rsl-act { font-weight: 700; color: var(--ink); }
  .rsl-dmg { display: flex; flex-shrink: 0; align-items: baseline; gap: 0.3rem; }
  .rsl-cum { font-size: 0.656rem; color: var(--ink-muted); }
  .rsl-msub { font-size: 0.6875rem; color: var(--ink-muted); }
  .rsl-note { min-width: 0; }
  .rsl-sp { flex-shrink: 0; }
  .rsl-table { min-width: 740px; }
  .rsl-table th, .rsl-table td { padding: 0.45rem 0.5rem; white-space: nowrap; }
  .rsl-tr { cursor: pointer; }
  .rsl-no-td { font-weight: 700; color: var(--ink-secondary); }
  .rsl-strong { font-weight: 700; color: var(--ink); }
  .rsl-sec { color: var(--ink-secondary); }
  .rsl-muted { color: var(--ink-muted); }
  .rsl-op-cell { display: inline-flex; align-items: center; gap: 0.35rem; }
  .rsl-note-td { max-width: 17rem; overflow: hidden; text-overflow: ellipsis; color: var(--ink-secondary); }
  .rsl-wait-chip {
    display: inline-block;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0 4px;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .is-danger { color: var(--danger); }
  .is-warn { color: var(--warn); }
</style>
