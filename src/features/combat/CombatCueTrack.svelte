<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    ChevronDown,
    ClipboardPaste,
    Clock,
    Flag,
    Flame,
    GanttChartSquare,
    Lock,
    Package,
    Pause,
    Play,
    Plus,
    Repeat,
    RotateCcw,
    Sliders,
    Sparkles,
    Zap,
  } from "@lucide/svelte";
  import {
    DERIVED_POLICY_MODE_LABELS,
    getCombatOperator,
    getTierAvailability,
    instructionVisualKind,
    resolveCueSkillIcon,
    resolveInterpolatedTriggerHint,
    resolveOfficialSubNoteIcon,
    TIER_LABELS,
    type CueDropTarget,
    type CueInstructionReport,
    type CueSectionReport,
    type DerivedMovePolicyMode,
    type DerivedPolicyMeta,
    type HoldKind,
    type InstructionActionKind,
    type OperatorPaletteReport,
    type SlotLoadoutState,
    type TierKey,
    type TierSolutionReport,
  } from "#lib/combat";
  import { computeHorizontalEdge, type CombatStepDragPayload } from "#lib/dnd";
  import { efDraggable, efDropZone, formatWan, OperatorAvatar, SegmentedControl } from "#ui/index";
  import CombatMultiLaneTimeline from "./CombatMultiLaneTimeline.svelte";
  import CombatPlaybackBar from "./CombatPlaybackBar.svelte";
  import CombatSkillPalette from "./CombatSkillPalette.svelte";
  import type { CombatPlaybackController } from "./playback.svelte";

  const POLICY_OPTIONS: readonly { value: DerivedMovePolicyMode; label: string }[] = [
    { value: "auto", label: DERIVED_POLICY_MODE_LABELS.auto },
    { value: "prefer", label: DERIVED_POLICY_MODE_LABELS.prefer },
    { value: "once_per_round", label: DERIVED_POLICY_MODE_LABELS.once_per_round },
    { value: "forbid", label: DERIVED_POLICY_MODE_LABELS.forbid },
  ];

  let {
    tiers,
    activeTier,
    activeSolution,
    heroSolution,
    synergyScore = null,
    isSolving = false,
    isPendingSolve = false,
    isStale = false,
    isCustom,
    hasUnlockedGearDiff,
    squad,
    squadNames,
    paletteBySlot,
    enemyId,
    enemyName,
    enemyLevel,
    derivedPoliciesMeta,
    derivedPolicyValues,
    selectedProgramIndex,
    playback,
    trackContainerEl = $bindable<HTMLElement | null>(null),
    onSelectTier,
    onSelectProgramIndex,
    onApplyMatchedGearToCards,
    onOptimizeGearForCustomProgram,
    onResetToRecommended,
    onOpenImportModal,
    onInspectSynergy,
    onChangeDerivedPolicy,
    onInsertMove,
    onInsertHold,
    onDropCue,
  }: {
    tiers: readonly TierSolutionReport[];
    activeTier: TierKey;
    activeSolution: TierSolutionReport | null;
    heroSolution?: TierSolutionReport | null;
    synergyScore?: { score: number; verdictLabel: string; tone: "ok" | "accent" | "warn" | "danger" } | null;
    isSolving?: boolean;
    isPendingSolve?: boolean;
    isStale?: boolean;
    isCustom: boolean;
    hasUnlockedGearDiff: boolean;
    squad: readonly SlotLoadoutState[];
    squadNames: readonly string[];
    paletteBySlot?: readonly OperatorPaletteReport[];
    enemyId: string;
    enemyName: string;
    enemyLevel: number;
    derivedPoliciesMeta: readonly DerivedPolicyMeta[];
    derivedPolicyValues: Record<string, DerivedMovePolicyMode>;
    selectedProgramIndex: number | null;
    playback: CombatPlaybackController;
    trackContainerEl?: HTMLElement | null;
    onSelectTier: (tier: TierKey) => void;
    onSelectProgramIndex: (idx: number | null) => void;
    onApplyMatchedGearToCards: () => void;
    onOptimizeGearForCustomProgram: () => void;
    onResetToRecommended: () => void;
    onOpenImportModal: () => void;
    onInspectSynergy?: () => void;
    onChangeDerivedPolicy: (key: string, mode: DerivedMovePolicyMode) => void;
    onInsertMove: (operatorName: string, action: InstructionActionKind, formId?: string) => void;
    onInsertHold: (holdKind: HoldKind, holdMs?: number) => void;
    onDropCue: (payload: CombatStepDragPayload, target: CueDropTarget) => void;
  } = $props();

  let expandedSections = $state<Record<string, boolean>>({});
  let showMultiLane = $state(false);
  let showPalette = $state(false);
  let showPolicyPopover = $state(false);
  let dropOrbIdx = $state<number | null>(null);
  let dropOrbSide = $state<"before" | "after" | null>(null);

  const cueByProgramIdx = $derived.by(() => {
    const map = new Map<number, CueInstructionReport>();
    if (activeSolution) for (const c of activeSolution.cues) map.set(c.programIndex, c);
    return map;
  });
  const activePolicyOverrideCount = $derived(
    Object.values(derivedPolicyValues).filter((m) => m && m !== "auto").length
  );
  const displayHero = $derived(heroSolution !== undefined ? heroSolution : activeSolution);
  const tierAvailability = $derived(getTierAvailability(tiers));
  const showSolvingBar = $derived(isSolving || isPendingSolve);

  function buildTrackRows(sections: readonly CueSectionReport[]) {
    const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
    const totalChargeRounds = sections
      .filter((s) => s.kind === "charge_loop")
      .reduce((acc, s) => acc + Math.max(1, s.roundProgramIndices.length), 0);
    let chargeRoundNo = 0;
    let burstNo = 0;
    let prevRowCursorMs = 0;
    const rows: Array<{
      key: string;
      title: string;
      rowKind: "opener" | "charge" | "burst";
      isBurst: boolean;
      repeatBadge?: string;
      startElapsedMs: number;
      endElapsedMs: number;
      prevCursorMs: number;
      totalDamage: number;
      indices: readonly number[];
      toggleAction?: { label: string; onClick: () => void };
    }> = [];

    for (const sec of sections) {
      if (sec.kind === "charge_loop") {
        const roundCount = sec.roundProgramIndices.length;
        const expandKey = `${squadNames.join(",")}:${isCustom ? "custom" : activeTier}:${sec.key}`;
        const canCollapse = !sec.hasTailVariation && sec.repeatCount >= 5 && roundCount >= 5;
        const isExpanded = canCollapse ? (expandedSections[expandKey] ?? false) : true;
        if (canCollapse && !isExpanded) {
          chargeRoundNo += roundCount;
          rows.push({
            key: sec.key,
            title: "充能循环",
            rowKind: "charge",
            isBurst: false,
            repeatBadge: `x${sec.repeatCount}`,
            startElapsedMs: sec.startElapsedMs,
            endElapsedMs: sec.endElapsedMs,
            prevCursorMs: prevRowCursorMs,
            totalDamage: sec.totalDamage,
            indices: sec.templateProgramIndices,
            toggleAction: { label: `展开${sec.repeatCount}轮`, onClick: () => (expandedSections[expandKey] = true) },
          });
          prevRowCursorMs = sec.endElapsedMs;
          continue;
        }
        const rounds = roundCount > 0 ? sec.roundProgramIndices : [sec.templateProgramIndices];
        rounds.forEach((rIndices, rIdx) => {
          chargeRoundNo += 1;
          const firstCue = rIndices.length > 0 ? cueByProgramIdx.get(rIndices[0]!) : undefined;
          const lastCue = rIndices.length > 0 ? cueByProgramIdx.get(rIndices[rIndices.length - 1]!) : undefined;
          const roundDamage = rIndices.reduce((sum, pIdx) => sum + (cueByProgramIdx.get(pIdx)?.totalDamage ?? 0), 0);
          const rowStartMs = firstCue?.pressElapsedMs ?? sec.startElapsedMs;
          const rowEndMs = lastCue?.releaseElapsedMs ?? sec.endElapsedMs;
          const rowPrevCursorMs = prevRowCursorMs;
          prevRowCursorMs = lastCue ? (lastCue.isOffField ? lastCue.pressElapsedMs : lastCue.releaseElapsedMs) : rowEndMs;
          rows.push({
            key: `${sec.key}-r-${rIdx}`,
            title: totalChargeRounds <= 1 ? "充能铺垫" : `充能第 ${chargeRoundNo} 轮`,
            rowKind: "charge",
            isBurst: false,
            startElapsedMs: rowStartMs,
            endElapsedMs: rowEndMs,
            prevCursorMs: rowPrevCursorMs,
            totalDamage: roundDamage,
            indices: rIndices,
            toggleAction: canCollapse && rIdx === 0 ? { label: "折叠循环", onClick: () => (expandedSections[expandKey] = false) } : undefined,
          });
        });
      } else {
        const isBurst = sec.kind === "burst_payoff";
        if (isBurst) burstNo += 1;
        rows.push({
          key: sec.key,
          title: isBurst && totalBursts > 1 ? `第 ${burstNo} 轮爆发` : sec.title,
          rowKind: isBurst ? "burst" : "opener",
          isBurst,
          startElapsedMs: sec.startElapsedMs,
          endElapsedMs: sec.endElapsedMs,
          prevCursorMs: prevRowCursorMs,
          totalDamage: sec.totalDamage,
          indices: sec.templateProgramIndices,
        });
        prevRowCursorMs = sec.endElapsedMs;
      }
    }
    return rows;
  }

  function orbRingMod(cue: CueInstructionReport): string {
    if (cue.blockedReason) return "is-blocked";
    if (cue.coverageWarning) return "is-warn";
    if (cue.action === "ultimate" || cue.action === "ultimate_p2") return "is-ult";
    if (cue.action === "combo") return "is-combo";
    if (cue.action === "plunge" || cue.action === "pickup") return "is-spec";
    if (cue.action === "hold") return "is-hold";
    return "is-bat";
  }
</script>

<section bind:this={trackContainerEl} data-tour="combat-horizontal-axis" class="cct-root">
  <div class="cct-progress" aria-hidden="true">
    {#if showSolvingBar}<div class="ef-progress-bar cct-prog-fill"></div>{/if}
  </div>

  <div class="cct-hero">
    <div class="cct-tel">
      <div class="cct-tel-main">
        <div class="cct-tel-top">
          <span>实机秒伤</span>
          <span class={["cct-solving", showSolvingBar && "is-vis"]}><i></i>重算中</span>
        </div>
        <div class="cct-tel-val tabular-nums">
          {#if displayHero}
            <strong class="font-display-num">{formatWan(displayHero.elapsedDps)}<small>/s</small></strong>
            <span class="cct-total">总伤 {formatWan(displayHero.totalDamage)} ({(displayHero.elapsedMs / 1000).toFixed(1)}s)</span>
          {:else}
            <span class="cct-skel-lg"></span>
          {/if}
        </div>
      </div>

      <span class="cct-vdiv" aria-hidden="true"></span>

      <div class="cct-tel-sub tabular-nums">
        <div>
          <small>停表秒伤</small>
          {#if displayHero}
            <strong class="font-display-num is-ok">{formatWan(displayHero.combatDps)}/s <em>({(displayHero.combatMs / 1000).toFixed(1)}s)</em></strong>
          {:else}<span class="cct-skel-sm"></span>{/if}
        </div>
        <div>
          <small>Lv.{enemyLevel}削血</small>
          {#if displayHero}
            <strong class="font-display-num">{displayHero.hpCutPct.toFixed(1)}%</strong>
          {:else}<span class="cct-skel-sm"></span>{/if}
        </div>
        {#if synergyScore && onInspectSynergy}
          <button type="button" class="cct-syn-btn" onclick={onInspectSynergy}>
            <small>配队契合</small>
            <strong class={["font-display-num", `is-${synergyScore.tone}`]}>{synergyScore.score}% <em>{synergyScore.verdictLabel}</em></strong>
          </button>
        {/if}
      </div>
    </div>

    <div class="cct-hero-r">
      <div class="cct-tiers" role="tablist" aria-label="排轴难度档位">
        {#each (["easy", "standard", "limit"] as const) as tierKey (tierKey)}
          {const tierSol = $derived(tiers.find((t) => t.tier === tierKey))}
          {const avail = $derived(tierAvailability[tierKey])}
          {const isDisabled = $derived(!isPendingSolve && Boolean(avail?.disabled))}
          {const active = $derived(!isCustom && !isDisabled && activeTier === tierKey)}
          <button
            type="button"
            role="tab"
            aria-selected={active}
            disabled={isDisabled}
            aria-disabled={isDisabled || undefined}
            title={isDisabled ? avail?.tooltip : undefined}
            class={["cct-tier-btn", active && "is-active", isDisabled && "is-same"]}
            onclick={() => { if (!isDisabled) onSelectTier(tierKey); }}
          >
            <span>{TIER_LABELS[tierKey]}</span>
            {#if isPendingSolve}
              <span class="cct-skel-xs"></span>
            {:else if isDisabled && avail?.sameAsStandard}
              <small class="cct-tier-same">同标准</small>
            {:else if tierSol}
              <small class="tabular-nums"><b class="font-display-num">{formatWan(tierSol.elapsedDps)}/s</b> {tierSol.buttonPressCount}键</small>
            {/if}
          </button>
        {/each}
      </div>

      <button type="button" class={["cct-play-btn", playback.isPlayerOpen && "is-open"]} onclick={playback.handleTogglePlay}>
        {#if playback.isPlaying}<Pause size={14} /><span>暂停实机</span>{:else}<Play size={14} /><span>实机播放</span>{/if}
      </button>
    </div>
  </div>

  <div class="cct-util">
    <div class="cct-util-l">
      {#if isCustom}
        <span class="ef-badge ef-badge--accent"><Lock size={11} />自定义轴</span>
        <button type="button" class="ef-btn ef-btn--xs" onclick={onOptimizeGearForCustomProgram}><Sparkles size={11} />按当前轴配装</button>
        <button type="button" class="ef-btn ef-btn--xs" onclick={onResetToRecommended}><RotateCcw size={11} />恢复自动排轴</button>
      {:else if activeSolution}
        <span class="ef-badge">{activeSolution.cycleBadge}</span>
        <span class="cct-meta-txt">主控 <strong>{activeSolution.mainControlOperator}</strong> / {activeSolution.buttonPressCount} 键{#if activeSolution.tightestSlackMs > 0 && activeSolution.tightestSlackMs < 9000} / 余量 {activeSolution.tightestSlackMs}ms{/if}</span>
      {/if}
    </div>

    <div class="cct-util-r">
      <button type="button" aria-pressed={showMultiLane} class={["cct-tool-btn", showMultiLane && "is-on"]} onclick={() => (showMultiLane = !showMultiLane)}>
        <GanttChartSquare size={14} /><span>多轨时间轴</span>
      </button>
      <button type="button" aria-pressed={showPalette} class={["cct-tool-btn", showPalette && "is-on"]} onclick={() => (showPalette = !showPalette)}>
        <Plus size={14} /><span>手动编轴</span>
      </button>
      {#if derivedPoliciesMeta.length > 0}
        <button type="button" aria-expanded={showPolicyPopover} class={["cct-tool-btn", (showPolicyPopover || activePolicyOverrideCount > 0) && "is-accent"]} onclick={() => (showPolicyPopover = !showPolicyPopover)}>
          <Sliders size={12} /><span>高级约束{activePolicyOverrideCount > 0 ? ` (${activePolicyOverrideCount})` : ""}</span><ChevronDown size={12} />
        </button>
      {/if}
      <button type="button" class="cct-tool-btn" onclick={onOpenImportModal}>
        <ClipboardPaste size={14} /><span>轴文本导入</span>
      </button>
      {#if !isCustom && hasUnlockedGearDiff}
        <button type="button" class="ef-btn ef-btn--sm" onclick={onApplyMatchedGearToCards}><Lock size={12} />锁定当前配装</button>
      {/if}
    </div>
  </div>

  <div class="cct-body">
    {#if showPolicyPopover && derivedPoliciesMeta.length > 0}
      <div id="combat-derived-policy-drawer" class="cct-drawer">
        <div class="cct-drawer-head">
          <strong>当前编队派生动作策略</strong>
          <button type="button" class="ef-btn ef-btn--xs" onclick={() => (showPolicyPopover = false)}>收起</button>
        </div>
        <div class="cct-pol-grid">
          {#each derivedPoliciesMeta as meta (meta.key)}
            <div class="cct-pol-card">
              <div class="cct-pol-title"><OperatorAvatar name={meta.operatorName} size="xs" /><strong>{meta.title}</strong></div>
              <p>{meta.detail}</p>
              <SegmentedControl value={derivedPolicyValues[meta.key] ?? "auto"} options={POLICY_OPTIONS} fullWidth ariaLabel={meta.title} onchange={(m) => onChangeDerivedPolicy(meta.key, m)} />
            </div>
          {/each}
        </div>
      </div>
    {/if}

    {#if showPalette && activeSolution}
      <div class="cct-drawer">
        <CombatSkillPalette
          {squadNames}
          {paletteBySlot}
          mainControlOp={activeSolution.mainControlOperator}
          {onInsertMove}
          {onInsertHold}
        />
      </div>
    {/if}

    {#if activeSolution && activeSolution.sections.length > 0}
      <div class={["cct-rounds", isStale && "is-stale"]}>
        {#each buildTrackRows(activeSolution.sections) as row (row.key)}
          <div class={["cct-round", `is-${row.rowKind}`]}>
            <div class="cct-round-head">
              <div class="cct-round-title">
                <span class={["cct-round-ic", `is-${row.rowKind}`]}>
                  {#if row.rowKind === "burst"}<Flame size={12} />{:else if row.repeatBadge}<Repeat size={12} />{:else if row.rowKind === "charge"}<Zap size={12} />{:else}<Flag size={12} />{/if}
                </span>
                <strong>{row.title}</strong>
                {#if row.repeatBadge}<span class="cct-rep font-display-num">{row.repeatBadge}</span>{/if}
              </div>
              <div class="cct-round-meta tabular-nums">
                <span>{(row.startElapsedMs / 1000).toFixed(1)}s - {(row.endElapsedMs / 1000).toFixed(1)}s</span>
                <b>{row.indices.length}步{row.totalDamage > 0 ? ` / ${formatWan(row.totalDamage)}` : ""}</b>
              </div>
              {#if row.toggleAction}
                <button type="button" class="ef-btn ef-btn--xs" onclick={row.toggleAction.onClick}>{row.toggleAction.label}</button>
              {/if}
            </div>

            <div data-round-scroller class="cct-scroller">
              {#each row.indices as pIdx, posInRow (`cue-item-${pIdx}`)}
                {const cue = $derived(cueByProgramIdx.get(pIdx))}
                {#if cue}
                  {const prevCue = $derived(posInRow > 0 ? cueByProgramIdx.get(row.indices[posInRow - 1]!) : undefined)}
                  {const gapStartMs = $derived(prevCue ? (prevCue.action === "hold" ? cue.pressElapsedMs : prevCue.isOffField ? prevCue.pressElapsedMs : prevCue.releaseElapsedMs) : (!row.isBurst && row.prevCursorMs > 0 ? row.prevCursorMs : cue.pressElapsedMs))}
                  {const gapMs = $derived(cue.pressElapsedMs - gapStartMs)}
                  {const showBridge = $derived(cue.action !== "hold" && gapMs >= 2400)}
                  {const heavyCount = $derived(showBridge ? activeSolution.multiLane.controllerChains.filter((ch) => ch.isFinalStrike && ch.hitElapsedMs > gapStartMs + 80 && ch.hitElapsedMs <= cue.pressElapsedMs + 80).length : 0)}
                  {const visualKind = $derived(instructionVisualKind({ action: cue.action, formId: cue.formId }))}
                  {const iconSrc = $derived(resolveCueSkillIcon(cue.operatorName, cue.action, cue.formId, cue.actionLabel))}
                  {const noteIcon = $derived(resolveOfficialSubNoteIcon(cue.cueBadge))}
                  {const activeStance = $derived(activeSolution.panels.find((p) => p.operatorName === cue.operatorName)?.activeStance)}
                  {const comboHint = $derived(cue.action === "combo" ? resolveInterpolatedTriggerHint(getCombatOperator(cue.operatorId || cue.operatorName), undefined, activeStance) : "")}
                  <div class="cct-step-wrap">
                    {#if showBridge}
                      <div class="cct-bridge" title="{activeSolution.mainControlOperator} 驻场持续普攻/重击攒技 {(gapMs / 1000).toFixed(1)}s">
                        <span class="cct-bridge-top">{heavyCount > 0 ? `重击x${heavyCount}` : cue.spCost > 0 ? "驻场攒技" : "驻场走位"}</span>
                        <span class="cct-bridge-line"></span>
                        <small class="font-display-num">+{(gapMs / 1000).toFixed(1)}s{cue.spCost > 0 ? "攒技" : ""}</small>
                      </div>
                    {/if}

                    <div
                      data-playback-orb={cue.programIndex}
                      class="cct-orb-cell"
                      {@attach efDropZone({
                        accept: (p): p is CombatStepDragPayload => p.channel === "combat-step",
                        computePosition: (x, _y, el) => computeHorizontalEdge(el, x),
                        onStateChange: ({ isOver, position }) => {
                          dropOrbIdx = isOver ? cue.programIndex : (dropOrbIdx === cue.programIndex ? null : dropOrbIdx);
                          dropOrbSide = isOver ? position : (dropOrbIdx === cue.programIndex ? null : dropOrbSide);
                        },
                        onDrop: (p, pos) => onDropCue(p, { anchorProgramIndex: cue.programIndex, position: pos, section: cue.section, loopRound: cue.loopRound }),
                      })}
                    >
                      {#if dropOrbIdx === cue.programIndex && dropOrbSide}
                        <span class={["cct-drop-bar", dropOrbSide === "before" ? "is-l" : "is-r"]} aria-hidden="true"></span>
                      {/if}
                      <div class="cct-orb-top">
                        {#if cue.pressNumber != null}<span class="font-display-num">#{cue.pressNumber}</span>{:else}<small>停手</small>{/if}
                        {#if cue.isOffField}<em class="cct-off">脱手</em>{/if}
                      </div>
                      <button
                        type="button"
                        class={["cct-orb", orbRingMod(cue), (selectedProgramIndex === pIdx || playback.activePlayStepIndex === pIdx) && "is-sel"]}
                        title="{cue.operatorName} {cue.actionLabel} ({(cue.pressElapsedMs / 1000).toFixed(2)}s){comboHint ? ` | 触发：${comboHint}` : ""}{cue.cueBadge ? ` | 作用：${cue.cueBadge}` : ""}"
                        {@attach efDraggable({
                          payload: () => ({ channel: "combat-step", mode: "move", fromIndex: cue.programIndex, visualKind }),
                          ghost: { kind: "orb", actionKind: visualKind },
                        })}
                        onclick={() => {
                          const simStep = playback.playbackWindow.steps.find((s) => s.index === pIdx);
                          if (simStep) playback.handleOrbClick(simStep, selectedProgramIndex === pIdx);
                          else onSelectProgramIndex(selectedProgramIndex === pIdx ? null : pIdx);
                        }}
                      >
                        {#if cue.action === "hold"}<Clock size={18} />{:else if cue.action === "pickup"}<Package size={18} />{:else}<img src={iconSrc} alt={cue.actionLabel} draggable="false" />{/if}
                        {#if cue.action !== "hold"}
                          <span class="cct-orb-av"><OperatorAvatar name={cue.operatorName} size="xs" class="cct-orb-av-in" /></span>
                        {/if}
                        {#if cue.blockedReason}
                          <span class="cct-orb-flag is-danger"><AlertCircle size={11} /></span>
                        {:else if cue.coverageWarning}
                          <span class="cct-orb-flag is-warn"><AlertTriangle size={10} /></span>
                        {/if}
                      </button>
                      <span class="ef-trunc cct-orb-lbl">{cue.action === "hold" ? cue.actionLabel : `${cue.operatorName}${cue.shortLabel || "战技"}`}</span>
                      {#if cue.blockedReason}
                        <span class="ef-trunc cct-orb-note is-danger">{cue.blockedReason}</span>
                      {:else if cue.coverageWarning}
                        <span class="ef-trunc cct-orb-note is-warn">{cue.coverageWarning}</span>
                      {:else if cue.cueBadge}
                        <span class="cct-orb-note">
                          {#if noteIcon}<img src={noteIcon} alt="" draggable="false" />{/if}
                          <span class="ef-trunc">{cue.cueBadge}</span>
                        </span>
                      {/if}
                    </div>
                  </div>
                {/if}
              {/each}
            </div>
          </div>
        {/each}
      </div>
    {:else if isPendingSolve}
      <div class="ef-empty" data-testid="combat-cue-track-skeleton">正在求解排轴与配装…</div>
    {:else}
      <div class="ef-empty">{activeSolution?.infeasibleReason ?? "暂无可用排轴"}</div>
    {/if}

    {#if playback.isPlayerOpen && activeSolution}
      <CombatPlaybackBar
        {squad}
        mainControlOp={activeSolution.mainControlOperator}
        {enemyId}
        {enemyName}
        {enemyLevel}
        playbackWindow={playback.playbackWindow}
        frame={playback.playbackFrame}
        isPlaying={playback.isPlaying}
        isAtEnd={playback.isAtPlaybackEnd}
        speed={playback.playSpeed}
        loop={playback.playLoop}
        followInspect={playback.followInspect}
        isInspectingActiveStep={playback.playbackFrame.activeStep != null && selectedProgramIndex === playback.playbackFrame.activeStep.index}
        onTogglePlay={playback.handleTogglePlay}
        onRestart={playback.handleRestart}
        onStepPrev={() => playback.handleStepJump(-1)}
        onStepNext={() => playback.handleStepJump(1)}
        onSeekTime={playback.handleSeekTime}
        onChangeSpeed={playback.setPlaySpeed}
        onToggleLoop={() => playback.setPlayLoop(!playback.playLoop)}
        onToggleFollowInspect={() => playback.setFollowInspect(!playback.followInspect)}
        onInspectActiveStep={() => { if (playback.playbackFrame.activeStep) onSelectProgramIndex(playback.playbackFrame.activeStep.index); }}
        onClose={() => { playback.setIsPlaying(false); playback.setIsPlayerOpen(false); }}
      />
    {/if}

    {#if showMultiLane && activeSolution}
      <CombatMultiLaneTimeline
        solution={activeSolution}
        {squad}
        {selectedProgramIndex}
        playTimeSec={playback.playTimeSec}
        isPlayerOpen={playback.isPlayerOpen}
        onSelectProgramIndex={(idx) => onSelectProgramIndex(idx)}
        onSeekTime={(t) => {
          if (!playback.isPlayerOpen) playback.setIsPlayerOpen(true);
          playback.handleSeekTime(t);
        }}
      />
    {/if}
  </div>
</section>

<style>
  .cct-root { position: relative; overflow: hidden; border-radius: 8px; border: 1px solid var(--border-strong); background: var(--surface); box-shadow: var(--shadow-xs); }
  .cct-progress { height: 2px; width: 100%; overflow: hidden; background: var(--border-subtle); }
  .cct-prog-fill { height: 100%; width: 50%; background: var(--accent-bright); }
  .cct-hero {
    display: flex; flex-direction: column; gap: 0.75rem;
    border-bottom: 1px solid var(--border); background: color-mix(in srgb, var(--surface-raised) 65%, transparent); padding: 0.75rem 1rem;
  }
  @media (min-width: 1024px) { .cct-hero { flex-direction: row; align-items: center; justify-content: space-between; } }
  .cct-tel { display: flex; min-width: 0; flex-wrap: wrap; align-items: flex-end; gap: 0.5rem 1rem; }
  .cct-tel-main { display: flex; flex-direction: column; }
  .cct-tel-top { display: flex; align-items: center; gap: 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .cct-solving { display: inline-flex; align-items: center; gap: 4px; border-radius: 3px; background: var(--auto-bg); padding: 1px 6px; font-size: 0.625rem; color: var(--auto); opacity: 0; }
  .cct-solving.is-vis { opacity: 1; }
  .cct-solving i { width: 6px; height: 6px; border-radius: 999px; background: var(--auto); }
  .cct-tel-val { display: flex; align-items: baseline; gap: 0.5rem; margin-top: 2px; }
  .cct-tel-val strong { font-size: 1.9rem; line-height: 1; font-weight: 700; color: var(--ink); }
  .cct-tel-val small { margin-left: 2px; font-size: 1rem; font-weight: 600; color: var(--ink-secondary); }
  .cct-total { font-size: 0.75rem; color: var(--ink-secondary); }
  .cct-vdiv { display: none; width: 1px; height: 2rem; background: var(--border); }
  @media (min-width: 640px) { .cct-vdiv { display: block; } }
  .cct-tel-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem 0.875rem; padding-bottom: 2px; font-size: 0.75rem; }
  .cct-tel-sub > div { display: flex; flex-direction: column; }
  .cct-tel-sub small { font-size: 0.656rem; color: var(--ink-muted); }
  .cct-tel-sub strong { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .cct-tel-sub em { font-style: normal; font-family: var(--font-sans); font-size: 0.6875rem; font-weight: 400; color: var(--ink-muted); }
  .cct-syn-btn { display: flex; flex-direction: column; border: 0; background: transparent; padding: 0; text-align: left; }
  .cct-syn-btn:hover strong { text-decoration: underline; }
  .is-ok { color: var(--ok) !important; }
  .is-warn { color: var(--warn) !important; }
  .is-danger { color: var(--danger) !important; }
  .cct-skel-lg { display: inline-block; width: 7rem; height: 1.9rem; border-radius: 4px; background: color-mix(in srgb, var(--border) 70%, transparent); }
  .cct-skel-sm { display: inline-block; width: 4.5rem; height: 1rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 60%, transparent); margin-top: 2px; }
  .cct-skel-xs { display: inline-block; width: 3.5rem; height: 0.85rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 60%, transparent); margin-top: 2px; }
  .cct-hero-r { display: flex; flex-direction: column; gap: 0.5rem; }
  @media (min-width: 640px) { .cct-hero-r { flex-direction: row; align-items: center; } }
  .cct-tiers { display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px; border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 2px; }
  .cct-tier-btn { display: flex; flex-direction: column; align-items: center; justify-content: center; border: 0; border-radius: 4px; background: transparent; padding: 0.3rem 0.6rem; font-size: 0.75rem; font-weight: 500; color: var(--ink-secondary); white-space: nowrap; }
  .cct-tier-btn:not(:disabled):not(.is-active):hover { color: var(--ink); }
  .cct-tier-btn:focus-visible { outline: 2px solid var(--accent-bright); outline-offset: 1px; }
  .cct-tier-btn.is-active { background: var(--surface); font-weight: 700; color: var(--ink); box-shadow: var(--shadow-xs); }
  .cct-tier-btn.is-same, .cct-tier-btn:disabled { cursor: not-allowed; color: var(--ink-muted); opacity: 0.56; }
  .cct-tier-btn small { font-size: 0.625rem; color: var(--ink-muted); }
  .cct-tier-btn b { font-size: 0.72rem; color: var(--ink); }
  .cct-tier-same { font-weight: 500; color: var(--ink-muted); }
  .cct-play-btn {
    display: inline-flex; height: 2.4rem; flex-shrink: 0; align-items: center; justify-content: center; gap: 0.375rem;
    border: 0; border-radius: 6px; background: var(--accent-bright); color: var(--accent-ink);
    padding: 0 0.875rem; font-size: 0.75rem; font-weight: 800; white-space: nowrap;
  }
  .cct-play-btn.is-open { background: var(--ink); color: var(--surface); }
  .cct-util { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding: 0.5rem 1rem; font-size: 0.75rem; }
  .cct-util-l, .cct-util-r { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .cct-meta-txt { font-size: 0.72rem; color: var(--ink-secondary); }
  .cct-tool-btn { display: inline-flex; height: 1.75rem; align-items: center; gap: 0.25rem; border: 0; border-radius: 4px; background: transparent; padding: 0 0.5rem; font-size: 0.72rem; font-weight: 500; color: var(--ink-secondary); white-space: nowrap; }
  .cct-tool-btn:hover { background: var(--surface-subtle); color: var(--ink); }
  .cct-tool-btn.is-on { background: var(--ink); color: var(--surface); font-weight: 600; }
  .cct-tool-btn.is-accent { background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .cct-body { padding: 0 0.75rem 0.75rem; }
  @media (min-width: 640px) { .cct-body { padding: 0 1rem 0.875rem; } }
  .cct-drawer { margin-top: 0.625rem; border-radius: 6px; border: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); padding: 0.625rem; }
  .cct-drawer-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 0.5rem; font-size: 0.75rem; }
  .cct-pol-grid { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 768px) { .cct-pol-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .cct-pol-card { display: flex; flex-direction: column; gap: 0.35rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface); padding: 0.5rem; font-size: 0.72rem; }
  .cct-pol-title { display: flex; align-items: center; gap: 0.375rem; }
  .cct-pol-card p { margin: 0; font-size: 0.6875rem; color: var(--ink-muted); }
  .cct-rounds.is-stale { opacity: 0.45; pointer-events: none; }
  .cct-round {
    display: flex; flex-direction: column; gap: 0.375rem;
    margin-inline: -0.75rem; padding: 0.625rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle); border-left: 3px solid color-mix(in srgb, var(--ink) 50%, transparent);
  }
  @media (min-width: 640px) { .cct-round { flex-direction: row; align-items: center; gap: 0.75rem; margin-inline: -1rem; padding: 0.625rem 1rem; } }
  .cct-round.is-charge { border-left-color: color-mix(in srgb, var(--auto) 55%, transparent); background: color-mix(in srgb, var(--auto-bg) 15%, transparent); }
  .cct-round.is-burst { border-left-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 22%, transparent); }
  .cct-round-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  @media (min-width: 640px) { .cct-round-head { width: 8rem; flex-shrink: 0; flex-direction: column; align-items: flex-start; justify-content: center; gap: 0.2rem; align-self: stretch; border-right: 1px solid var(--border-subtle); padding-right: 0.625rem; } }
  .cct-round-title { display: flex; align-items: center; gap: 0.35rem; font-size: 0.75rem; white-space: nowrap; }
  .cct-round-ic { display: inline-flex; width: 1.25rem; height: 1.25rem; align-items: center; justify-content: center; border-radius: 4px; background: var(--ink); color: var(--surface); }
  .cct-round-ic.is-charge { background: var(--auto-bg); color: var(--auto); }
  .cct-round-ic.is-burst { background: var(--accent-bright); color: var(--accent-ink); }
  .cct-rep { border-radius: 3px; background: var(--ink); padding: 1px 5px; font-size: 0.625rem; color: var(--surface); }
  .cct-round-meta { display: flex; gap: 0.375rem; font-size: 0.656rem; color: var(--ink-muted); white-space: nowrap; }
  @media (min-width: 640px) { .cct-round-meta { flex-direction: column; gap: 2px; padding-left: 1.6rem; } }
  .cct-round-meta b { font-weight: 600; color: var(--ink-secondary); }
  .cct-scroller { display: flex; min-width: 0; flex: 1; align-items: flex-start; gap: 0.25rem; overflow-x: auto; padding-bottom: 2px; }
  .cct-step-wrap { display: flex; flex-shrink: 0; align-items: flex-start; gap: 0.25rem; }
  .cct-bridge { display: flex; flex-direction: column; align-items: center; padding: 1.25rem 2px 0; user-select: none; }
  .cct-bridge-top { border-radius: 3px; border: 1px dashed color-mix(in srgb, var(--accent) 55%, transparent); background: color-mix(in srgb, var(--accent-bg) 30%, transparent); padding: 1px 5px; font-size: 9.5px; font-weight: 700; color: var(--ink-secondary); white-space: nowrap; }
  .cct-bridge-line { width: 2rem; border-top: 1px dashed var(--border-strong); margin: 4px 0; }
  .cct-bridge small { font-size: 9.5px; color: var(--ink-muted); }
  .cct-orb-cell { position: relative; display: flex; width: 4.5rem; flex-shrink: 0; flex-direction: column; align-items: center; text-align: center; user-select: none; }
  @media (min-width: 640px) { .cct-orb-cell { width: 5rem; } }
  .cct-drop-bar { position: absolute; top: 0.5rem; bottom: 0.5rem; z-index: 20; width: 2px; border-radius: 999px; background: var(--accent-bright); }
  .cct-drop-bar.is-l { left: -4px; }
  .cct-drop-bar.is-r { right: -4px; }
  .cct-orb-top { display: flex; height: 1rem; align-items: center; justify-content: center; gap: 3px; margin-bottom: 3px; font-size: 0.625rem; font-weight: 700; color: var(--ink-secondary); }
  .cct-orb-top small { font-weight: 600; color: var(--ink-muted); }
  .cct-off { font-style: normal; border-radius: 2px; border: 1px solid color-mix(in srgb, #4b83bd 35%, transparent); background: color-mix(in srgb, #4b83bd 12%, transparent); padding: 0 3px; font-size: 9px; font-weight: 600; }
  .cct-orb {
    position: relative; display: flex; width: 2.75rem; height: 2.75rem; align-items: center; justify-content: center;
    border-radius: 999px; border: 2px solid #4d7bb0; background: #1c232d; color: var(--ink-secondary); cursor: grab; transition: transform 0.1s ease;
  }
  .cct-orb.is-ult { border-color: #f2ca27; background: #1e2129; }
  .cct-orb.is-combo { border-color: #34d399; background: #182428; }
  .cct-orb.is-spec { border-color: #d97736; background: #281e19; color: #fdba74; }
  .cct-orb.is-hold { border-style: dashed; border-color: var(--border-strong); background: var(--surface-subtle); }
  .cct-orb.is-blocked { border-color: var(--danger); background: #261417; }
  .cct-orb.is-warn { border-color: var(--warn); background: #261d12; }
  .cct-orb.is-sel { box-shadow: 0 0 0 2.5px var(--accent-bright); transform: scale(1.06); }
  .cct-orb img { width: 1.5rem; height: 1.5rem; object-fit: contain; }
  .cct-orb-av { position: absolute; top: -4px; left: -4px; border-radius: 999px; box-shadow: 0 0 0 1px #14171d; }
  :global(.cct-orb-av-in) { width: 16px !important; height: 16px !important; border-radius: 999px !important; }
  .cct-orb-flag { position: absolute; top: -4px; right: -4px; display: inline-flex; width: 16px; height: 16px; align-items: center; justify-content: center; border-radius: 999px; color: #fff; }
  .cct-orb-flag.is-danger { background: var(--danger); }
  .cct-orb-flag.is-warn { background: var(--warn); }
  .cct-orb-lbl { width: 100%; margin-top: 4px; font-size: 0.6875rem; line-height: 1.2; font-weight: 700; color: var(--ink); }
  .cct-orb-note { display: inline-flex; max-width: 100%; align-items: center; justify-content: center; gap: 2px; margin-top: 2px; font-size: 0.625rem; color: var(--ink-muted); }
  .cct-orb-note img { width: 10px; height: 10px; object-fit: contain; flex-shrink: 0; }
  .cct-orb-note.is-danger { width: 100%; border-radius: 2px; background: var(--danger-bg); padding: 1px 3px; font-weight: 700; color: var(--danger); }
  .cct-orb-note.is-warn { width: 100%; border-radius: 2px; background: var(--warn-bg); padding: 1px 3px; font-weight: 700; color: var(--warn); }
</style>
