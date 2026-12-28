<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import {
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    LEVEL_MILESTONES,
    minBreakForLevel,
  } from "#lib/domains/operators/progression";
  import LevelInput from "./LevelInput.svelte";

  let {
    title = "",
    stageLabels,
    stage,
    minStage = 0,
    level,
    minLevel = 1,
    tone = "current",
    showMilestones = true,
    inline = false,
    ariaLabelPrefix,
    onchange,
  }: {
    title?: string;
    stageLabels: readonly string[];
    stage: number;
    minStage?: number;
    level: number;
    minLevel?: number;
    tone?: "current" | "target";
    showMilestones?: boolean;
    inline?: boolean;
    ariaLabelPrefix: string;
    onchange: (nextStage: number, nextLevel: number) => void;
  } = $props();

  function selectStage(s: number) {
    const nextLv =
      tone === "current" && s === 0 && stage > 0
        ? Math.max(minLevel, 1)
        : clamp(level, Math.max(minLevel, ELITE_MIN_LEVEL[s]), ELITE_MAX_LEVEL[s]);
    onchange(s, nextLv);
  }

  function selectLevel(lv: number) {
    const clamped = clamp(lv, minLevel, 90);
    const nextStage =
      clamped > ELITE_MAX_LEVEL[stage] || clamped < ELITE_MIN_LEVEL[stage]
        ? Math.max(minStage, minBreakForLevel(clamped))
        : Math.max(minStage, stage);
    onchange(nextStage, clamped);
  }
</script>

{#if !showMilestones}
  <div class={inline ? "sl-inline" : "sl-row"}>
    <div class="sl-group">
      {#each stageLabels as label, s (label)}
        <button
          type="button"
          class={["sl-pill", inline && "is-inline", stage === s && "is-active", stage === s && tone === "target" && "is-target"]}
          disabled={s < minStage}
          onclick={() => selectStage(s)}
        >
          {label}
        </button>
      {/each}
    </div>
    <LevelInput
      value={level}
      min={minLevel}
      max={90}
      compact={inline}
      surface="subtle"
      ariaLabel="{ariaLabelPrefix}等级"
      onchange={selectLevel}
    />
  </div>
{:else}
  <div class="sl-card">
    <div class="sl-row">
      <span class="sl-title">{title}</span>
      <div class="sl-group sl-group--surface">
        {#each stageLabels as label, s (label)}
          <button
            type="button"
            class={["sl-pill", stage === s && "is-active", stage === s && tone === "target" && "is-target"]}
            disabled={s < minStage}
            onclick={() => selectStage(s)}
          >
            {label}
          </button>
        {/each}
      </div>
    </div>
    <div class="sl-row sl-row--wrap">
      <LevelInput
        value={level}
        min={minLevel}
        max={90}
        surface="raised"
        ariaLabel="{ariaLabelPrefix}等级"
        onchange={selectLevel}
      />
      <div class="sl-group sl-group--surface no-scrollbar">
        {#each LEVEL_MILESTONES as lv (lv)}
          <button
            type="button"
            class={["sl-pill sl-pill--num", level === lv && "is-active", level === lv && tone === "target" && "is-target"]}
            disabled={lv < minLevel}
            onclick={() => selectLevel(lv)}
          >
            {lv}
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .sl-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.625rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
  }
  .sl-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
  }
  .sl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    font-size: 0.75rem;
  }
  .sl-row--wrap {
    flex-wrap: wrap;
  }
  .sl-title {
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .sl-group {
    display: inline-flex;
    align-items: center;
    height: 1.75rem;
    max-width: 100%;
    overflow-x: auto;
    padding: 2px;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
  }
  .sl-group--surface {
    background: var(--surface);
  }
  .sl-pill {
    height: 100%;
    padding: 0 0.45rem;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.6875rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .sl-pill.is-inline {
    padding: 0 0.375rem;
  }
  .sl-pill--num {
    min-width: 1.6rem;
    padding: 0 0.25rem;
  }
  .sl-pill:hover:not(:disabled) {
    color: var(--ink);
  }
  .sl-pill.is-active {
    background: var(--ink);
    color: var(--surface);
  }
  .sl-pill.is-target {
    background: var(--accent-bright);
    color: var(--accent-ink);
  }
  .sl-pill:disabled {
    opacity: 0.25;
    cursor: not-allowed;
  }
</style>
