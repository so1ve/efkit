<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { CueInstructionReport } from "#lib/domains/combat/api.gen";
  import { formatSpBars, SECTION_KIND_LABELS } from "#lib/domains/combat/catalog";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatCueActionLabel, formatCueHint } from "#lib/i18n/combat-keys";
  import { formatCoverageWarning, formatMoveBlockReason } from "#lib/i18n/combat-reports";
  import { EMPTY_CELL, formatWan } from "#lib/utils/format";

  let {
    cues,
    selectedStepIndex,
    onSelectStep,
  }: {
    cues: readonly CueInstructionReport[];
    selectedStepIndex: number | null;
    onSelectStep: (programIndex: number) => void;
  } = $props();
</script>

<section class="ef-panel ef-panel--clip">
  <div class="ef-resp-cards rsl-mobile tabular-nums">
    {#each cues as c (`m-cue-${c.programIndex}`)}
      {const isSel = $derived(selectedStepIndex === c.programIndex)}
      {const actLabel = $derived(formatCueActionLabel(c.operatorId, c.action, c.actionKey, c.variantKey).actionLabel)}
      {const hintText = $derived(formatCueHint(c.cueHintKey, c.cueHintSec))}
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
              {[hintText, c.isOffField ? "脱手" : ""].filter(Boolean).join(" / ") || EMPTY_CELL}
            {/if}
            {!c.blockedReason && c.coverageWarning && c.isOffField ? " / 脱手" : ""}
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
          <th>本步作用</th>
          <th class="r">技力变化</th>
          <th class="r">本步伤害</th>
          <th class="r">按键归因累计</th>
        </tr>
      </thead>
      <tbody>
        {#each cues as c (`d-cue-${c.programIndex}`)}
          {const isSel = $derived(selectedStepIndex === c.programIndex)}
          {const actLabel = $derived(formatCueActionLabel(c.operatorId, c.action, c.actionKey, c.variantKey).actionLabel)}
          {const hintText = $derived(formatCueHint(c.cueHintKey, c.cueHintSec))}
          <tr class={["rsl-tr", isSel && "is-cur"]} onclick={() => onSelectStep(c.programIndex)}>
            <td class="rsl-no-td font-display-num">{c.pressNumber != null ? `#${c.pressNumber}` : "等"}</td>
            <td class="rsl-muted">{SECTION_KIND_LABELS[c.section]}</td>
            <td class="rsl-strong font-display-num">{(c.pressElapsedMs / 1000).toFixed(2)}s</td>
            <td class="rsl-sec font-display-num">{(c.pressCombatMs / 1000).toFixed(2)}s</td>
            <td>
              <div class="rsl-op-cell">
                <OperatorAvatar name={c.operatorId} size="xs" />
                <strong>{resolveOperatorName(c.operatorId)} {actLabel}</strong>
                {#if c.isOffField && !c.blockedReason}<span class="ef-badge">脱手</span>{/if}
              </div>
            </td>
            <td class="rsl-note-td">
              {#if c.blockedReason}
                <strong class="is-danger">{formatMoveBlockReason(c.blockedReason)}</strong>
              {:else if c.coverageWarning}
                <strong class="is-warn">{formatCoverageWarning(c.coverageWarning, c.operatorId)}</strong>
              {:else}
                {hintText || EMPTY_CELL}
              {/if}
            </td>
            <td class="r rsl-sec">{formatSpBars(c.spBefore)} → {formatSpBars(c.spAfter)}</td>
            <td class="r rsl-strong font-display-num">{c.totalDamage > 0 ? formatWan(c.totalDamage) : EMPTY_CELL}</td>
            <td class="r rsl-sec font-display-num">{formatWan(c.cumulativeDamage)}</td>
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
  .rsl-note-td { max-width: 14rem; overflow: hidden; text-overflow: ellipsis; color: var(--ink-secondary); }
  .is-danger { color: var(--danger); }
  .is-warn { color: var(--warn); }
  .r { text-align: right; }
</style>
