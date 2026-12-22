<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    ArrowLeft,
    ArrowRight,
    ChevronLeft,
    ChevronRight,
    CopyPlus,
    Play,
    Trash2,
    X,
  } from "@lucide/svelte";
  import {
    CUE_CONDITION_LABELS,
    formatSpBars,
    getCombatOperator,
    HOLD_KIND_LABELS,
    resolveCueSkillIcon,
    resolveInterpolatedTriggerHint,
    SECTION_KIND_LABELS,
    type CueConditionKind,
    type CueInstructionReport,
    type HoldKind,
    type ProgramInstruction,
    type SlotLoadoutState,
  } from "#lib/combat";
  import { formatWan, OperatorAvatar, SelectMenu } from "#ui/index";

  const CUE_OPTIONS: readonly { value: CueConditionKind; label: string }[] = [
    { value: "on_ready", label: CUE_CONDITION_LABELS.on_ready },
    { value: "after_final_strike", label: CUE_CONDITION_LABELS.after_final_strike },
    { value: "at_inflict_stacks", label: CUE_CONDITION_LABELS.at_inflict_stacks },
    { value: "at_break_stacks", label: CUE_CONDITION_LABELS.at_break_stacks },
    { value: "inside_field", label: CUE_CONDITION_LABELS.inside_field },
    { value: "after_p2_open", label: CUE_CONDITION_LABELS.after_p2_open },
    { value: "immediate", label: CUE_CONDITION_LABELS.immediate },
  ];

  const HOLD_OPTIONS: readonly { value: HoldKind; label: string }[] = [
    { value: "max_stacks", label: HOLD_KIND_LABELS.max_stacks },
    { value: "pool_settle", label: HOLD_KIND_LABELS.pool_settle },
    { value: "custom_duration", label: HOLD_KIND_LABELS.custom_duration },
  ];

  let {
    cue,
    instruction,
    totalCues,
    squad,
    activeStance = null,
    dockedMobile = false,
    onSelectPrev,
    onSelectNext,
    onPlayFromCue,
    onMoveStep,
    onDuplicateStep,
    onDeleteStep,
    onPatchInstruction,
    onInspectOperator,
    onClose,
  }: {
    cue: CueInstructionReport;
    instruction?: ProgramInstruction;
    totalCues: number;
    squad: readonly SlotLoadoutState[];
    activeStance?: string | null;
    dockedMobile?: boolean;
    onSelectPrev: () => void;
    onSelectNext: () => void;
    onPlayFromCue: () => void;
    onMoveStep: (delta: -1 | 1) => void;
    onDuplicateStep: () => void;
    onDeleteStep: () => void;
    onPatchInstruction: (patch: Partial<ProgramInstruction>) => void;
    onInspectOperator?: (operatorIdOrName: string) => void;
    onClose: () => void;
  } = $props();

  let showPrimarySrc = $state(false);
  let showReactSrc = $state(false);
  let holdDraft = $state("1.5");

  $effect(() => {
    holdDraft = ((instruction?.holdMs ?? 1500) / 1000).toFixed(1);
  });

  const iconSrc = $derived(
    resolveCueSkillIcon(cue.operatorName, cue.action, cue.formId, cue.actionLabel)
  );
  const triggerRuleText = $derived(
    cue.action === "combo"
      ? resolveInterpolatedTriggerHint(
          getCombatOperator(cue.operatorId || cue.operatorName),
          undefined,
          activeStance
        )
      : cue.action === "ultimate_p2"
        ? "破晦阵内完成 2 次主控重击"
        : cue.action === "plunge"
          ? "古老图形水阵存在期间"
          : instruction && instruction.action !== "hold" && instruction.cue !== "on_ready"
            ? CUE_CONDITION_LABELS[instruction.cue]
            : null
  );

  function commitHoldDraft() {
    const curMs = instruction?.holdMs ?? 1500;
    const parsed = Number(holdDraft);
    const clampedMs =
      Number.isFinite(parsed) && parsed > 0
        ? Math.round(Math.max(200, Math.min(15000, parsed * 1000)))
        : curMs;
    holdDraft = (clampedMs / 1000).toFixed(1);
    if (clampedMs !== curMs) onPatchInstruction({ holdMs: clampedMs });
  }
</script>

<section aria-label="操作步骤详情" class={["csi-root", dockedMobile && "is-docked-mob"]}>
  <div class="csi-head">
    <div class="csi-head-l">
      <div class="csi-nav-pair">
        <button type="button" disabled={cue.programIndex <= 0} aria-label="检视上一步" onclick={onSelectPrev}><ChevronLeft size={14} /></button>
        <button type="button" disabled={cue.programIndex >= totalCues - 1} aria-label="检视下一步" onclick={onSelectNext}><ChevronRight size={14} /></button>
      </div>
      <span class="csi-step-num font-display-num">{cue.pressNumber != null ? `#${cue.pressNumber}` : "停手"}</span>
      {#if onInspectOperator && cue.action !== "hold"}
        <button type="button" class="csi-op-btn" onclick={() => onInspectOperator(cue.operatorId || cue.operatorName)}>
          <OperatorAvatar name={cue.operatorName} size="xs" />
          <img src={iconSrc} alt="" class="csi-sk-ic" />
          <span class="csi-title">{cue.operatorName} {cue.actionLabel}</span>
        </button>
      {:else}
        <span class="csi-op-btn is-static">
          <OperatorAvatar name={cue.operatorName} size="xs" />
          <img src={iconSrc} alt="" class="csi-sk-ic" />
          <span class="csi-title">{cue.operatorName} {cue.actionLabel}</span>
        </span>
      {/if}
      <span class="ef-badge">{SECTION_KIND_LABELS[cue.section]}</span>
      {#if cue.isOffField}<span class="ef-badge ef-badge--accent">后台脱手并发</span>{/if}
    </div>

    <div class="csi-head-r">
      <button type="button" class="ef-btn ef-btn--sm" onclick={onPlayFromCue}><Play size={12} />从此处播放</button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={cue.programIndex <= 0} title="前移一位" onclick={() => onMoveStep(-1)}><ArrowLeft size={13} /></button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={cue.programIndex >= totalCues - 1} title="后移一位" onclick={() => onMoveStep(1)}><ArrowRight size={13} /></button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" title="复制此步" onclick={onDuplicateStep}><CopyPlus size={13} /></button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon csi-del" title="删除此步" onclick={onDeleteStep}><Trash2 size={13} /></button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭检视栏" onclick={onClose}><X size={13} /></button>
    </div>
  </div>

  {#if cue.blockedReason}
    <div class="csi-alert is-danger"><AlertCircle size={14} /><span>无法施放：{cue.blockedReason}</span></div>
  {/if}
  {#if cue.coverageWarning}
    <div class="csi-alert is-warn"><AlertTriangle size={14} /><span>增益中断：{cue.coverageWarning}</span></div>
  {/if}

  <div class="csi-telemetry tabular-nums">
    <div class="csi-tel-items">
      <span>操作时间 <strong class="font-display-num">{(cue.pressElapsedMs / 1000).toFixed(2)}s - {(cue.releaseElapsedMs / 1000).toFixed(2)}s</strong></span>
      <span>停表时间 <strong class="font-display-num">{(cue.pressCombatMs / 1000).toFixed(2)}s</strong>{#if cue.cinematicMs > 0} <small>(播片时停 {(cue.cinematicMs / 1000).toFixed(2)}s)</small>{/if}</span>
      <span>技力 {formatSpBars(cue.spBefore)} → <strong>{formatSpBars(cue.spAfter)}</strong>{#if cue.spDeltaNote} <small>({cue.spDeltaNote})</small>{/if}</span>
      {#if cue.totalDamage > 0}
        <span>本步伤害 <strong class="font-display-num csi-dmg">{formatWan(cue.totalDamage)}</strong></span>
      {/if}
    </div>
    <div class="csi-ult-snaps">
      {#each squad as s, idx (idx)}
        {#if s.operatorName}
          <span class="csi-ult-chip">
            <OperatorAvatar name={s.operatorName} size="xs" />
            <span class="font-display-num">{Math.round(cue.ultPctAfter[idx] ?? 0)}%</span>
          </span>
        {/if}
      {/each}
    </div>
  </div>

  <div class="csi-tags-row">
    <div class="csi-badges">
      {#if triggerRuleText}<span class="csi-tag is-ok"><em>触发条件</em>{triggerRuleText}</span>{/if}
      {#if cue.cueBadge}<span class="csi-tag"><em>本步作用</em>{cue.cueBadge}</span>{/if}
      {#each cue.enemyBadges as b, bIdx (`eb-${bIdx}`)}<span class="ef-badge">{b}</span>{/each}
      {#each cue.coveredBuffs as bf, bfIdx (`cb-${bfIdx}`)}<span class="csi-tag is-accent">{bf}</span>{/each}
      {#if cue.slackMs > 0 && cue.slackMs < 9000}<span class="csi-slack">覆盖余量 {cue.slackMs}ms</span>{/if}
    </div>

    {#if instruction}
      <div class="csi-edit">
        {#if instruction.action === "hold"}
          <SelectMenu
            value={instruction.holdKind ?? "custom_duration"}
            options={HOLD_OPTIONS}
            ariaLabel="停手等待类型"
            surface="subtle"
            onchange={(holdKind) => onPatchInstruction({ holdKind })}
          />
          {#if (instruction.holdKind ?? "custom_duration") === "custom_duration"}
            <label class="csi-num-box">
              <input
                type="number"
                min="0.2"
                max="15"
                step="0.2"
                aria-label="停手等待秒数"
                value={holdDraft}
                oninput={(e) => {
                  holdDraft = (e.currentTarget as HTMLInputElement).value;
                  const p = Number(holdDraft);
                  if (Number.isFinite(p) && p >= 0.2 && p <= 15) onPatchInstruction({ holdMs: Math.round(p * 1000) });
                }}
                onblur={commitHoldDraft}
              />
              <span>秒</span>
            </label>
          {/if}
        {:else}
          <SelectMenu
            value={instruction.cue}
            options={CUE_OPTIONS}
            ariaLabel="施放时机"
            surface="subtle"
            onchange={(nextCue) =>
              onPatchInstruction({
                cue: nextCue,
                cueValue: nextCue === "at_inflict_stacks" || nextCue === "at_break_stacks" ? Math.max(1, instruction.cueValue || 4) : 0,
              })}
          />
          {#if instruction.cue === "at_inflict_stacks" || instruction.cue === "at_break_stacks"}
            <label class="csi-num-box">
              <input
                type="number"
                min="1"
                max="4"
                step="1"
                aria-label="目标层数"
                value={instruction.cueValue || 4}
                onchange={(e) => onPatchInstruction({ cueValue: Math.max(1, Math.min(4, Number((e.currentTarget as HTMLInputElement).value) || 4)) })}
              />
              <span>层</span>
            </label>
          {/if}
        {/if}
      </div>
    {/if}
  </div>

  {#each ([
    { brk: cue.primaryBreakdown, open: showPrimarySrc, toggle: () => (showPrimarySrc = !showPrimarySrc), k: "p" },
    { brk: cue.reactionBreakdown, open: showReactSrc, toggle: () => (showReactSrc = !showReactSrc), k: "r" },
  ] as const) as item (item.k)}
    {#if item.brk}
      {const brk = $derived(item.brk)}
      {const hasSrc = $derived(brk.dmgBonusSources.length > 0 || brk.ampSources.length > 0 || brk.vulnSources.length > 0 || brk.resSources.length > 0)}
      <div class="csi-brk tabular-nums">
        <div class="csi-brk-line">
          <div class="csi-brk-expr">
            <strong>{brk.hitLabel}</strong>
            {#if brk.isFixedTrueDmg}
              <span>{brk.atkFormulaNote}</span>
            {:else}
              <span>实战攻 <b>{Math.round(brk.runtimeAtk).toLocaleString()}</b></span>
              <em>x</em><span>倍率 <b>{(brk.skillMultiplier * 100).toFixed(0)}%</b></span>
              {#if brk.artsIntensityMult > 1.001}<em>x</em><span>技艺 <b>{brk.artsIntensityMult.toFixed(2)}</b></span>{/if}
              <em>x</em><span>暴击 <b>{brk.critMult.toFixed(2)}</b></span>
              <em>x</em><span>增伤 <b>{brk.dmgBonusMult.toFixed(2)}</b></span>
              {#if Math.abs(brk.ampMult - 1) > 0.001}<em>x</em><span>增幅 <b>{brk.ampMult.toFixed(2)}</b></span>{/if}
              <em>x</em><span>脆弱 <b>{brk.vulnMult.toFixed(2)}</b></span>
              {#if brk.staggerMult > 1.001}<em>x</em><span class="is-warn">失衡 {brk.staggerMult.toFixed(2)}</span>{/if}
              <em>x</em><span>防御 {brk.defMult.toFixed(2)}</span>
              <em>x</em><span>抗性 <b>{brk.resMult.toFixed(2)}</b></span>
            {/if}
          </div>
          <div class="csi-brk-r">
            <strong class="font-display-num">= {formatWan(brk.expectedDamage)}</strong>
            {#if hasSrc}
              <button type="button" class="ef-btn ef-btn--xs" onclick={item.toggle}>{item.open ? "收起来源" : "乘区来源"}</button>
            {/if}
          </div>
        </div>
        {#if item.open && hasSrc}
          <div class="csi-brk-src">
            {#if brk.dmgBonusSources.length > 0}<div>增伤：{brk.dmgBonusSources.join(" + ")}</div>{/if}
            {#if brk.ampSources.length > 0}<div>增幅：{brk.ampSources.join(" + ")}</div>{/if}
            {#if brk.vulnSources.length > 0}<div>脆弱：{brk.vulnSources.join(" + ")}</div>{/if}
            {#if brk.resSources.length > 0}<div>减抗：{brk.resSources.join(" + ")}</div>{/if}
          </div>
        {/if}
      </div>
    {/if}
  {/each}
</section>

<style>
  .csi-root {
    display: flex; flex-direction: column; gap: 0.5rem;
    border-radius: 6px; border: 1px solid color-mix(in srgb, var(--accent) 65%, transparent);
    background: var(--surface); padding: 0.625rem 0.75rem;
  }
  @media (max-width: 767px) {
    .csi-root.is-docked-mob {
      position: fixed; inset-inline: 0.5rem; bottom: calc(3.6rem + env(safe-area-inset-bottom) + 0.35rem);
      z-index: 30; max-height: 46dvh; overflow-y: auto; border-radius: 10px;
      border-color: var(--accent); box-shadow: var(--shadow-lg);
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
  .csi-op-btn:not(.is-static):hover { background: var(--surface-subtle); }
  .csi-sk-ic { width: 1.25rem; height: 1.25rem; border-radius: 999px; background: #252830; padding: 2px; object-fit: contain; }
  .csi-title { font-size: 0.875rem; font-weight: 700; }
  .csi-del { color: var(--danger); }
  .csi-alert { display: flex; align-items: center; gap: 0.4rem; border-radius: 4px; padding: 0.375rem 0.625rem; font-size: 0.75rem; font-weight: 600; }
  .csi-alert.is-danger { border: 1px solid color-mix(in srgb, var(--danger) 45%, transparent); background: var(--danger-bg); color: var(--danger); }
  .csi-alert.is-warn { border: 1px solid color-mix(in srgb, var(--warn) 45%, transparent); background: var(--warn-bg); color: var(--warn); }
  .csi-telemetry { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.75rem; color: var(--ink-secondary); }
  .csi-tel-items { display: flex; flex-wrap: wrap; gap: 0.25rem 0.75rem; }
  .csi-tel-items strong { color: var(--ink); }
  .csi-tel-items small { font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-dmg { font-size: 0.875rem; font-weight: 700; }
  .csi-ult-snaps { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .csi-ult-chip {
    display: inline-flex; align-items: center; gap: 0.25rem; border-radius: 4px;
    border: 1px solid var(--border-subtle); background: var(--surface-subtle);
    padding: 1px 5px; font-size: 0.625rem; font-weight: 700; color: var(--ink);
  }
  .csi-tags-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; border-top: 1px solid var(--border-subtle); padding-top: 0.45rem; font-size: 0.6875rem; }
  .csi-badges, .csi-edit { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; }
  .csi-tag { display: inline-flex; align-items: center; gap: 0.25rem; border-radius: 3px; background: var(--surface-subtle); padding: 2px 5px; font-size: 0.656rem; font-weight: 600; color: var(--ink); }
  .csi-tag em { font-style: normal; color: var(--ink-muted); }
  .csi-tag.is-ok { border: 1px solid color-mix(in srgb, var(--ok) 35%, transparent); background: var(--ok-bg); }
  .csi-tag.is-ok em { color: var(--ok); }
  .csi-tag.is-accent { background: color-mix(in srgb, var(--accent-bg) 65%, transparent); }
  .csi-slack { font-size: 0.625rem; color: var(--ok); }
  .csi-num-box {
    display: inline-flex; height: 1.75rem; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0 0.45rem; font-size: 0.625rem; color: var(--ink-muted);
  }
  .csi-num-box input { width: 2.25rem; border: 0; background: transparent; text-align: right; font-family: var(--font-display); font-size: 0.75rem; font-weight: 700; color: var(--ink); outline: none; }
  .csi-brk { border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 0.4rem 0.625rem; font-size: 0.6875rem; }
  .csi-brk-line { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem; }
  .csi-brk-expr { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem 0.4rem; color: var(--ink-secondary); }
  .csi-brk-expr strong { color: var(--ink); }
  .csi-brk-expr b { color: var(--ink); }
  .csi-brk-expr em { font-style: normal; color: var(--border-strong); }
  .csi-brk-expr .is-warn { font-weight: 600; color: var(--warn); }
  .csi-brk-r { display: flex; align-items: center; gap: 0.45rem; color: var(--ink); }
  .csi-brk-src { margin-top: 0.35rem; padding-top: 0.3rem; border-top: 1px solid var(--border-subtle); font-size: 0.625rem; color: var(--ink-secondary); display: flex; flex-direction: column; gap: 2px; }
</style>
