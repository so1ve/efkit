<script lang="ts">
  import { clampInt } from "#lib/utils/math";
  import {
    AlertCircle, AlertTriangle, ArrowLeft, ArrowLeftRight, ArrowRight, ChevronLeft,
    ChevronRight, CopyPlus, Package, Play, Trash2, X,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SelectMenu, { type SelectOption } from "#lib/components/ui/SelectMenu.svelte";
  import type { CueConditionKind, HoldKind, ProgramInstruction } from "#lib/domains/combat/api.gen";
  import {
    CUE_CONDITION_LABELS,
    formatSpBars,
    getCombatOperator,
    resolveCueSkillIcon,
    resolveInterpolatedTriggerHint,
    SECTION_KIND_LABELS,
  } from "#lib/domains/combat/catalog";
  import { ensureAtlasCatalog, type AtlasCatalog } from "#lib/domains/operators/atlas";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { ACTION_KIND_SHORT_LABELS, COMBAT_TRACK_LABELS, HOLD_KIND_LABELS, ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { formatBadgeLabel, formatBadgeValue, formatBuffKey, formatCueActionLabel } from "#lib/i18n/combat-keys";
  import {
    computeCueBuffCoverage,
    formatCoverageWarning,
    formatDefenseEvent,
    formatEnemyBadge,
    formatHealthShield,
    formatSecondarySummary,
    formatInspectorHandsOnGuide,
    formatInspectorPreLinkage,
    formatMoveBlockReason,
    formatOrbTopTag,
    formatSpDeltaNote,
    getCuePlayerOps,
    resolveBuffRemainingCombatMs,
    resolveStepSkillOverview,
  } from "#lib/i18n/combat-reports";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import StepDamageBreakdown from "./StepDamageBreakdown.svelte";

  const CUE_OPTION_DESCRIPTIONS: Record<CueConditionKind, string> = {
    on_ready: "自动等待技力、冷却或连携条件满足",
    after_final_strike: "等主控打出指定次数重击后再施放",
    at_inflict_stacks: "等主目标元素附着叠满指定层数",
    at_break_stacks: "等主目标破防叠满指定层数",
    inside_field: "等场上水阵或领域激活后再施放",
    immediate: "不做额外等待，未就绪时直接报受阻",
  };

  const HOLD_OPTION_DESCRIPTIONS: Record<HoldKind, string> = {
    max_stacks: "持续等待直到目标元素附着或破防叠满 4 层",
    pool_settle: "等待场上笔意录伤池结算完毕",
    custom_duration: "暂缓按技，主控持续平A 指定秒数",
  };

  const HOLD_OPTIONS: readonly SelectOption<HoldKind>[] = (
    ["max_stacks", "pool_settle", "custom_duration"] as const
  ).map((value) => ({
    value,
    label: HOLD_KIND_LABELS[value],
    description: HOLD_OPTION_DESCRIPTIONS[value],
  }));

  const ui = useCombatUi();
  const store = ui.store;

  let atlasCatalog = $state<AtlasCatalog | null>(null);
  let descExpanded = $state(false);
  let descStepIdx = -1;

  $effect(() => {
    let active = true;
    ensureAtlasCatalog()
      .then((catalog) => {
        if (active) atlasCatalog = catalog;
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });

  const solution = $derived(store.activeSolution);
  const isEditLocked = $derived(store.isCustomReplayStale);
  const totalCues = $derived(solution?.cues.length ?? 0);
  const cue = $derived(
    ui.selectedStepIndex != null && solution
      ? (solution.cues.find((c) => c.programIndex === ui.selectedStepIndex) ?? null)
      : null,
  );
  const hasGuardGuide = $derived(cue && getCuePlayerOps(cue).some((op) => op.kind === "guard_counter_window"));
  const defenseChips = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const event of cue?.defenseEvents ?? []) {
      if (hasGuardGuide && event.kind === "guarded") continue;
      const label = formatDefenseEvent(event);
      counts.set(label, (counts.get(label) ?? 0) + 1);
    }
    return Array.from(counts, ([label, count]) => count > 1 ? `${label} ×${count}` : label);
  });
  const editableProgram = $derived<readonly ProgramInstruction[]>(
    store.state.customProgram ?? store.activeAutoSolution?.program ?? [],
  );
  const instruction = $derived(
    cue
      ? (isEditLocked ? solution?.program[cue.programIndex] : editableProgram[cue.programIndex])
      : undefined,
  );
  let holdDraft = $state("");
  let isEditingHold = $state(false);
  let holdSyncedStep = -1;

  $effect(() => {
    const stepIdx = cue?.programIndex ?? -1;
    const ms = instruction?.holdMs ?? 1500;
    if (stepIdx !== holdSyncedStep) {
      holdSyncedStep = stepIdx;
      isEditingHold = false;
      holdDraft = String(ms / 1000);
      return;
    }
    if (!isEditingHold) {
      holdDraft = String(ms / 1000);
    }
  });

  const cueOperatorLabel = $derived(cue ? resolveOperatorName(cue.operatorId) : "");
  const skillPicture = $derived(
    cue
      ? getSkillPicture(
          resolveCueSkillIcon(
            cue.operatorId,
            cue.action,
            cue.formId || undefined,
            cue.iconKind,
            cue.visualTag,
          ),
        )
      : undefined,
  );

  const activeStance = $derived.by(() => {
    if (!cue || !solution) return null;
    const badge = solution.panels.find((p) => p.operatorId === cue.operatorId)?.stanceBadge;
    return badge ? ROLE_BADGE_LABELS[badge] : null;
  });
  const cueActionLabels = $derived(
    cue ? formatCueActionLabel(cue.operatorId, cue.action, cue.actionKey, cue.variantKey) : null,
  );
  const squadOperatorIds = $derived(store.resolvedSquad.map((s) => s.operatorId));
  const cueByProgramIdx = $derived.by(() => {
    const map = new Map<number, NonNullable<typeof solution>["cues"][number]>();
    if (solution) for (const c of solution.cues) map.set(c.programIndex, c);
    return map;
  });
  const topModeTag = $derived(cue ? formatOrbTopTag(cue) : null);
  const skillOverview = $derived(
    cue
      ? resolveStepSkillOverview(atlasCatalog?.operators[cue.operatorId], cue, activeStance)
      : null,
  );
  const isLongSkillDesc = $derived(
    Boolean(
      skillOverview &&
        (skillOverview.description.length > 96 || skillOverview.description.includes("\n")),
    ),
  );
  $effect(() => {
    const idx = cue?.programIndex ?? -1;
    if (idx !== descStepIdx) {
      descStepIdx = idx;
      descExpanded = false;
    }
  });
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
    if (store.isCustom || ui.showPalette || instruction?.cue === "immediate") {
      kinds.push("immediate");
    }
    return kinds.map((value) => ({
      value,
      label: CUE_CONDITION_LABELS[value],
      description: CUE_OPTION_DESCRIPTIONS[value],
    }));
  });
  const preLinkageText = $derived(
    cue
      ? formatInspectorPreLinkage(cue, {
          targetCue: cue,
          squadOperatorIds,
          cueByProgramIdx,
        })
      : "",
  );
  const handsOnGuideText = $derived(
    cue ? formatInspectorHandsOnGuide(cue, squadOperatorIds) : "",
  );
  const spDeltaText = $derived(
    cue ? formatSpDeltaNote(cue.spBefore, cue.spAfter, Boolean(cue.blockedReason)) : "",
  );

  const triggerRuleText = $derived.by(() => {
    if (!cue) return null;
    if (cue.action === "combo") {
      return resolveInterpolatedTriggerHint(getCombatOperator(cue.operatorId), undefined, activeStance);
    }
    if (cue.action === "ultimate" && cue.formId === "ult_p2") return "二段终结技窗口解锁后施放";
    if (cue.action === "plunge") return "场内水阵或领域激活期间施放";
    return null;
  });

  const grantedBuffCoverage = $derived(
    cue && solution
      ? computeCueBuffCoverage(cue, solution.cues, solution.multiLane.buffSpans)
      : null,
  );
  const hasGrantedBuffCoverage = $derived(
    Boolean(grantedBuffCoverage && grantedBuffCoverage.groups.length > 0),
  );
  const hasOperatorState = $derived(
    Boolean((cue?.hudBadges?.length ?? 0) > 0 || defenseChips.length > 0),
  );
  const hasTargetState = $derived(
    Boolean((cue?.enemyBadges.length ?? 0) > 0 || cue?.secondarySummary),
  );
  const hasCoveredBuffs = $derived(Boolean((cue?.coveredBuffs.length ?? 0) > 0));

  function commitHoldDraft() {
    isEditingHold = false;
    if (!cue || isEditLocked) return;
    const curMs = instruction?.holdMs ?? 1500;
    const parsed = Number(holdDraft);
    const clampedMs =
      Number.isFinite(parsed) && parsed > 0
        ? clampInt(parsed * 1000, 100, 20_000, curMs)
        : curMs;
    holdDraft = String(clampedMs / 1000);
    if (clampedMs !== curMs) store.patchInstruction(cue.programIndex, { holdMs: clampedMs });
  }
</script>

{#if cue && solution}
  <section aria-label="操作步骤详情" class={["csi-root", !ui.showStageModal && "is-docked-mob"]}>
    <div class="csi-head">
      <div class="csi-head-l">
        <div class="csi-nav-pair">
          <button type="button" disabled={cue.programIndex <= 0} aria-label="检视上一步" onclick={() => (ui.selectedStepIndex = Math.max(0, cue.programIndex - 1))}><ChevronLeft size={14} /></button>
          <button type="button" disabled={cue.programIndex >= totalCues - 1} aria-label="检视下一步" onclick={() => (ui.selectedStepIndex = Math.min(totalCues - 1, cue.programIndex + 1))}><ChevronRight size={14} /></button>
        </div>
        <span class="csi-step-num font-display-num">{cue.pressNumber != null ? `#${cue.pressNumber}` : ACTION_KIND_SHORT_LABELS[cue.action]}</span>
        {#if cue.action !== "hold"}
          <button type="button" class="csi-op-btn" onclick={() => ui.openInspector(cue.slot)}>
            <OperatorAvatar name={cue.operatorId} size="xs" />
            {#if cue.action === "switch_controller"}
              <span class="csi-act-ic is-switch" aria-hidden="true"><ArrowLeftRight size={12} /></span>
            {:else if cue.action === "pickup"}
              <span class="csi-act-ic is-spec" aria-hidden="true"><Package size={12} /></span>
            {:else}
              <EnhancedImg picture={skillPicture} alt="" class="csi-sk-ic" />
            {/if}
            <span class="csi-title">{cueOperatorLabel} {cueActionLabels?.actionLabel ?? ""}</span>
          </button>
        {:else}
          <span class="csi-title">{cueActionLabels?.actionLabel ?? ""}</span>
        {/if}
        <span class="ef-badge">{SECTION_KIND_LABELS[cue.section]}</span>
        {#if topModeTag}
          <span class={["ef-badge", topModeTag.tone === "charge" ? "ef-badge--auto" : "ef-badge--accent"]}>
            {topModeTag.tone === "off" ? "后台脱手并发" : topModeTag.text}
          </span>
        {/if}
        {#if !cue.blockedReason && cue.grantsLink}
          <span class="ef-badge ef-badge--ok">赋连击</span>
        {/if}
        {#if !cue.blockedReason && cue.consumedLinkStacks > 0}
          <span class="ef-badge ef-badge--accent">吃连击×{cue.consumedLinkStacks}</span>
        {/if}
      </div>

      <div class="csi-head-r">
        <button type="button" class="ef-btn ef-btn--sm" onclick={() => { ui.selectedStepIndex = cue.programIndex; ui.showStageModal = true; }}>
          <Play size={12} /><span>从此处播放</span>
        </button>
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={isEditLocked || cue.programIndex <= 0} aria-label="前移一位" title="前移一位" onclick={() => { const n = store.moveInstruction(cue.programIndex, -1); if (n != null) ui.selectedStepIndex = n; }}><ArrowLeft size={13} /></button>
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={isEditLocked || cue.programIndex >= totalCues - 1} aria-label="后移一位" title="后移一位" onclick={() => { const n = store.moveInstruction(cue.programIndex, 1); if (n != null) ui.selectedStepIndex = n; }}><ArrowRight size={13} /></button>
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={isEditLocked} aria-label="复制此步" title="复制此步" onclick={() => { const n = store.duplicateInstruction(cue.programIndex); if (n != null) ui.selectedStepIndex = n; }}><CopyPlus size={13} /></button>
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon csi-del" disabled={isEditLocked} aria-label="删除此步" title="删除此步" onclick={() => { ui.selectedStepIndex = store.deleteInstruction(cue.programIndex, ui.selectedStepIndex); }}><Trash2 size={13} /></button>
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭检视栏" onclick={() => (ui.selectedStepIndex = null)}><X size={13} /></button>
      </div>
    </div>

    {#if cue.blockedReason}
      <div class="csi-alert is-danger"><AlertCircle size={14} /><span>无法施放：{formatMoveBlockReason(cue.blockedReason)}</span></div>
    {/if}
    {#if cue.coverageWarning}
      <div class="csi-alert is-warn"><AlertTriangle size={14} /><span>{cue.coverageWarning.kind === "tight_slack" ? "余量偏紧：" : "增益中断："}{formatCoverageWarning(cue.coverageWarning, cue.operatorId)}</span></div>
    {/if}

    <div class="csi-guides">
      <div class="csi-guide-item">
        <em class="csi-guide-lbl">前置衔接</em>
        <span>{preLinkageText}</span>
      </div>
      <div class="csi-guide-item is-op">
        <em class="csi-guide-lbl">本步手操指引</em>
        <span>{handsOnGuideText}</span>
      </div>
    </div>

    {#if skillOverview || triggerRuleText}
      <div class="csi-skill-box">
        {#if triggerRuleText}
          <div class="csi-skill-line">
            <span class="csi-row-lbl is-ok">触发条件</span>
            <p class="csi-skill-txt">{triggerRuleText}</p>
          </div>
        {/if}
        {#if skillOverview}
          <div class="csi-skill-line">
            <span class="csi-row-lbl">技能效果</span>
            <div class="csi-skill-body">
              <div class="csi-skill-head">
                <strong>{skillOverview.name}</strong>
                {#if isLongSkillDesc}
                  <button
                    type="button"
                    class="csi-expand-btn"
                    onclick={() => (descExpanded = !descExpanded)}
                  >
                    {descExpanded ? "收起" : "展开全部"}
                  </button>
                {/if}
              </div>
              <p class={["csi-skill-txt", isLongSkillDesc && !descExpanded && "is-clamped"]}>
                {skillOverview.description}
              </p>
            </div>
          </div>
        {/if}
      </div>
    {/if}

    <div class="csi-telemetry tabular-nums">
      <div class="csi-tel-items">
        <span>操作时间 <strong class="font-display-num">{(cue.pressElapsedMs / 1000).toFixed(2)}s - {(cue.releaseElapsedMs / 1000).toFixed(2)}s</strong></span>
        <span>停表时间 <strong class="font-display-num">{(cue.pressCombatMs / 1000).toFixed(2)}s</strong>{#if cue.cinematicMs > 0} <small>(播片时停 {(cue.cinematicMs / 1000).toFixed(2)}s)</small>{/if}</span>
        <span>技力 {formatSpBars(cue.spBefore)} → <strong>{formatSpBars(cue.spAfter)}</strong>{#if spDeltaText} <small>({spDeltaText})</small>{/if}</span>
        {#if cue.totalDamage > 0}
          <span>本步伤害 <strong class="font-display-num csi-dmg">{formatWan(cue.totalDamage)}</strong></span>
          {#if [cue.directDamage, cue.reactionDamage, cue.followUpDamage].filter((d) => d > 0).length > 1}
            {#if cue.directDamage > 0}<small>直伤 {formatWan(cue.directDamage)}</small>{/if}
            {#if cue.reactionDamage > 0}<small>反应 {formatWan(cue.reactionDamage)}</small>{/if}
            {#if cue.followUpDamage > 0}<small>追击 {formatWan(cue.followUpDamage)}</small>{/if}
          {/if}
        {/if}
      </div>
      <div class="csi-ult-snaps">
        {#each store.resolvedSquad as s, idx (idx)}
          <span class="csi-ult-chip">
            <OperatorAvatar name={s.operatorId} size="xs" />
            <span class="font-display-num">{Math.round(cue.ultPctAfter[idx] ?? 0)}%</span>
            {#if cue.squadHealthShields?.[idx]}
              {const health = $derived(formatHealthShield(cue.squadHealthShields[idx]))}
              {#if health}<span>{health}</span>{/if}
            {/if}
          </span>
        {/each}
      </div>
    </div>

    {#if hasGrantedBuffCoverage || hasOperatorState || hasTargetState || hasCoveredBuffs || instruction}
      <div class="csi-detail-rows">
        {#if hasGrantedBuffCoverage && grantedBuffCoverage}
          <div class="csi-row">
            <span class="csi-row-lbl is-accent">增益覆盖</span>
            <div class="csi-chips">
              {#each grantedBuffCoverage.groups as g, gIdx (`gb-${gIdx}`)}
                <span class="csi-tag is-granted tabular-nums">
                  <span>{g.labels.join(" / ")}</span>
                  <small class="csi-rem">停表 {(g.durationCombatMs / 1000).toFixed(1)}s</small>
                  {#if g.firstPressNumber != null && g.lastPressNumber != null}
                    <small class="csi-cov-range">
                      覆盖 {g.firstPressNumber === g.lastPressNumber
                        ? `#${g.firstPressNumber}`
                        : `#${g.firstPressNumber} ~ #${g.lastPressNumber}`}
                    </small>
                  {/if}
                </span>
              {/each}
            </div>
          </div>
        {/if}

        {#if hasOperatorState}
          <div class="csi-row">
            <span class="csi-row-lbl">干员状态</span>
            <div class="csi-chips">
              {#each cue.hudBadges ?? [] as badge, i (i)}
                <span class="ef-badge tabular-nums">{formatBadgeLabel(badge.badgeKey)} {formatBadgeValue(badge)}</span>
              {/each}
              {#each defenseChips as chip (chip)}
                <span class="csi-tag tabular-nums">{chip}</span>
              {/each}
            </div>
          </div>
        {/if}

        {#if hasTargetState}
          <div class="csi-row">
            <span class="csi-row-lbl">目标状态</span>
            <div class="csi-chips">
              {#each cue.enemyBadges as b, bIdx (`eb-${bIdx}`)}
                <span class="ef-badge">{formatEnemyBadge(b)}</span>
              {/each}
              {#if cue.secondarySummary}
                <span class="csi-tag tabular-nums">{formatSecondarySummary(cue.secondarySummary)}</span>
              {/if}
            </div>
          </div>
        {/if}

        {#if hasCoveredBuffs}
          <div class="csi-row">
            <span class="csi-row-lbl">生效增益</span>
            <div class="csi-chips">
              {#each cue.coveredBuffs as bf, bfIdx (`cb-${bfIdx}`)}
                {const remainMs = $derived(resolveBuffRemainingCombatMs(bf, cue, solution.multiLane.buffSpans))}
                <span class="csi-tag is-accent tabular-nums">
                  <span>{formatBuffKey(bf)}</span>
                  {#if remainMs != null}
                    <small class="csi-rem">剩 {(remainMs / 1000).toFixed(1)}s</small>
                  {/if}
                </span>
              {/each}
              {#if cue.slackMs != null && cue.slackMs > 0}
                <span class="csi-slack">覆盖余量 {cue.slackMs}ms</span>
              {/if}
            </div>
          </div>
        {/if}

        {#if instruction}
          <div class={["csi-row csi-row--ctrl", isEditLocked && "is-locked"]}>
            <span class="csi-row-lbl">{instruction.action === "hold" ? COMBAT_TRACK_LABELS.waitType : "施放时机"}</span>
            <div class="csi-edit">
              {#if instruction.action === "hold"}
                <SelectMenu value={instruction.holdKind ?? "custom_duration"} options={HOLD_OPTIONS} ariaLabel={COMBAT_TRACK_LABELS.waitType} surface="subtle" onchange={(holdKind) => {
                  if (isEditLocked) return;
                  store.patchInstruction(
                    cue.programIndex,
                    holdKind === "custom_duration" ? { holdKind, holdMs: instruction.holdMs ?? 1500 } : { holdKind },
                  );
                }} />
                {#if (instruction.holdKind ?? "custom_duration") === "custom_duration"}
                  <label class="csi-num-box">
                    <input
                      type="number"
                      inputmode="decimal"
                      min="0.1"
                      max="20"
                      step="0.1"
                      disabled={isEditLocked}
                      aria-label={COMBAT_TRACK_LABELS.waitSeconds}
                      value={holdDraft}
                      onfocus={() => (isEditingHold = true)}
                      oninput={(e) => {
                        isEditingHold = true;
                        holdDraft = (e.currentTarget as HTMLInputElement).value;
                      }}
                      onkeydown={(e) => {
                        if (e.key === "Enter") {
                          commitHoldDraft();
                          (e.currentTarget as HTMLInputElement).blur();
                        }
                      }}
                      onblur={commitHoldDraft}
                    /><span>秒</span>
                  </label>
                {/if}
              {:else}
                <SelectMenu value={instruction.cue} options={cueOptions} ariaLabel="施放时机" surface="subtle"
                  onchange={(nextCue) => {
                    if (isEditLocked) return;
                    const nextValue =
                      nextCue === "after_final_strike"
                        ? clampInt(instruction.cueValue || 1, 1, 3, 1)
                        : nextCue === "at_inflict_stacks" || nextCue === "at_break_stacks"
                          ? clampInt(instruction.cueValue || 4, 1, 4, 4)
                          : 0;
                    store.patchInstruction(cue.programIndex, {
                      cue: nextCue,
                      cueValue: nextValue,
                    });
                  }}
                />
                {#if instruction.cue === "after_final_strike"}
                  <label class="csi-num-box">
                    <input type="number" min="1" max="3" step="1" disabled={isEditLocked} aria-label="所需重击次数" value={instruction.cueValue || 1}
                      onchange={(e) => {
                        if (isEditLocked) return;
                        store.patchInstruction(cue.programIndex, { cueValue: clampInt((e.currentTarget as HTMLInputElement).value, 1, 3, 1) });
                      }}
                    /><span>次重击</span>
                  </label>
                {:else if instruction.cue === "at_inflict_stacks" || instruction.cue === "at_break_stacks"}
                  <label class="csi-num-box">
                    <input type="number" min="1" max="4" step="1" disabled={isEditLocked} aria-label="目标层数" value={instruction.cueValue || 4}
                      onchange={(e) => {
                        if (isEditLocked) return;
                        store.patchInstruction(cue.programIndex, { cueValue: clampInt((e.currentTarget as HTMLInputElement).value, 1, 4, 4) });
                      }}
                    /><span>层</span>
                  </label>
                {/if}
              {/if}
            </div>
          </div>
        {/if}
      </div>
    {/if}

    {#if cue.primaryBreakdown}<StepDamageBreakdown breakdown={cue.primaryBreakdown} operatorId={cue.operatorId} />{/if}
    {#if cue.reactionBreakdown}<StepDamageBreakdown breakdown={cue.reactionBreakdown} operatorId={cue.operatorId} />{/if}
  </section>
{/if}

<style>
  .csi-root { display: flex; flex-direction: column; gap: 0.5rem; border-radius: 6px; border: 1px solid color-mix(in srgb, var(--accent) 65%, transparent); background: var(--surface); padding: 0.625rem 0.75rem; }
  @media (max-width: 767px) {
    .csi-root.is-docked-mob {
      position: fixed; inset-inline: 0.5rem; bottom: calc(3.6rem + env(safe-area-inset-bottom) + 0.35rem);
      z-index: calc(var(--z-header) - 2); max-height: 46dvh; overflow-y: auto; border-radius: 10px; border-color: var(--accent); box-shadow: var(--shadow-popover);
    }
  }
  .csi-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.5rem; }
  .csi-head-l, .csi-head-r { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; min-width: 0; }
  .csi-nav-pair { display: inline-flex; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); overflow: hidden; }
  .csi-nav-pair button { display: inline-flex; width: 1.65rem; height: 1.65rem; align-items: center; justify-content: center; border: 0; background: transparent; color: var(--ink-secondary); }
  .csi-nav-pair button + button { border-left: 1px solid var(--border); }
  .csi-nav-pair button:disabled { opacity: 0.35; }
  .csi-step-num { border-radius: 3px; background: var(--ink); padding: 2px 6px; font-size: 0.75rem; font-weight: 700; color: var(--surface); }
  .csi-op-btn { display: inline-flex; align-items: center; gap: 0.35rem; border: 0; border-radius: 4px; background: transparent; padding: 0 3px; color: var(--ink); }
  .csi-op-btn:hover { background: var(--surface-subtle); }
  .csi-op-btn :global(.csi-sk-ic) { width: 1.25rem; height: 1.25rem; border-radius: 999px; background: #252830; padding: 2px; object-fit: contain; }
  .csi-act-ic { display: inline-flex; width: 1.25rem; height: 1.25rem; flex-shrink: 0; align-items: center; justify-content: center; border-radius: 999px; background: #242119; color: var(--accent-bright); }
  .csi-act-ic.is-spec { background: #281e19; color: #fdba74; }
  .csi-title { font-size: 0.875rem; font-weight: 700; }
  .csi-del { color: var(--danger); }
  .csi-alert { display: flex; align-items: center; gap: 0.4rem; border-radius: 4px; padding: 0.375rem 0.625rem; font-size: 0.75rem; font-weight: 600; }
  .csi-alert.is-danger { border: 1px solid color-mix(in srgb, var(--danger) 45%, transparent); background: var(--danger-bg); color: var(--danger); }
  .csi-alert.is-warn { border: 1px solid color-mix(in srgb, var(--warn) 45%, transparent); background: var(--warn-bg); color: var(--warn); }
  .csi-guides {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.35rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    padding: 0.4rem 0.55rem;
    font-size: 0.72rem;
    line-height: 1.45;
  }
  @media (min-width: 768px) {
    .csi-guides {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.625rem;
    }
  }
  .csi-guide-item {
    display: flex;
    align-items: baseline;
    gap: 0.375rem;
    min-width: 0;
    color: var(--ink-secondary);
  }
  .csi-guide-item.is-op {
    color: var(--ink);
  }
  .csi-guide-lbl {
    flex-shrink: 0;
    font-style: normal;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 1px 5px;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .csi-guide-item.is-op .csi-guide-lbl {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  .csi-telemetry { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.75rem; color: var(--ink-secondary); }
  .csi-tel-items { display: flex; flex-wrap: wrap; gap: 0.25rem 0.75rem; }
  .csi-tel-items strong { color: var(--ink); }
  .csi-tel-items small { font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-dmg { font-size: 0.875rem; font-weight: 700; }
  .csi-ult-snaps { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .csi-ult-chip { display: inline-flex; align-items: center; gap: 0.25rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 1px 5px; font-size: 0.625rem; font-weight: 700; color: var(--ink); }
  .csi-skill-box {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.45rem;
  }
  .csi-skill-line {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    font-size: 0.72rem;
    line-height: 1.5;
  }
  .csi-skill-body {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
    flex: 1;
  }
  .csi-skill-head {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--ink);
  }
  .csi-skill-head strong { font-size: 0.75rem; font-weight: 700; }
  .csi-expand-btn {
    border: 0;
    background: transparent;
    padding: 0;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--accent-text);
    cursor: pointer;
  }
  .csi-expand-btn:hover { text-decoration: underline; }
  .csi-skill-txt {
    margin: 0;
    color: var(--ink-secondary);
    white-space: pre-line;
  }
  .csi-skill-txt.is-clamped {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .csi-detail-rows {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.45rem;
  }
  .csi-row {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    font-size: 0.6875rem;
  }
  .csi-row--ctrl {
    align-items: center;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.4rem;
  }
  .csi-row--ctrl.is-locked { opacity: 0.55; pointer-events: none; }
  .csi-row-lbl {
    width: 3.75rem;
    flex-shrink: 0;
    padding-top: 2px;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .csi-row--ctrl .csi-row-lbl { padding-top: 0; }
  .csi-row-lbl.is-ok { color: var(--ok); }
  .csi-row-lbl.is-accent { color: var(--accent-text); }
  .csi-chips, .csi-edit {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    min-width: 0;
    flex: 1;
  }
  .csi-chips, .csi-tag { max-width: 100%; overflow-wrap: anywhere; }
  .csi-tag { display: inline-flex; flex-wrap: wrap; align-items: baseline; gap: 0.3rem; border-radius: 3px; background: var(--surface-subtle); padding: 2px 6px; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .csi-tag.is-accent { background: color-mix(in srgb, var(--accent-bg) 65%, transparent); }
  .csi-tag.is-granted {
    border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 48%, var(--surface-subtle));
  }
  .csi-rem { font-size: 0.625rem; font-weight: 600; color: var(--ink-muted); }
  .csi-cov-range { font-size: 0.625rem; font-weight: 700; color: var(--accent-text); }
  .csi-slack { font-size: 0.656rem; font-weight: 600; color: var(--ok); }
  .csi-num-box { display: inline-flex; height: 1.75rem; align-items: center; gap: 0.25rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0 0.45rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-num-box input { width: 2.25rem; border: 0; background: transparent; text-align: right; font-family: var(--font-display); font-size: 0.75rem; font-weight: 700; color: var(--ink); outline: none; }
</style>
