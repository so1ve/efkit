<script lang="ts">
  import { AlertCircle, AlertTriangle, Clock, Package } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { CueInstructionReport } from "#lib/domains/combat/api.gen";
  import {
    getCombatOperator,
    resolveCueSkillIcon,
    resolveInterpolatedTriggerHint,
  } from "#lib/domains/combat/catalog";
  import { resolveCueStatusIcon } from "#lib/domains/combat/status-icons";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatCueActionLabel, formatCueHint } from "#lib/i18n/combat-keys";
  import { formatCoverageWarning, formatMoveBlockReason } from "#lib/i18n/combat-reports";
  import type { CueDropTarget } from "#lib/domains/combat/timeline-editor";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { getStatusPicture } from "#lib/utils/assets/status";
  import {
    computeHorizontalEdge,
    efDraggable,
    efDropZone,
    type CombatStepDragPayload,
  } from "#lib/utils/dnd.svelte";

  let {
    cue,
    selected,
    activeStance = null,
    onSelect,
    onDrop,
  }: {
    cue: CueInstructionReport;
    selected: boolean;
    activeStance?: string | null;
    onSelect: (programIndex: number) => void;
    onDrop: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
  } = $props();

  let dropSide = $state<"before" | "after" | null>(null);

  const formId = $derived(cue.formId || undefined);
  const opLabel = $derived(resolveOperatorName(cue.operatorId));
  const skillPicture = $derived(
    getSkillPicture(
      resolveCueSkillIcon(
        cue.operatorId,
        cue.action,
        formId,
        cue.iconKind,
        cue.visualTag,
      ),
    ),
  );
  const labels = $derived(
    formatCueActionLabel(cue.operatorId, cue.action, cue.actionKey, cue.variantKey),
  );
  const cueHintText = $derived(formatCueHint(cue.cueHintKey, cue.cueHintSec));
  const blockedText = $derived(
    cue.blockedReason ? formatMoveBlockReason(cue.blockedReason) : null,
  );
  const coverageWarnText = $derived(
    cue.coverageWarning ? formatCoverageWarning(cue.coverageWarning, cue.operatorId) : null,
  );
  const statusIconUrl = $derived(
    resolveCueStatusIcon(cue.elemHint, cue.visualTag, cue.cueHintKey),
  );
  const statusPicture = $derived(getStatusPicture(statusIconUrl));
  const comboHint = $derived(
    cue.action === "combo"
      ? resolveInterpolatedTriggerHint(
          getCombatOperator(cue.operatorId),
          undefined,
          activeStance,
        )
      : "",
  );
  const ringClass = $derived.by(() => {
    if (cue.blockedReason) return "is-blocked";
    if (cue.coverageWarning) return "is-warn";
    if (cue.action === "ultimate" || cue.action === "ultimate_p2") return "is-ult";
    if (cue.action === "combo") return "is-combo";
    if (cue.action === "plunge" || cue.action === "pickup") return "is-spec";
    if (cue.action === "hold") return "is-hold";
    return "is-bat";
  });
</script>

<div
  data-playback-orb={cue.programIndex}
  class="coi-cell"
  {@attach efDropZone({
    accept: (p): p is CombatStepDragPayload => p.channel === "combat-step",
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
      }),
  })}
>
  {#if dropSide}
    <span class={["coi-drop-bar", dropSide === "before" ? "is-l" : "is-r"]} aria-hidden="true"></span>
  {/if}

  <div class="coi-top">
    {#if cue.pressNumber != null}
      <span class="font-display-num">#{cue.pressNumber}</span>
    {:else}
      <small>停手</small>
    {/if}
    {#if cue.isOffField && !cue.blockedReason}<em class="coi-off">脱手</em>{/if}
  </div>

  <button
    type="button"
    class={["coi-orb", ringClass, selected && "is-sel"]}
    title="{opLabel} {labels.actionLabel} ({(cue.pressElapsedMs / 1000).toFixed(2)}s){comboHint ? ` | 触发：${comboHint}` : ""}{cueHintText ? ` | 作用：${cueHintText}` : ""}"
    {@attach efDraggable({
      payload: () => ({
        channel: "combat-step",
        mode: "move",
        fromIndex: cue.programIndex,
        action: cue.action,
        formId,
      }),
      ghost: { kind: "orb", action: cue.action, formId },
    })}
    onclick={() => onSelect(cue.programIndex)}
  >
    {#if cue.action === "hold"}
      <Clock size={18} />
    {:else if cue.action === "pickup"}
      <Package size={18} />
    {:else}
      <EnhancedImg picture={skillPicture} alt={labels.actionLabel} class="coi-sk-img" />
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
  </button>

  <span class="ef-trunc coi-lbl">
    {cue.action === "hold" ? labels.actionLabel : `${opLabel}${labels.shortLabel || "战技"}`}
  </span>

  {#if blockedText}
    <span class="ef-trunc coi-note is-danger">{blockedText}</span>
  {:else if coverageWarnText}
    <span class="ef-trunc coi-note is-warn">{coverageWarnText}</span>
  {:else if cueHintText}
    <span class="coi-note">
      {#if statusIconUrl}
        <EnhancedImg picture={statusPicture} fallbackSrc={statusIconUrl} alt="" class="coi-note-ic" />
      {/if}
      <span class="ef-trunc">{cueHintText}</span>
    </span>
  {/if}
</div>

<style>
  .coi-cell { position: relative; display: flex; width: 4.5rem; flex-shrink: 0; flex-direction: column; align-items: center; text-align: center; user-select: none; }
  @media (min-width: 640px) { .coi-cell { width: 5rem; } }
  .coi-drop-bar { position: absolute; top: 0.5rem; bottom: 0.5rem; z-index: 4; width: 2px; border-radius: 999px; background: var(--accent-bright); }
  .coi-drop-bar.is-l { left: -4px; }
  .coi-drop-bar.is-r { right: -4px; }
  .coi-top { display: flex; height: 1rem; align-items: center; justify-content: center; gap: 3px; margin-bottom: 3px; font-size: 0.625rem; font-weight: 700; color: var(--ink-secondary); }
  .coi-top small { font-weight: 600; color: var(--ink-muted); }
  .coi-off { font-style: normal; border-radius: 2px; border: 1px solid color-mix(in srgb, #4b83bd 35%, transparent); background: color-mix(in srgb, #4b83bd 12%, transparent); padding: 0 3px; font-size: 9px; font-weight: 600; }
  .coi-orb {
    position: relative; display: flex; width: 2.75rem; height: 2.75rem; align-items: center; justify-content: center;
    border-radius: 999px; border: 2px solid #4d7bb0; background: #1c232d; color: var(--ink-secondary); cursor: grab; transition: transform 0.1s ease;
  }
  .coi-orb.is-ult { border-color: #f2ca27; background: #1e2129; }
  .coi-orb.is-combo { border-color: #34d399; background: #182428; }
  .coi-orb.is-spec { border-color: #d97736; background: #281e19; color: #fdba74; }
  .coi-orb.is-hold { border-style: dashed; border-color: var(--border-strong); background: var(--surface-subtle); }
  .coi-orb.is-blocked { border-color: var(--danger); background: #261417; }
  .coi-orb.is-warn { border-color: var(--warn); background: #261d12; }
  .coi-orb.is-sel { box-shadow: 0 0 0 2.5px var(--accent-bright); transform: scale(1.06); }
  .coi-orb :global(.coi-sk-img) { width: 1.5rem; height: 1.5rem; object-fit: contain; pointer-events: none; }
  .coi-av { position: absolute; top: -5px; left: -5px; display: inline-flex; border-radius: 999px; box-shadow: 0 0 0 1px #14171d; }
  .coi-flag { position: absolute; top: -4px; right: -4px; display: inline-flex; width: 16px; height: 16px; align-items: center; justify-content: center; border-radius: 999px; color: #fff; }
  .coi-flag.is-danger { background: var(--danger); }
  .coi-flag.is-warn { background: var(--warn); }
  .coi-lbl { width: 100%; margin-top: 4px; font-size: 0.6875rem; line-height: 1.2; font-weight: 700; color: var(--ink); }
  .coi-note { display: inline-flex; max-width: 100%; align-items: center; justify-content: center; gap: 2px; margin-top: 2px; font-size: 0.625rem; color: var(--ink-muted); }
  .coi-note :global(.coi-note-ic) { width: 10px; height: 10px; object-fit: contain; flex-shrink: 0; pointer-events: none; }
  .coi-note.is-danger { width: 100%; border-radius: 2px; background: var(--danger-bg); padding: 1px 3px; font-weight: 700; color: var(--danger); }
  .coi-note.is-warn { width: 100%; border-radius: 2px; background: var(--warn-bg); padding: 1px 3px; font-weight: 700; color: var(--warn); }
</style>
