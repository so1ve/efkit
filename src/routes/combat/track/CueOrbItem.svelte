<script lang="ts">
  import { AlertCircle, AlertTriangle, ArrowLeftRight, Clock, Package } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import Tooltip from "#lib/components/ui/Tooltip.svelte";
  import type {
    BuffCoverageSpan,
    CueInstructionReport,
  } from "#lib/domains/combat/api.gen";
  import {
    getCombatOperator,
    resolveCueSkillIcon,
    resolveInterpolatedTriggerHint,
  } from "#lib/domains/combat/catalog";
  import {
    getCuePlayerOps,
    isStanceCapsuleOp,
  } from "#lib/domains/combat/report-metrics";
  import type {
    CombatStepDragPayload,
    CueDropTarget,
  } from "#lib/domains/combat/timeline-editor";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatCueActionLabel, formatCueHint } from "#lib/i18n/combat-action-keys";
  import {
    formatCoverageWarning,
    formatMoveBlockReason,
  } from "#lib/i18n/combat-audit";
  import { formatBuffKey } from "#lib/i18n/combat-buff-keys";
  import { ACTION_KIND_SHORT_LABELS } from "#lib/i18n/combat-core";
  import {
    formatChargeUltSummary,
    formatCompactOpNote,
    formatOrbEffectiveNote,
    formatOrbTopTag,
    formatStanceCapsuleWing,
    formatUltBuffDurationNote,
  } from "#lib/i18n/combat-timeline";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import {
    computeHorizontalEdge,
    efDraggable,
    efDropZone,
    isDragPayloadChannel,
  } from "#lib/utils/dnd.svelte";
  import { resolveOrbGhostColors } from "./orb-ghost";

  let {
    cue,
    selected,
    buffCovered = false,
    buffSpans,
    rowKind = "charge",
    activeStance = null,
    simulGroupRole = null,
    isReactiveFollowup = false,
    collapsedRoundProgramIndices,
    onSelect,
    onDrop,
  }: {
    cue: CueInstructionReport;
    selected: boolean;
    buffCovered?: boolean;
    buffSpans?: readonly BuffCoverageSpan[];
    rowKind?: "opener" | "charge" | "burst";
    activeStance?: string | null;
    simulGroupRole?: "start" | "mid" | "end" | null;
    isReactiveFollowup?: boolean;
    collapsedRoundProgramIndices?: readonly (readonly number[])[];
    onSelect: (programIndex: number) => void;
    onDrop: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
  } = $props();

  let dropSide = $state<"before" | "after" | null>(null);

  const formId = $derived(cue.formId || undefined);
  const opLabel = $derived(cue.action === "hold" ? "" : resolveOperatorName(cue.operatorId));
  const isChargeRow = $derived(
    rowKind === "charge" || cue.section === "charge_loop" || cue.section === "charge_tail",
  );
  const skillPicture = $derived(
    getSkillPicture(
      resolveCueSkillIcon(
        cue.operatorId,
        cue.action,
        formId,
        cue.iconKind,
      ),
    ),
  );
  const labels = $derived(
    formatCueActionLabel(cue.operatorId, cue.action, cue.actionKey, cue.variantKey),
  );
  const blockedText = $derived(
    cue.blockedReason ? formatMoveBlockReason(cue.blockedReason) : null,
  );
  const coverageWarnText = $derived(
    cue.coverageWarning ? formatCoverageWarning(cue.coverageWarning, cue.operatorId) : null,
  );
  const ops = $derived(cue.blockedReason ? [] : getCuePlayerOps(cue));
  const stanceOp = $derived(ops.find(isStanceCapsuleOp));
  const stanceWing = $derived(
    stanceOp ? formatStanceCapsuleWing(stanceOp, cue.controllerSlotAfter === cue.slot) : null,
  );
  const chargeUltInfo = $derived(
    !cue.blockedReason && cue.action === "ultimate" && isChargeRow && cue.chargeUlt
      ? formatChargeUltSummary(cue.chargeUlt)
      : null,
  );
  const compactOpInfo = $derived(ops.map(formatCompactOpNote).find(Boolean));
  const topTag = $derived(formatOrbTopTag(cue, isChargeRow));
  const effectiveNote = $derived(
    formatOrbEffectiveNote(cue, { isChargeRow }),
  );
  const ultBuffNote = $derived(
    !effectiveNote && !isChargeRow ? formatUltBuffDurationNote(cue, buffSpans) : "",
  );
  const displayNote = $derived(effectiveNote || ultBuffNote);
  const effect = $derived(formatCueHint(cue.cueHintKey, cue.cueHintSec, {
    operatorId: cue.operatorId,
    action: cue.action,
    formId: cue.formId,
  }));
  const comboHint = $derived(
    cue.action === "combo"
      ? resolveInterpolatedTriggerHint(
          getCombatOperator(cue.operatorId),
          undefined,
          activeStance,
        )
      : "",
  );
  const hasStanceRail = $derived(
    !cue.blockedReason &&
      (cue.activeStanceOwnerSlot != null || ops.some((op) => op.kind === "enhanced_basic_stance")),
  );
  const linkMicroTag = $derived.by((): { text: string; kind: "grant" | "consume" } | null => {
    if (cue.blockedReason) return null;
    if (cue.grantsLink) return { text: "赋连击", kind: "grant" };
    if (cue.consumedLinkStacks > 0) return { text: "吃连击", kind: "consume" };
    return null;
  });
  const ringClass = $derived.by(() => {
    if (cue.blockedReason) return "is-blocked";
    if (cue.coverageWarning) return "is-warn";
    if (chargeUltInfo) return "is-charge-ult";
    if (cue.action === "ultimate") return "is-ult";
    if (cue.action === "combo") return "is-combo";
    if (cue.action === "switch_controller") return "is-switch";
    if (cue.action === "plunge" || cue.action === "pickup") return "is-spec";
    if (cue.action === "hold") return "is-hold";
    return "is-bat";
  });
</script>

{#snippet orbButton()}
  <button
    type="button"
    class={["coi-orb", ringClass, selected && "is-sel", buffCovered && !selected && "is-buff-covered"]}
    aria-pressed={selected}
    aria-label="{cue.pressNumber != null ? `#${cue.pressNumber} ` : cue.action === "hold" ? ACTION_KIND_SHORT_LABELS.hold : ""}{opLabel} {labels.actionLabel}{displayNote ? `，${displayNote}` : ""} ({(cue.pressElapsedMs / 1000).toFixed(2)}s){blockedText ? `，受阻：${blockedText}` : ''}"
    title="{opLabel} {labels.actionLabel} ({(cue.pressElapsedMs / 1000).toFixed(2)}s){comboHint ? ` | 触发：${comboHint}` : ''}{effect ? ` | ${effect}` : ''}{displayNote && displayNote !== effect ? ` | ${displayNote}` : ''}{cue.coveredBuffs.length ? ` | ${cue.coveredBuffs.map((key) => formatBuffKey(key)).join("、")}` : ''}{chargeUltInfo ? ` | ${chargeUltInfo.detail}` : ''}"
    {@attach efDraggable({
      payload: (): CombatStepDragPayload => ({
        channel: "combat-step",
        mode: "move",
        fromIndex: cue.programIndex,
        action: cue.action,
        formId,
      }),
      ghost: { kind: "circle", ...resolveOrbGhostColors(cue.action, formId) },
    })}
    onclick={() => onSelect(cue.programIndex)}
  >
    {#if cue.action === "hold"}
      <Clock size={18} />
    {:else if cue.action === "pickup"}
      <Package size={18} />
    {:else if cue.action === "switch_controller"}
      <ArrowLeftRight size={17} />
    {:else}
      <EnhancedImg picture={skillPicture} alt="" class="coi-sk-img" />
    {/if}

    {#if cue.action !== "hold"}
      <span class="coi-av">
        <OperatorAvatar name={cue.operatorId} size={18} shape="circle" />
      </span>
    {/if}

    {#if cue.blockedReason}
      <span class="coi-flag is-danger"><AlertCircle size={11} /></span>
    {:else if cue.coverageWarning}
      <span class="coi-flag is-warn"><AlertTriangle size={10} /></span>
    {/if}

    {#if linkMicroTag}
      <span class={["coi-link-tag", `is-${linkMicroTag.kind}`]}>{linkMicroTag.text}</span>
    {/if}
  </button>
{/snippet}

<div
  class={[
    "coi-cell",
    stanceWing && "coi-cell--stance",
    isReactiveFollowup && !stanceWing && "coi-cell--reactive",
    hasStanceRail && "has-stance-rail",
    simulGroupRole && `is-simul-${simulGroupRole}`,
  ]}
  {@attach efDropZone({
    accept: (p): p is CombatStepDragPayload =>
      isDragPayloadChannel<CombatStepDragPayload>(p, "combat-step"),
    computePosition: (x, _y, el) => computeHorizontalEdge(el, x),
    onStateChange: ({ isOver, position }) => {
      dropSide = isOver ? position : null;
    },
    onDrop: (payload, position) =>
      onDrop(payload, {
        anchorProgramIndex: cue.programIndex,
        position,
        section: cue.section,
        loopRound: cue.loopRound,
        collapsedRoundProgramIndices,
      }),
  })}
>
  {#if dropSide}
    <span class={["coi-drop-bar", dropSide === "before" ? "is-l" : "is-r"]} aria-hidden="true"></span>
  {/if}

  {#if stanceWing && stanceOp}
    <div class="coi-stance-body">
      <div class="coi-stance-left">
        <div class="coi-top">
          {#if cue.pressNumber != null}
            <span class="font-display-num">#{cue.pressNumber}</span>
          {:else if cue.action === "hold"}
            <small>{ACTION_KIND_SHORT_LABELS.hold}</small>
          {/if}
          {#if chargeUltInfo}
            <em class="coi-tag is-charge">{chargeUltInfo.topBadge}</em>
          {/if}
        </div>
        {@render orbButton()}
        <span class="ef-trunc coi-lbl">{opLabel}{labels.shortLabel || "终结"}</span>
      </div>

      <Tooltip
        noDrag
        delayDuration={140}
        triggerClass={[
          "coi-wing",
          stanceOp.kind === "enhanced_basic_stance" && stanceOp.takesForcedControl && "is-takeover",
          selected && "is-sel",
          buffCovered && !selected && "is-buff-covered",
        ]}
        onTriggerClick={() => onSelect(cue.programIndex)}
      >
        {#snippet trigger()}
          <span class="coi-wing-badge">{stanceWing.badge}</span>
          <span class="coi-wing-dir">{stanceWing.directive}</span>
          {#if coverageWarnText}
            <span class="ef-trunc coi-wing-warn">{coverageWarnText}</span>
          {/if}
        {/snippet}
        <div class="coi-tip">
          <strong>{opLabel} {labels.actionLabel}</strong>
          {#each stanceWing.detailLines as line (line)}
            <span>{line}</span>
          {/each}
          {#if chargeUltInfo}
            <span class="coi-tip-charge">充能收益：{chargeUltInfo.detail}</span>
          {/if}
        </div>
      </Tooltip>
    </div>
  {:else}
    <div class="coi-top">
      {#if cue.pressNumber != null}
        <span class="font-display-num">#{cue.pressNumber}</span>
      {:else if cue.action === "hold"}
        <small>{ACTION_KIND_SHORT_LABELS.hold}</small>
      {/if}
      {#if topTag}
        <em class={["coi-tag", `is-${topTag.tone}`]}>{topTag.text}</em>
      {/if}
    </div>

    {@render orbButton()}

    <span class="ef-trunc coi-lbl">
      {cue.action === "hold" ? labels.actionLabel : `${opLabel}${labels.shortLabel || "战技"}`}
    </span>

    {#if blockedText}
      <span class="coi-note is-danger" title={blockedText}>
        <span class="ef-trunc">{blockedText}</span>
      </span>
    {:else if coverageWarnText}
      <span class="coi-note is-warn" title={coverageWarnText}>
        <span class="ef-trunc">{coverageWarnText}</span>
      </span>
    {:else if chargeUltInfo}
      <Tooltip noDrag delayDuration={140} triggerClass="coi-note coi-note--btn is-charge">
        {#snippet trigger()}
          <span class="ef-trunc">{effectiveNote}</span>
        {/snippet}
        <div class="coi-tip">
          <strong>{opLabel} 充能期功能大招</strong>
          <span>{chargeUltInfo.detail}</span>
        </div>
      </Tooltip>
    {:else if compactOpInfo}
      <Tooltip noDrag delayDuration={140} triggerClass="coi-note coi-note--btn is-op">
        {#snippet trigger()}
          <span class="ef-trunc">{compactOpInfo.note}</span>
        {/snippet}
        <div class="coi-tip">
          <strong>{opLabel} {labels.actionLabel}</strong>
          {#each compactOpInfo.detailLines as line (line)}
            <span>{line}</span>
          {/each}
        </div>
      </Tooltip>
    {:else if effectiveNote}
      <span class="coi-note">
        <span>{effectiveNote}</span>
      </span>
    {:else if ultBuffNote}
      <span class="coi-note is-buff-dur">
        <span>{ultBuffNote}</span>
      </span>
    {/if}
  {/if}
</div>

<style>
  .coi-cell {
    position: relative;
    display: flex;
    width: 4.5rem;
    flex-shrink: 0;
    flex-direction: column;
    align-items: center;
    padding-bottom: 3px;
    text-align: center;
    user-select: none;
  }
  @media (min-width: 640px) {
    .coi-cell:not(.coi-cell--stance):not(.coi-cell--reactive) {
      width: 5rem;
    }
  }
  .coi-cell--reactive {
    width: 4rem;
  }
  @media (min-width: 640px) {
    .coi-cell--reactive {
      width: 4.35rem;
    }
  }
  .coi-cell--reactive .coi-orb {
    width: 2.4rem;
    height: 2.4rem;
  }
  .coi-cell--reactive .coi-orb :global(.coi-sk-img) {
    width: 1.32rem;
    height: 1.32rem;
  }
  .coi-cell--reactive .coi-top {
    font-size: 0.58rem;
    color: var(--ink-muted);
  }
  .coi-cell--reactive .coi-lbl {
    font-size: 0.65rem;
    font-weight: 600;
  }
  .coi-cell--stance {
    width: 9.875rem;
    align-items: stretch;
  }
  .coi-cell.has-stance-rail {
    border-bottom: 2px solid var(--accent);
  }
  .coi-cell.is-simul-start,
  .coi-cell.is-simul-mid,
  .coi-cell.is-simul-end {
    border-bottom: 2px solid var(--ok);
  }
  .coi-drop-bar {
    position: absolute;
    top: 0.5rem;
    bottom: 0.5rem;
    z-index: 4;
    width: 2px;
    border-radius: 999px;
    background: var(--accent-bright);
  }
  .coi-drop-bar.is-l { left: -4px; }
  .coi-drop-bar.is-r { right: -4px; }
  .coi-top {
    display: flex;
    height: 1rem;
    align-items: center;
    justify-content: center;
    gap: 2px;
    margin-bottom: 3px;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  .coi-top small {
    font-weight: 600;
    color: var(--ink-muted);
  }
  .coi-tag {
    font-style: normal;
    border-radius: var(--radius-xs);
    padding: 0 3px;
    font-size: 8.5px;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
  }
  .coi-tag.is-off {
    border: 1px solid color-mix(in srgb, var(--skill-battle-border) 35%, transparent);
    background: color-mix(in srgb, var(--skill-battle-border) 12%, transparent);
    color: var(--ink-secondary);
  }
  .coi-tag.is-footwork,
  .coi-tag.is-plunge {
    border: 1px solid color-mix(in srgb, var(--skill-spec-border) 52%, transparent);
    background: color-mix(in srgb, var(--skill-spec-border) 16%, var(--surface));
    color: var(--ink);
  }
  .coi-tag.is-switch {
    border: 1px solid color-mix(in srgb, var(--accent) 65%, transparent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  .coi-tag.is-charge {
    border: 1px solid var(--auto-border);
    background: var(--auto-bg);
    color: var(--auto);
  }
  .coi-orb {
    position: relative;
    display: flex;
    width: 2.75rem;
    height: 2.75rem;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    border: 2px solid var(--skill-battle-border);
    background: var(--skill-battle-bg);
    color: var(--ink-secondary);
    cursor: grab;
    transition: transform var(--motion-fast) ease;
  }
  .coi-orb.is-ult { border-color: var(--skill-ult-border); background: var(--skill-ult-bg); }
  .coi-orb.is-charge-ult {
    border: 2.5px solid transparent;
    background:
      linear-gradient(var(--skill-ult-bg), var(--skill-ult-bg)) padding-box,
      linear-gradient(135deg, var(--auto) 0%, var(--auto) 50%, var(--skill-ult-border) 50%, var(--skill-ult-border) 100%) border-box;
  }
  .coi-orb.is-combo { border-color: var(--skill-combo-border); background: var(--skill-combo-bg); }
  .coi-orb.is-switch { border-color: var(--accent); background: var(--skill-switch-bg); color: var(--accent-bright); }
  .coi-orb.is-spec { border-color: var(--skill-spec-border); background: var(--skill-spec-bg); color: var(--skill-spec-ink); }
  .coi-orb.is-hold { border-style: dashed; border-color: var(--border-strong); background: var(--surface-subtle); }
  .coi-orb.is-blocked { border-color: var(--danger); background: var(--skill-blocked-bg); color: var(--skill-blocked-ink); }
  .coi-orb.is-warn { border-color: var(--warn); background: var(--skill-warn-bg); color: var(--skill-warn-ink); }
  .coi-orb.is-sel { box-shadow: 0 0 0 2.5px var(--accent-bright); transform: scale(1.06); }
  @media (prefers-reduced-motion: reduce) {
    .coi-orb.is-sel { transform: none; }
  }
  .coi-orb.is-buff-covered {
    box-shadow:
      0 0 0 2px color-mix(in srgb, var(--accent) 72%, transparent),
      0 0 10px color-mix(in srgb, var(--accent) 26%, transparent);
  }
  .coi-orb :global(.coi-sk-img) { width: 1.5rem; height: 1.5rem; object-fit: contain; pointer-events: none; }
  .coi-av { position: absolute; top: -5px; left: -5px; display: inline-flex; border-radius: 999px; box-shadow: 0 0 0 1px var(--avatar-dark-bg); }
  .coi-flag { position: absolute; top: -4px; right: -4px; display: inline-flex; width: 16px; height: 16px; align-items: center; justify-content: center; border-radius: 999px; color: var(--surface); }
  .coi-flag.is-danger { background: var(--danger); }
  .coi-flag.is-warn { background: var(--warn); }
  .coi-link-tag {
    position: absolute;
    bottom: -4px;
    right: -6px;
    border-radius: var(--radius-xs);
    padding: 0 3px;
    font-size: 8px;
    font-weight: 800;
    line-height: 1.25;
    white-space: nowrap;
    pointer-events: none;
  }
  .coi-link-tag.is-grant {
    border: 1px solid color-mix(in srgb, var(--ok) 65%, transparent);
    background: var(--surface);
    color: var(--ok);
  }
  .coi-link-tag.is-consume {
    border: 1px solid color-mix(in srgb, var(--accent) 75%, transparent);
    background: var(--surface);
    color: var(--ink);
  }
  .coi-lbl {
    width: 100%;
    margin-top: 4px;
    font-size: 0.6875rem;
    line-height: 1.2;
    font-weight: 700;
    color: var(--ink);
  }
  .coi-note {
    display: inline-flex;
    max-width: 100%;
    align-items: center;
    justify-content: center;
    gap: 2px;
    margin-top: 2px;
    font-size: 0.625rem;
    color: var(--ink-muted);
  }
  :global(.coi-note--btn) {
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    padding: 1px 4px;
    font-family: inherit;
    font-size: 0.625rem;
    line-height: 1.2;
    cursor: help;
  }
  :global(.coi-note--btn.is-charge) {
    background: var(--auto-bg);
    font-weight: 700;
    color: var(--auto);
  }
  :global(.coi-note--btn.is-op) {
    padding: 1px 1px;
    color: var(--ink-secondary);
    text-decoration: underline dotted color-mix(in srgb, var(--ink-muted) 65%, transparent);
    text-underline-offset: 2px;
  }
  :global(.coi-note--btn.is-op:hover),
  :global(.coi-note--btn.is-op:focus-visible) {
    color: var(--ink);
    text-decoration-color: var(--accent);
  }
  .coi-note.is-danger { width: 100%; border-radius: var(--radius-xs); background: var(--danger-bg); padding: 1px 3px; font-weight: 700; color: var(--danger); }
  .coi-note.is-warn { width: 100%; border-radius: var(--radius-xs); background: var(--warn-bg); padding: 1px 3px; font-weight: 700; color: var(--warn); }
  .coi-note.is-buff-dur { font-weight: 600; color: var(--accent-text); }

  /* 158px (9.875rem) wrap-safe composite stance capsule */
  .coi-stance-body {
    display: flex;
    width: 100%;
    align-items: stretch;
    gap: 0.15rem;
  }
  .coi-stance-left {
    display: flex;
    width: 4.375rem;
    min-width: 4.375rem;
    flex-shrink: 0;
    flex-direction: column;
    align-items: center;
  }
  :global(.coi-wing) {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 3px;
    margin-top: 1.15rem;
    border-radius: var(--radius-md);
    border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border-strong));
    background: color-mix(in srgb, var(--accent-bg) 32%, var(--surface-subtle));
    padding: 0.25rem 0.35rem;
    font-family: inherit;
    text-align: left;
    cursor: pointer;
  }
  :global(.coi-wing.is-takeover) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 52%, var(--surface));
  }
  :global(.coi-wing.is-sel) {
    outline: 2px solid var(--accent-bright);
    outline-offset: 1px;
  }
  :global(.coi-wing.is-buff-covered) {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 50%, transparent);
  }
  .coi-wing-badge {
    display: inline-flex;
    align-items: center;
    border-radius: var(--radius-xs);
    background: var(--accent-bright);
    padding: 1px 4px;
    font-size: 9px;
    font-weight: 800;
    line-height: 1.2;
    color: var(--accent-ink);
    white-space: nowrap;
  }
  .coi-wing-dir {
    width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 9.5px;
    font-weight: 700;
    line-height: 1.25;
    color: var(--ink);
  }
  .coi-wing-warn {
    width: 100%;
    font-size: 8.5px;
    font-weight: 700;
    color: var(--warn);
  }
  .coi-tip {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.7rem;
    color: var(--ink-secondary);
  }
  .coi-tip strong {
    font-size: 0.75rem;
    color: var(--ink);
  }
  .coi-tip-charge {
    margin-top: 2px;
    font-weight: 600;
    color: var(--accent-text);
  }
</style>
