<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type {
    CueInstructionReport,
    CueWaitReport,
  } from "#lib/domains/combat/api.gen";
  import {
    formatCueWaitDetail,
    formatCueWaitPill,
  } from "#lib/i18n/combat-reports";

  let {
    wait,
    targetCue,
    squadOperatorIds,
    cueByProgramIdx,
    hasStanceRail = false,
  }: {
    wait: CueWaitReport;
    targetCue: CueInstructionReport;
    squadOperatorIds: readonly string[];
    cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>;
    hasStanceRail?: boolean;
  } = $props();

  let open = $state(false);

  const context = $derived({ targetCue, squadOperatorIds, cueByProgramIdx });
  const pill = $derived(formatCueWaitPill(wait, context));
  const detail = $derived(formatCueWaitDetail(wait, context));
</script>

<Tooltip.Provider>
  <Tooltip.Root bind:open delayDuration={140} disableCloseOnTriggerClick>
    <Tooltip.Trigger
      type="button"
      class={["cgp-root", pill.isCausal && "is-causal", hasStanceRail && "has-rail"]}
      aria-label="前置等待 {pill.top} {pill.bottom}，{detail.reasonLine}"
      onclick={() => (open = !open)}
    >
      <span class="cgp-top">{pill.top}</span>
      <span class="cgp-line" aria-hidden="true"></span>
      <small class="font-display-num">{pill.bottom}</small>
    </Tooltip.Trigger>
    <Tooltip.Portal>
      <Tooltip.Content side="top" sideOffset={6} collisionPadding={10} class="ef-tooltip-content">
        <div class="cgp-tip">
          <div class="cgp-tip-head">
            <strong>前置等待详情</strong>
            <span class="font-display-num tabular-nums cgp-tip-clock">{detail.timingLine}</span>
          </div>
          <p class="cgp-tip-reason">{detail.reasonLine}</p>
          <div class="cgp-tip-meta">
            <span>{detail.controllerLine}</span>
            <span>期间动作：{detail.attackLine}</span>
          </div>
        </div>
      </Tooltip.Content>
    </Tooltip.Portal>
  </Tooltip.Root>
</Tooltip.Provider>

<style>
  :global(.cgp-root) {
    display: flex;
    flex-direction: column;
    align-items: center;
    border: 0;
    border-radius: 4px;
    background: transparent;
    padding: 1.2rem 3px 3px;
    font-family: inherit;
    cursor: help;
    user-select: none;
  }
  :global(.cgp-root:hover) .cgp-top,
  :global(.cgp-root:focus-visible) .cgp-top {
    border-color: var(--accent);
    color: var(--ink);
  }
  :global(.cgp-root:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  :global(.cgp-root.has-rail) {
    border-bottom: 2px solid var(--accent);
    border-bottom-left-radius: 0;
    border-bottom-right-radius: 0;
  }
  .cgp-top {
    border-radius: 3px;
    border: 1px dashed color-mix(in srgb, var(--border-strong) 85%, transparent);
    background: color-mix(in srgb, var(--surface-subtle) 80%, transparent);
    padding: 1px 5px;
    font-size: 9.5px;
    font-weight: 700;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  :global(.cgp-root.is-causal) .cgp-top {
    border-style: solid;
    border-color: color-mix(in srgb, var(--accent) 60%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 42%, var(--surface));
    color: var(--ink);
  }
  .cgp-line {
    width: 2.1rem;
    border-top: 1px dashed var(--border-strong);
    margin: 4px 0 3px;
  }
  :global(.cgp-root.is-causal) .cgp-line {
    border-top-color: color-mix(in srgb, var(--accent) 70%, var(--border-strong));
  }
  :global(.cgp-root) small {
    font-size: 0.625rem;
    font-weight: 600;
    word-spacing: 0.15em;
    color: var(--ink-muted);
    white-space: nowrap;
  }
  :global(.cgp-root.is-causal) small {
    color: var(--ink-secondary);
  }
  .cgp-tip {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .cgp-tip-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.375rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.25rem;
  }
  .cgp-tip-head strong {
    font-size: 0.75rem;
    color: var(--ink);
  }
  .cgp-tip-clock {
    font-size: 0.6875rem;
    font-weight: 700;
    color: var(--accent-text);
  }
  .cgp-tip-reason {
    margin: 0;
    font-size: 0.72rem;
    font-weight: 600;
    line-height: 1.45;
    color: var(--ink);
  }
  .cgp-tip-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
</style>
