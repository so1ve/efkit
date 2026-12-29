<script lang="ts">
  import { Link2, Sparkles } from "@lucide/svelte";
  import CollapsibleSection from "#lib/components/ui/CollapsibleSection.svelte";
  import type { AtlasCatalog } from "#lib/domains/atlas";
  import type {
    CueInstructionReport,
    TierSolutionReport,
  } from "#lib/domains/combat/api.gen";
  import {
    getCombatOperator,
    resolveInterpolatedTriggerHint,
  } from "#lib/domains/combat/catalog";
  import {
    computeCueBuffCoverage,
    getCuePlayerOps,
    resolveBuffRemainingCombatMs,
  } from "#lib/domains/combat/report-metrics";
  import {
    formatBadgeLabel,
    formatBadgeValue,
    formatBuffKey,
  } from "#lib/i18n/combat-buff-keys";
  import { ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { formatHitKey } from "#lib/i18n/combat-hit-keys";
  import {
    formatBuffCoverageGroupLabels,
    formatDefenseEvent,
    formatEnemyBadge,
    formatInspectorHandsOnGuide,
    formatInspectorPreLinkage,
    formatSecondarySummary,
    resolveStepSkillOverview,
  } from "#lib/i18n/combat-timeline";
  import { formatWan } from "#lib/utils/format";
  import StepDamageBreakdown from "./StepDamageBreakdown.svelte";
  import {
    enemyBadgeToneColor,
    formatSlackDuration,
  } from "./step-inspector-helpers";

  let {
    cue,
    solution,
    squadOperatorIds,
    cueByProgramIdx,
    atlasCatalog,
  }: {
    cue: CueInstructionReport;
    solution: TierSolutionReport;
    squadOperatorIds: readonly string[];
    cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>;
    atlasCatalog: AtlasCatalog | null;
  } = $props();

  let skillDescOpen = $state(false);
  let breakdownOpen = $state(false);

  const playerOps = $derived(getCuePlayerOps(cue));
  const hasGuardGuide = $derived(
    playerOps.some((op) => op.kind === "guard_counter_window"),
  );
  const defenseChips = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const event of cue.defenseEvents ?? []) {
      if (hasGuardGuide && event.kind === "guarded") continue;
      const label = formatDefenseEvent(event);
      counts.set(label, (counts.get(label) ?? 0) + 1);
    }
    return Array.from(counts, ([label, count]) =>
      count > 1 ? `${label} ×${count}` : label,
    );
  });
  const activeStance = $derived.by(() => {
    const badge = solution.panels.find((p) => p.operatorId === cue.operatorId)?.stanceBadge;
    return badge ? ROLE_BADGE_LABELS[badge] : null;
  });
  const skillOverview = $derived(
    resolveStepSkillOverview(atlasCatalog?.operators[cue.operatorId], cue, activeStance),
  );
  const preLinkageText = $derived(
    formatInspectorPreLinkage(cue, {
      targetCue: cue,
      squadOperatorIds,
      cueByProgramIdx,
    }),
  );
  const handsOnGuideText = $derived(
    formatInspectorHandsOnGuide(cue, squadOperatorIds),
  );
  const showHandsOnGuide = $derived(
    cue.action === "hold" ||
      cue.action === "plunge" ||
      cue.action === "pickup" ||
      cue.action === "switch_controller" ||
      playerOps.length > 0 ||
      Boolean(cue.chargeUlt) ||
      cue.grantsLink ||
      cue.consumedLinkStacks > 0,
  );
  const triggerRuleText = $derived.by(() => {
    if (cue.action === "combo") {
      return resolveInterpolatedTriggerHint(getCombatOperator(cue.operatorId), undefined, activeStance);
    }
    if (cue.action === "ultimate" && cue.formId === "ult_p2") return "二段终结技窗口解锁后施放";
    if (cue.action === "plunge") return "场内水阵或领域激活期间施放";
    return null;
  });
  const grantedBuffCoverage = $derived(
    computeCueBuffCoverage(cue, solution.cues, solution.multiLane.buffSpans),
  );
  const hasGrantedBuffCoverage = $derived(
    Boolean(grantedBuffCoverage && grantedBuffCoverage.groups.length > 0),
  );
  const hasOperatorState = $derived(
    (cue.hudBadges?.length ?? 0) > 0 || defenseChips.length > 0,
  );
  const hasTargetState = $derived(
    cue.enemyBadges.length > 0 || Boolean(cue.secondarySummary),
  );
  const hasCoveredBuffs = $derived(cue.coveredBuffs.length > 0);
  const hasRightStateColumn = $derived(
    hasGrantedBuffCoverage || hasOperatorState || hasTargetState || hasCoveredBuffs,
  );
  const hasBreakdowns = $derived(
    Boolean(cue.primaryBreakdown || cue.reactionBreakdown),
  );
  const breakdownSummary = $derived.by(() => {
    const parts: string[] = [];
    if (cue.primaryBreakdown) {
      parts.push(
        `${formatHitKey(cue.primaryBreakdown.hitKey, cue.operatorId)} ${formatWan(cue.primaryBreakdown.expectedDamage)}`,
      );
    }
    if (cue.reactionBreakdown) {
      parts.push(
        `${formatHitKey(cue.reactionBreakdown.hitKey, cue.operatorId)} ${formatWan(cue.reactionBreakdown.expectedDamage)}`,
      );
    }
    return parts.join(" / ");
  });
</script>

<div class={["csi-body", !hasRightStateColumn && "is-single"]}>
  <div class="csi-col csi-col-ops">
    <div class="csi-note-card">
      <span class="ef-badge csi-note-badge">
        <Link2 size={11} />
        <span>衔接</span>
      </span>
      <p class="csi-note-txt">{preLinkageText}</p>
    </div>

    {#if showHandsOnGuide}
      <div class="csi-note-card is-guide">
        <span class="ef-badge ef-badge--accent csi-note-badge">
          <Sparkles size={11} />
          <span>手操</span>
        </span>
        <p class="csi-note-txt">{handsOnGuideText}</p>
      </div>
    {/if}

    {#if triggerRuleText}
      <div class="csi-note-card is-trigger">
        <span class="ef-badge ef-badge--ok csi-note-badge">触发</span>
        <p class="csi-note-txt">{triggerRuleText}</p>
      </div>
    {/if}

    {#if skillOverview}
      <CollapsibleSection bind:open={skillDescOpen} title="技能说明" summary={skillOverview.name}>
        <p class="csi-skill-desc">{skillOverview.description}</p>
      </CollapsibleSection>
    {/if}
  </div>

  {#if hasRightStateColumn}
    <div class="csi-col csi-col-state">
      {#if hasGrantedBuffCoverage && grantedBuffCoverage}
        <div class="csi-group">
          <div class="csi-group-hd">
            <span class="csi-group-lbl is-accent">本步赋予增益</span>
          </div>
          <div class="csi-chips">
            {#each grantedBuffCoverage.groups as g, gIdx (`gb-${gIdx}`)}
              <span class="csi-chip is-granted tabular-nums">
                <span class="csi-chip-main">{formatBuffCoverageGroupLabels(g.keys).join(" / ")}</span>
                <span class="csi-chip-meta">{(g.durationCombatMs / 1000).toFixed(1)}s</span>
                {#if g.firstPressNumber != null && g.lastPressNumber != null}
                  <span class="csi-chip-range font-display-num">
                    覆盖 {g.firstPressNumber === g.lastPressNumber
                      ? `#${g.firstPressNumber}`
                      : `#${g.firstPressNumber}–#${g.lastPressNumber}`}
                  </span>
                {/if}
              </span>
            {/each}
          </div>
        </div>
      {/if}

      {#if hasOperatorState || hasTargetState}
        <div class="csi-state-split">
          {#if hasOperatorState}
            <div class="csi-group">
              <div class="csi-group-hd">
                <span class="csi-group-lbl is-auto">干员状态</span>
              </div>
              <div class="csi-chips">
                {#each cue.hudBadges ?? [] as badge, i (i)}
                  <span class="csi-chip is-op-state tabular-nums">
                    <span class="csi-chip-main">{formatBadgeLabel(badge.badgeKey)}</span>
                    <b class="csi-chip-val font-display-num">{formatBadgeValue(badge)}</b>
                  </span>
                {/each}
                {#each defenseChips as chip (chip)}
                  <span class="csi-chip is-op-state tabular-nums">{chip}</span>
                {/each}
              </div>
            </div>
          {/if}

          {#if hasTargetState}
            <div class="csi-group">
              <div class="csi-group-hd">
                <span class="csi-group-lbl is-warn">目标状态</span>
              </div>
              <div class="csi-chips">
                {#each cue.enemyBadges as b, bIdx (`eb-${bIdx}`)}
                  {const tone = $derived(enemyBadgeToneColor(b))}
                  <span class="csi-chip is-enemy tabular-nums" style:--chip-tone={tone}>
                    <span class="csi-dot" aria-hidden="true"></span>
                    <span>{formatEnemyBadge(b)}</span>
                  </span>
                {/each}
                {#if cue.secondarySummary}
                  <span class="csi-chip tabular-nums">{formatSecondarySummary(cue.secondarySummary)}</span>
                {/if}
              </div>
            </div>
          {/if}
        </div>
      {/if}

      {#if hasCoveredBuffs}
        <div class="csi-group">
          <div class="csi-group-hd">
            <span class="csi-group-lbl">生效增益</span>
            <span class="ef-badge font-display-num">{cue.coveredBuffs.length}</span>
            {#if cue.slackMs != null && cue.slackMs > 0}
              <span class="ef-badge ef-badge--ok tabular-nums">
                覆盖余量 {formatSlackDuration(cue.slackMs)}
              </span>
            {/if}
          </div>
          <div class="csi-chips">
            {#each cue.coveredBuffs as bf, bfIdx (`cb-${bfIdx}`)}
              {const remainMs = $derived(resolveBuffRemainingCombatMs(bf, cue, solution.multiLane.buffSpans))}
              <span class="csi-chip is-buff tabular-nums">
                <span class="csi-chip-main">{formatBuffKey(bf)}</span>
                {#if remainMs != null}
                  <span class="csi-chip-meta">剩 {(remainMs / 1000).toFixed(1)}s</span>
                {/if}
              </span>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if hasBreakdowns}
  <div class="csi-bd-wrap">
    <CollapsibleSection bind:open={breakdownOpen} title="单次命中乘区" summary={breakdownSummary}>
      <div class="csi-bd-list">
        {#if cue.primaryBreakdown}
          <StepDamageBreakdown breakdown={cue.primaryBreakdown} operatorId={cue.operatorId} tag="直伤峰值" />
        {/if}
        {#if cue.reactionBreakdown}
          <StepDamageBreakdown breakdown={cue.reactionBreakdown} operatorId={cue.operatorId} tag="反应峰值" />
        {/if}
      </div>
    </CollapsibleSection>
  </div>
{/if}

<style>
  .csi-body {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }
  @media (min-width: 1024px) {
    .csi-body:not(.is-single) {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
      align-items: start;
    }
  }
  .csi-col {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    min-width: 0;
  }
  .csi-note-card {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--surface-raised);
    padding: 0.45rem 0.6rem;
  }
  .csi-note-card.is-guide {
    border-color: color-mix(in srgb, var(--accent) 42%, var(--border-subtle));
    background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface-raised));
  }
  .csi-note-card.is-trigger {
    border-color: color-mix(in srgb, var(--ok) 35%, var(--border-subtle));
    background: color-mix(in srgb, var(--ok-bg) 45%, var(--surface-raised));
  }
  .csi-note-badge {
    flex-shrink: 0;
    font-weight: 700;
  }
  .csi-note-txt {
    margin: 0;
    font-size: 0.78rem;
    line-height: 1.5;
    color: var(--ink);
  }
  .csi-skill-desc {
    margin: 0;
    padding-top: 0.5rem;
    font-size: 0.75rem;
    line-height: 1.6;
    color: var(--ink-secondary);
    white-space: pre-line;
  }
  .csi-col-state {
    gap: 0.65rem;
  }
  .csi-state-split {
    display: flex;
    flex-wrap: wrap;
    gap: 0.65rem 1.25rem;
  }
  .csi-group {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }
  .csi-group-hd {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .csi-group-lbl {
    font-size: 0.6875rem;
    font-weight: 700;
    color: var(--ink-muted);
  }
  .csi-group-lbl.is-accent {
    color: var(--accent-text);
  }
  .csi-group-lbl.is-auto {
    color: var(--auto);
  }
  .csi-group-lbl.is-warn {
    color: var(--warn);
  }
  .csi-chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .csi-chip {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    max-width: 100%;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    padding: 3px 8px;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .csi-chip.is-op-state {
    border-color: var(--auto-border);
    background: var(--auto-bg);
  }
  .csi-chip.is-op-state .csi-chip-val {
    color: var(--auto);
    font-weight: 800;
  }
  .csi-chip.is-enemy {
    border-color: color-mix(in srgb, var(--chip-tone, var(--warn)) 45%, transparent);
    background: color-mix(in srgb, var(--chip-tone, var(--warn)) 13%, var(--surface-subtle));
  }
  .csi-dot {
    width: 6px;
    height: 6px;
    flex-shrink: 0;
    border-radius: 999px;
    background: var(--chip-tone, var(--warn));
  }
  .csi-chip.is-buff {
    border-color: color-mix(in srgb, var(--accent) 32%, var(--border-subtle));
    background: color-mix(in srgb, var(--accent-bg) 52%, var(--surface-subtle));
  }
  .csi-chip.is-granted {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 70%, var(--surface-raised));
  }
  .csi-chip-meta {
    font-size: 0.656rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .csi-chip-range {
    border-radius: var(--radius-xs);
    background: var(--accent);
    padding: 0 5px;
    font-size: 0.6875rem;
    font-weight: 800;
    color: var(--accent-ink);
  }
  .csi-bd-wrap {
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.55rem;
  }
  .csi-bd-list {
    padding-top: 0.5rem;
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.5rem;
  }
  @media (min-width: 1024px) {
    .csi-bd-list {
      grid-template-columns: repeat(auto-fit, minmax(22rem, 1fr));
    }
  }
</style>
