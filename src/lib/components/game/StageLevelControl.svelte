<script lang="ts">
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    LEVEL_MILESTONES,
    minBreakForLevel,
  } from "#lib/domains/operators/progression";
  import { viewport } from "#lib/stores/viewport.svelte";
  import { clamp } from "#lib/utils/math";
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
    fullWidth = false,
    warning = false,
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
    fullWidth?: boolean | "mobile";
    warning?: boolean;
    ariaLabelPrefix: string;
    onchange: (nextStage: number, nextLevel: number) => void;
  } = $props();

  const segTone = $derived<"default" | "accent">(
    tone === "target" ? "accent" : "default",
  );
  const isFullWidth = $derived(
    fullWidth === true || (fullWidth === "mobile" && viewport.isMobile),
  );
  const stageOptions = $derived(
    stageLabels.map((label, s) => ({
      value: s,
      label,
      disabled: s < minStage,
    })),
  );
  const milestoneOptions = $derived(
    LEVEL_MILESTONES.map((lv) => ({
      value: lv,
      label: String(lv),
      disabled: lv < minLevel,
    })),
  );
  const activeMilestone = $derived<number | null>(
    (LEVEL_MILESTONES as readonly number[]).includes(level) ? level : null,
  );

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
  <div class={[inline ? "sl-inline" : "sl-row", isFullWidth && "is-full"]}>
    <div class={["sl-seg", isFullWidth && "is-full"]}>
      <SegmentedControl
        value={stage}
        options={stageOptions}
        size="sm"
        tone={segTone}
        fullWidth={isFullWidth}
        ariaLabel="{ariaLabelPrefix}阶段"
        onchange={selectStage}
      />
    </div>
    <LevelInput
      value={level}
      min={minLevel}
      max={90}
      compact={inline}
      {warning}
      surface="subtle"
      ariaLabel="{ariaLabelPrefix}等级"
      onchange={selectLevel}
    />
  </div>
{:else}
  <div class="sl-card">
    <div class="sl-row">
      <span class="sl-title">{title}</span>
      <SegmentedControl
        value={stage}
        options={stageOptions}
        size="sm"
        tone={segTone}
        ariaLabel="{ariaLabelPrefix}阶段"
        onchange={selectStage}
      />
    </div>
    <div class="sl-row sl-row--wrap">
      <LevelInput
        value={level}
        min={minLevel}
        max={90}
        {warning}
        surface="raised"
        ariaLabel="{ariaLabelPrefix}等级"
        onchange={selectLevel}
      />
      <SegmentedControl
        value={activeMilestone}
        options={milestoneOptions}
        size="sm"
        tone={segTone}
        ariaLabel="{ariaLabelPrefix}常用等级"
        onchange={selectLevel}
      />
    </div>
  </div>
{/if}

<style>
  .sl-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.625rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
  }
  .sl-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    min-width: 0;
  }
  .sl-inline.is-full {
    display: flex;
    flex: 1 1 100%;
    width: 100%;
  }
  .sl-seg {
    display: inline-flex;
    min-width: 0;
  }
  .sl-seg.is-full {
    flex: 1;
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
</style>
