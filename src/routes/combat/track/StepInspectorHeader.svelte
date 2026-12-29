<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    ArrowLeft,
    ArrowLeftRight,
    ArrowRight,
    ChevronLeft,
    ChevronRight,
    CopyPlus,
    Package,
    Trash2,
    X,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SelectMenu, { type SelectOption } from "#lib/components/ui/SelectMenu.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
  import SkillIconRing from "../SkillIconRing.svelte";
  import type {
    CueConditionKind,
    CueInstructionReport,
    ProgramInstruction,
  } from "#lib/domains/combat/api.gen";
  import { resolveCueSkillIcon } from "#lib/domains/combat/catalog";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatCueActionLabel } from "#lib/i18n/combat-action-keys";
  import {
    formatCoverageWarning,
    formatMoveBlockReason,
  } from "#lib/i18n/combat-audit";
  import {
    ACTION_KIND_SHORT_LABELS,
    COMBAT_TRACK_LABELS,
    CUE_CONDITION_LABELS,
    SECTION_KIND_LABELS,
  } from "#lib/i18n/combat-core";
  import { formatOrbTopTag } from "#lib/i18n/combat-timeline";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { clampInt } from "#lib/utils/math";
  import { useCombatUi } from "../context";
  import {
    CUE_OPTION_DESCRIPTIONS,
    HOLD_OPTIONS,
  } from "./step-inspector-helpers";

  let {
    cue,
    instruction,
    totalCues,
    isEditLocked,
    inSheet = false,
  }: {
    cue: CueInstructionReport;
    instruction?: ProgramInstruction;
    totalCues: number;
    isEditLocked: boolean;
    inSheet?: boolean;
  } = $props();

  const ui = useCombatUi();

  const cueOperatorLabel = $derived(resolveOperatorName(cue.operatorId));
  const skillPicture = $derived(
    getSkillPicture(
      resolveCueSkillIcon(
        cue.operatorId,
        cue.action,
        cue.formId || undefined,
        cue.iconKind,
      ),
    ),
  );
  const cueActionLabels = $derived(
    formatCueActionLabel(cue.operatorId, cue.action, cue.actionKey, cue.variantKey),
  );
  const topModeTag = $derived(formatOrbTopTag(cue));
  const holdSeconds = $derived((instruction?.holdMs ?? 1500) / 1000);

  const cueOptions = $derived.by((): SelectOption<CueConditionKind>[] => {
    const kinds: CueConditionKind[] = [
      "on_ready",
      "after_final_strike",
      "at_inflict_stacks",
      "at_break_stacks",
    ];
    if (instruction?.action === "plunge" || instruction?.cue === "inside_field") {
      kinds.push("inside_field");
    }
    if (combatStore.isCustom || ui.showPalette || instruction?.cue === "immediate") {
      kinds.push("immediate");
    }
    return kinds.map((value) => ({
      value,
      label: CUE_CONDITION_LABELS[value],
      description: CUE_OPTION_DESCRIPTIONS[value],
    }));
  });

  function patchStep(patch: Partial<ProgramInstruction>) {
    if (isEditLocked) return;
    combatStore.editCustomProgram({
      type: "patch",
      programIndex: cue.programIndex,
      patch,
    });
  }
</script>

<header class="csi-head">
  <div class="csi-head-l">
    <div class="csi-nav-pair">
      <button
        type="button"
        disabled={cue.programIndex <= 0}
        aria-label="检视上一步"
        onclick={() => (ui.selectedStepIndex = Math.max(0, cue.programIndex - 1))}
      >
        <ChevronLeft size={14} />
      </button>
      <button
        type="button"
        disabled={cue.programIndex >= totalCues - 1}
        aria-label="检视下一步"
        onclick={() => (ui.selectedStepIndex = Math.min(totalCues - 1, cue.programIndex + 1))}
      >
        <ChevronRight size={14} />
      </button>
    </div>

    <span class="ef-badge ef-badge--solid-accent csi-step-num font-display-num">
      {cue.pressNumber != null ? `#${cue.pressNumber}` : ACTION_KIND_SHORT_LABELS[cue.action]}
    </span>

    {#if cue.action !== "hold"}
      <button type="button" class="csi-op-btn" onclick={() => ui.openInspector(cue.slot)}>
        <OperatorAvatar name={cue.operatorId} size="sm" />
        {#if cue.action === "switch_controller"}
          <SkillIconRing accentColor="var(--csi-accent, var(--accent))">
            <ArrowLeftRight size={12} />
          </SkillIconRing>
        {:else if cue.action === "pickup"}
          <SkillIconRing accentColor="var(--csi-accent, var(--accent))">
            <Package size={12} />
          </SkillIconRing>
        {:else}
          <SkillIconRing accentColor="var(--csi-accent, var(--accent))" picture={skillPicture} />
        {/if}
        <span class="csi-title">{cueOperatorLabel} {cueActionLabels.actionLabel}</span>
      </button>
    {:else}
      <span class="csi-title">{cueActionLabels.actionLabel}</span>
    {/if}

    <div class="csi-head-tags">
      <span class="ef-badge">{SECTION_KIND_LABELS[cue.section]}</span>
      {#if topModeTag}
        <span class={["ef-badge", topModeTag.tone === "charge" ? "ef-badge--auto" : "ef-badge--accent"]}>
          {topModeTag.tone === "off" ? "脱手并发" : topModeTag.text}
        </span>
      {/if}
      {#if !cue.blockedReason && cue.grantsLink}
        <span class="ef-badge ef-badge--ok">赋连击</span>
      {/if}
      {#if !cue.blockedReason && cue.consumedLinkStacks > 0}
        <span class="ef-badge ef-badge--accent">吃连击×{cue.consumedLinkStacks}</span>
      {/if}
    </div>
  </div>

  <div class="csi-head-r">
    {#if instruction}
      <div class={["csi-timing-ctl", isEditLocked && "is-locked"]}>
        <span class="csi-timing-lbl">
          {instruction.action === "hold" ? COMBAT_TRACK_LABELS.waitType : "施放时机"}
        </span>
        {#if instruction.action === "hold"}
          <SelectMenu
            value={instruction.holdKind ?? "custom_duration"}
            options={HOLD_OPTIONS}
            ariaLabel={COMBAT_TRACK_LABELS.waitType}
            surface="subtle"
            onchange={(holdKind) => {
              patchStep(
                holdKind === "custom_duration"
                  ? { holdKind, holdMs: instruction.holdMs ?? 1500 }
                  : { holdKind },
              );
            }}
          />
          {#if (instruction.holdKind ?? "custom_duration") === "custom_duration"}
            <UnitNumberInput
              value={holdSeconds}
              min={0.1}
              max={20}
              step={0.1}
              suffix="秒"
              disabled={isEditLocked}
              displayNum
              commitMode="blur"
              ariaLabel={COMBAT_TRACK_LABELS.waitSeconds}
              inputClass="csi-num-in"
              onchange={(sec) => {
                const curMs = instruction.holdMs ?? 1500;
                const clampedMs = clampInt(sec * 1000, 100, 20_000, curMs);
                if (clampedMs !== curMs) patchStep({ holdMs: clampedMs });
              }}
            />
          {/if}
        {:else}
          <SelectMenu
            value={instruction.cue}
            options={cueOptions}
            ariaLabel="施放时机"
            surface="subtle"
            onchange={(nextCue) => {
              const nextValue =
                nextCue === "after_final_strike"
                  ? clampInt(instruction.cueValue || 1, 1, 3, 1)
                  : nextCue === "at_inflict_stacks" || nextCue === "at_break_stacks"
                    ? clampInt(instruction.cueValue || 4, 1, 4, 4)
                    : 0;
              patchStep({ cue: nextCue, cueValue: nextValue });
            }}
          />
          {#if instruction.cue === "after_final_strike"}
            <UnitNumberInput
              value={instruction.cueValue || 1}
              min={1}
              max={3}
              integer
              suffix="次重击"
              disabled={isEditLocked}
              displayNum
              commitMode="immediate"
              ariaLabel="所需重击次数"
              inputClass="csi-num-in"
              onchange={(cueValue) => patchStep({ cueValue })}
            />
          {:else if instruction.cue === "at_inflict_stacks" || instruction.cue === "at_break_stacks"}
            <UnitNumberInput
              value={instruction.cueValue || 4}
              min={1}
              max={4}
              integer
              suffix="层"
              disabled={isEditLocked}
              displayNum
              commitMode="immediate"
              ariaLabel="目标层数"
              inputClass="csi-num-in"
              onchange={(cueValue) => patchStep({ cueValue })}
            />
          {/if}
        {/if}
      </div>
      <span class="ef-vdiv" aria-hidden="true"></span>
    {/if}

    <div class="csi-actions">
      <button
        type="button"
        class="ef-btn ef-btn--sm ef-btn--icon"
        disabled={isEditLocked || cue.programIndex <= 0}
        aria-label="前移一位"
        title="前移一位"
        onclick={() => {
          const n = combatStore.editCustomProgram({
            type: "move",
            programIndex: cue.programIndex,
            delta: -1,
          });
          if (n != null) ui.selectedStepIndex = n;
        }}
      >
        <ArrowLeft size={13} />
      </button>
      <button
        type="button"
        class="ef-btn ef-btn--sm ef-btn--icon"
        disabled={isEditLocked || cue.programIndex >= totalCues - 1}
        aria-label="后移一位"
        title="后移一位"
        onclick={() => {
          const n = combatStore.editCustomProgram({
            type: "move",
            programIndex: cue.programIndex,
            delta: 1,
          });
          if (n != null) ui.selectedStepIndex = n;
        }}
      >
        <ArrowRight size={13} />
      </button>
      <button
        type="button"
        class="ef-btn ef-btn--sm ef-btn--icon"
        disabled={isEditLocked}
        aria-label="复制此步"
        title="复制此步"
        onclick={() => {
          const n = combatStore.editCustomProgram({
            type: "duplicate",
            programIndex: cue.programIndex,
          });
          if (n != null) ui.selectedStepIndex = n;
        }}
      >
        <CopyPlus size={13} />
      </button>
      <button
        type="button"
        class="ef-btn ef-btn--sm ef-btn--icon csi-del"
        disabled={isEditLocked}
        aria-label="删除此步"
        title="删除此步"
        onclick={() => {
          ui.selectedStepIndex = combatStore.editCustomProgram({
            type: "delete",
            programIndex: cue.programIndex,
            prevSelected: ui.selectedStepIndex,
          });
        }}
      >
        <Trash2 size={13} />
      </button>
      {#if !inSheet}
        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--icon"
          aria-label="关闭检视栏"
          onclick={() => (ui.selectedStepIndex = null)}
        >
          <X size={13} />
        </button>
      {/if}
    </div>
  </div>
</header>

{#if cue.blockedReason}
  <div role="alert" class="ef-banner ef-banner--danger ef-banner--center csi-alert">
    <AlertCircle size={14} />
    <span>无法施放：{formatMoveBlockReason(cue.blockedReason)}</span>
  </div>
{/if}
{#if cue.coverageWarning}
  <div role="status" class="ef-banner ef-banner--warn ef-banner--center csi-alert">
    <AlertTriangle size={14} />
    <span>
      {cue.coverageWarning.kind === "tight_slack" ? "余量偏紧：" : "增益中断："}
      {formatCoverageWarning(cue.coverageWarning, cue.operatorId)}
    </span>
  </div>
{/if}

<style>
  .csi-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.55rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.6rem;
  }
  .csi-head-l,
  .csi-head-r {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .csi-nav-pair {
    display: inline-flex;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    overflow: hidden;
  }
  .csi-nav-pair button {
    display: inline-flex;
    width: 1.75rem;
    height: 1.75rem;
    align-items: center;
    justify-content: center;
    border: 0;
    background: transparent;
    color: var(--ink-secondary);
    cursor: pointer;
  }
  .csi-nav-pair button:hover:not(:disabled) {
    background: var(--surface-raised);
    color: var(--ink);
  }
  .csi-nav-pair button + button {
    border-left: 1px solid var(--border);
  }
  .csi-nav-pair button:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .csi-step-num {
    height: 1.5rem;
    padding: 0 0.45rem;
    font-size: 0.85rem;
    font-weight: 800;
    letter-spacing: 0.01em;
  }
  .csi-op-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    padding: 2px 5px 2px 2px;
    color: var(--ink);
    cursor: pointer;
    transition: background-color var(--motion-fast) ease;
  }
  .csi-op-btn:hover {
    background: var(--surface-subtle);
  }
  .csi-title {
    font-size: 0.95rem;
    font-weight: 800;
    color: var(--ink);
    letter-spacing: -0.01em;
  }
  .csi-head-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }
  .csi-timing-ctl {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .csi-timing-ctl.is-locked {
    opacity: 0.55;
    pointer-events: none;
  }
  .csi-timing-lbl {
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .csi-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
  }
  .csi-del {
    color: var(--danger);
  }
  :global(.csi-num-in) {
    width: 2.25rem;
    font-size: 0.8rem;
    font-weight: 700;
  }
  .csi-alert {
    font-weight: 600;
  }
</style>
