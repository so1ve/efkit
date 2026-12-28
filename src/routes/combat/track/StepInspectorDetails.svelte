<script lang="ts">
  import {
    BookOpen,
    Calculator,
    ChevronDown,
    Link2,
    Sparkles,
  } from "@lucide/svelte";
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
</script>

<div class={["csi-body", !hasRightStateColumn && "is-single"]}>
  <div class="csi-col csi-col-ops">
    <div class="csi-note-card">
      <span class="csi-note-badge">
        <Link2 size={11} />
        <span>衔接</span>
      </span>
      <p class="csi-note-txt">{preLinkageText}</p>
    </div>

    {#if showHandsOnGuide}
      <div class="csi-note-card is-guide">
        <span class="csi-note-badge is-accent">
          <Sparkles size={11} />
          <span>手操</span>
        </span>
        <p class="csi-note-txt">{handsOnGuideText}</p>
      </div>
    {/if}

    {#if triggerRuleText}
      <div class="csi-note-card is-trigger">
        <span class="csi-note-badge is-ok">触发</span>
        <p class="csi-note-txt">{triggerRuleText}</p>
      </div>
    {/if}

    {#if skillOverview}
      <div class="csi-skill-disclosure">
        <button
          type="button"
          class="csi-disc-btn"
          aria-expanded={skillDescOpen}
          onclick={() => (skillDescOpen = !skillDescOpen)}
        >
          <span class="csi-disc-l">
            <BookOpen size={13} />
            <span class="csi-disc-k">技能说明</span>
            <strong class="csi-disc-name">{skillOverview.name}</strong>
          </span>
          <span class="csi-disc-r">
            <span>{skillDescOpen ? "收起" : "查看"}</span>
            <ChevronDown size={13} class={skillDescOpen ? "csi-chev is-open" : "csi-chev"} />
          </span>
        </button>
        {#if skillDescOpen}
          <p class="csi-skill-desc">{skillOverview.description}</p>
        {/if}
      </div>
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
            <span class="csi-count-pill font-display-num">{cue.coveredBuffs.length}</span>
            {#if cue.slackMs != null && cue.slackMs > 0}
              <span class="csi-slack-pill tabular-nums">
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
    <button
      type="button"
      class="csi-bd-bar tabular-nums"
      aria-expanded={breakdownOpen}
      onclick={() => (breakdownOpen = !breakdownOpen)}
    >
      <span class="csi-bd-bar-l">
        <Calculator size={13} />
        <span class="csi-bd-lbl">单次命中乘区</span>
        {#if cue.primaryBreakdown}
          <span class="csi-bd-peak">
            {formatHitKey(cue.primaryBreakdown.hitKey, cue.operatorId)}
            <strong class="font-display-num">{formatWan(cue.primaryBreakdown.expectedDamage)}</strong>
          </span>
        {/if}
        {#if cue.reactionBreakdown}
          <span class="csi-bd-peak is-react">
            {formatHitKey(cue.reactionBreakdown.hitKey, cue.operatorId)}
            <strong class="font-display-num">{formatWan(cue.reactionBreakdown.expectedDamage)}</strong>
          </span>
        {/if}
      </span>
      <span class="csi-disc-r">
        <span>{breakdownOpen ? "收起公式" : "展开公式"}</span>
        <ChevronDown size={13} class={breakdownOpen ? "csi-chev is-open" : "csi-chev"} />
      </span>
    </button>

    {#if breakdownOpen}
      <div class="csi-bd-list">
        {#if cue.primaryBreakdown}
          <StepDamageBreakdown breakdown={cue.primaryBreakdown} operatorId={cue.operatorId} tag="直伤峰值" />
        {/if}
        {#if cue.reactionBreakdown}
          <StepDamageBreakdown breakdown={cue.reactionBreakdown} operatorId={cue.operatorId} tag="反应峰值" />
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .csi-body {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }
  @media (min-width: 900px) {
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
    border-radius: 6px;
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
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 1px 6px;
    font-size: 0.656rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .csi-note-badge.is-accent {
    border-color: color-mix(in srgb, var(--accent) 50%, transparent);
    background: var(--accent-bg);
    color: var(--accent-text);
  }
  .csi-note-badge.is-ok {
    border-color: color-mix(in srgb, var(--ok) 45%, transparent);
    background: var(--ok-bg);
    color: var(--ok);
  }
  .csi-note-txt {
    margin: 0;
    font-size: 0.78rem;
    line-height: 1.5;
    color: var(--ink);
  }
  .csi-skill-disclosure {
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--surface-raised);
    overflow: hidden;
  }
  .csi-disc-btn {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border: 0;
    background: transparent;
    padding: 0.45rem 0.6rem;
    color: var(--ink-secondary);
    cursor: pointer;
    text-align: left;
    transition: background-color 0.14s ease;
  }
  .csi-disc-btn:hover {
    background: var(--surface-subtle);
  }
  .csi-disc-l {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .csi-disc-k {
    flex-shrink: 0;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .csi-disc-name {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .csi-disc-r {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 0.2rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--accent-text);
  }
  .csi-disc-r :global(.csi-chev) {
    transition: transform 0.15s ease;
  }
  .csi-disc-r :global(.csi-chev.is-open) {
    transform: rotate(180deg);
  }
  .csi-skill-desc {
    margin: 0;
    border-top: 1px solid var(--border-subtle);
    padding: 0.5rem 0.65rem;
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
  .csi-count-pill {
    border-radius: 999px;
    background: var(--surface-subtle);
    padding: 0 6px;
    font-size: 0.6875rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .csi-slack-pill {
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--ok) 40%, transparent);
    background: var(--ok-bg);
    padding: 1px 6px;
    font-size: 0.6875rem;
    font-weight: 700;
    color: var(--ok);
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
    border-radius: 5px;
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
    border-radius: 3px;
    background: var(--accent);
    padding: 0 5px;
    font-size: 0.6875rem;
    font-weight: 800;
    color: var(--accent-ink);
  }
  .csi-bd-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.55rem;
  }
  .csi-bd-bar {
    display: flex;
    flex-wrap: wrap;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--surface-raised);
    padding: 0.42rem 0.65rem;
    color: var(--ink-secondary);
    cursor: pointer;
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .csi-bd-bar:hover {
    border-color: var(--border-strong);
    background: var(--surface-subtle);
  }
  .csi-bd-bar-l {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .csi-bd-lbl {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .csi-bd-peak {
    display: inline-flex;
    align-items: baseline;
    gap: 0.3rem;
    border-radius: 4px;
    background: var(--surface-subtle);
    padding: 1px 6px;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .csi-bd-peak strong {
    font-size: 0.8rem;
    font-weight: 800;
    color: var(--ink);
  }
  .csi-bd-peak.is-react strong {
    color: var(--warn);
  }
  .csi-bd-list {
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
