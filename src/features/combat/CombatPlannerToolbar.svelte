<script lang="ts">
  import {
    AlertCircle,
    ChevronDown,
    Loader2,
    Lock,
    RotateCcw,
    Sliders,
    Sparkles,
  } from "@lucide/svelte";
  import {
    COMBAT_CATALOG,
    GEAR_SCOPE_LABELS,
    PROGRESSION_SOURCE_LABELS,
    SCENARIO_MODE_LABELS,
    type CombatOverrideSummary,
    type CombatPlannerState,
    type GearScope,
    type ProgressionSource,
    type ScenarioMode,
    type TargetCount,
    type TierSolutionReport,
  } from "#lib/combat";
  import type { OperatorProfileEntry } from "#lib/profile";
  import {
    formatWan,
    OperatorAvatar,
    resolveEnemyAvatar,
    ResponsivePopover,
    SegmentedControl,
    SelectMenu,
    SquadPresetBrowser,
  } from "#ui/index";
  import FeaturedPresetBar from "./FeaturedPresetBar.svelte";

  const PROGRESSION_OPTIONS: readonly { value: ProgressionSource; label: string; title: string }[] = [
    { value: "roster", label: PROGRESSION_SOURCE_LABELS.roster, title: "读取干员名册中已录入的个人等级、专精与武器" },
    { value: "benchmark_01", label: PROGRESSION_SOURCE_LABELS.benchmark_01, title: "全员 0潜 + 武器0潜（毕业基质）+ 精四 Lv.90 全专三 + 精锻+3" },
    { value: "benchmark_56", label: PROGRESSION_SOURCE_LABELS.benchmark_56, title: "全员满潜 + 武器满潜（毕业基质）+ 精四 Lv.90 全专三 + 精锻+3" },
    { value: "custom", label: PROGRESSION_SOURCE_LABELS.custom, title: "按各干员卡片手动输入的干员潜能、武器潜能/基质与技能等级计算" },
  ];

  const GEAR_SCOPE_OPTIONS: readonly { value: GearScope; label: string; title: string }[] = [
    { value: "keep_weapons", label: GEAR_SCOPE_LABELS.keep_weapons, title: "保留当前武器不变，仅自动推荐 4 件金装与充能散件" },
    { value: "weapons_and_equips", label: GEAR_SCOPE_LABELS.weapons_and_equips, title: "武器与 4 件金装均自动推荐（手动锁定项除外）" },
    { value: "locked_only", label: GEAR_SCOPE_LABELS.locked_only, title: "保留全部武器与金装不变，仅计算排轴" },
  ];

  const SCENARIO_OPTIONS: readonly { value: ScenarioMode; label: string }[] = [
    { value: "sustained", label: SCENARIO_MODE_LABELS.sustained },
    { value: "hot_burst", label: SCENARIO_MODE_LABELS.hot_burst },
    { value: "timed", label: SCENARIO_MODE_LABELS.timed },
  ];

  const TARGET_COUNT_TIP = "仅统计主目标秒伤；多目标仅影响范围附着、连携回能与多目标天赋层数";

  const TARGET_COUNT_OPTIONS: readonly { value: string; label: string; title: string }[] = [
    { value: "1", label: "1", title: `1目标（单目标首领）。${TARGET_COUNT_TIP}` },
    { value: "2", label: "2", title: `2目标。${TARGET_COUNT_TIP}` },
    { value: "3", label: "3", title: `3目标。${TARGET_COUNT_TIP}` },
    { value: "4", label: "4", title: `4目标。${TARGET_COUNT_TIP}` },
  ];

  const TARGET_COUNT_MOBILE_OPTIONS: readonly { value: string; label: string; title: string }[] = [
    { value: "1", label: "1目标", title: TARGET_COUNT_TIP },
    { value: "2", label: "2目标", title: TARGET_COUNT_TIP },
    { value: "3", label: "3目标", title: TARGET_COUNT_TIP },
    { value: "4", label: "4目标", title: TARGET_COUNT_TIP },
  ];

  let {
    combatState,
    roster,
    activeSolution,
    resolvedMainControl,
    overrideSummary,
    isSolving,
    workerError,
    onSelectPreset,
    onChangeProgressionSource,
    onChangeGearScope,
    onChangeScenario,
    onChangeTimedSeconds,
    onChangePinnedMainControl,
    onSelectEnemy,
    onChangeTargetCount,
    onResetOverridesToAuto,
  }: {
    combatState: CombatPlannerState;
    roster?: Record<string, OperatorProfileEntry>;
    activeSolution: TierSolutionReport | null;
    resolvedMainControl: string;
    overrideSummary: CombatOverrideSummary;
    isSolving: boolean;
    workerError: string | null;
    onSelectPreset: (presetId: string) => void;
    onChangeProgressionSource: (source: ProgressionSource) => void;
    onChangeGearScope: (scope: GearScope) => void;
    onChangeScenario: (scenario: ScenarioMode) => void;
    onChangeTimedSeconds: (seconds: number) => void;
    onChangePinnedMainControl: (pinned: string | null) => void;
    onSelectEnemy: (enemyId: string) => void;
    onChangeTargetCount: (count: TargetCount) => void;
    onResetOverridesToAuto: () => void;
  } = $props();

  let showPresetBrowser = $state(false);
  let showMobileConfig = $state(false);
  let mainCtrlOpen = $state(false);
  let presetTriggerEl: HTMLButtonElement | null = $state(null);
  let timedDraft = $state("30");

  $effect(() => {
    timedDraft = String(combatState.timedSeconds);
  });

  const quickEnemyOptions = COMBAT_CATALOG.enemies.map((e) => ({
    value: e.id,
    label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${e.name}`,
    triggerLabel: e.name,
    icon: resolveEnemyAvatar(e.id),
  }));

  const isPinned = $derived(combatState.pinnedMainControl !== null);
  const targetCount = $derived<TargetCount>(combatState.target.targetCount ?? 1);

  function commitTimedDraft() {
    const parsed = Number(timedDraft);
    const clamped =
      Number.isFinite(parsed) && parsed > 0
        ? Math.max(3, Math.min(300, parsed))
        : combatState.timedSeconds;
    timedDraft = String(clamped);
    if (clamped !== combatState.timedSeconds) onChangeTimedSeconds(clamped);
  }
</script>

<section data-tour="combat-presets" class="cpt-root">
  <div class="cpt-row1">
    <FeaturedPresetBar
      activePresetId={combatState.presetId}
      browserOpen={showPresetBrowser}
      bind:triggerEl={presetTriggerEl}
      {onSelectPreset}
      onToggleBrowser={() => (showPresetBrowser = !showPresetBrowser)}
    />

    <SquadPresetBrowser
      bind:open={showPresetBrowser}
      mode="combat"
      anchorEl={presetTriggerEl}
      activePresetId={combatState.presetId}
      {roster}
      onSelectPreset={(preset) => {
        onSelectPreset(preset.id);
        showPresetBrowser = false;
      }}
    />

    {#if overrideSummary.count > 0}
      <div class="cpt-locks-desktop">
        <span class="cpt-lock-pill" title="当前已手动覆盖项：{overrideSummary.items.join(" / ")}">
          <span class="cpt-lock-count"><Lock size={10} />已锁 {overrideSummary.count} 项</span>
          <button
            type="button"
            class="cpt-lock-reset"
            title="将已锁定的 {overrideSummary.items.join("、")} 全部恢复为自动推荐"
            onclick={onResetOverridesToAuto}
          >
            <RotateCcw size={10} /><span>恢复自动</span>
          </button>
        </span>
      </div>
    {/if}

    <div class="cpt-mobile-strip">
      <div class="cpt-mob-metrics tabular-nums">
        <span class="cpt-mob-m">
          <small>实机</small>
          {#if activeSolution}
            <strong class="font-display-num">{formatWan(activeSolution.elapsedDps)}/s</strong>
          {:else}
            <span class="cpt-skel"></span>
          {/if}
        </span>
        <span class="cpt-slash">/</span>
        <span class="cpt-mob-m">
          <small>停表</small>
          {#if activeSolution}
            <strong class="font-display-num is-ok">{formatWan(activeSolution.combatDps)}/s</strong>
          {:else}
            <span class="cpt-skel"></span>
          {/if}
        </span>
        {#if overrideSummary.count > 0}
          <button type="button" class="cpt-mob-lock" onclick={onResetOverridesToAuto}>
            <Lock size={10} /><span>锁{overrideSummary.count}</span><RotateCcw size={10} />
          </button>
        {/if}
      </div>

      <button
        type="button"
        data-testid="mobile-combat-config-toggle"
        aria-label="展开战斗场景与配装设置"
        aria-expanded={showMobileConfig}
        class={["cpt-mob-toggle", showMobileConfig && "is-open"]}
        onclick={() => (showMobileConfig = !showMobileConfig)}
      >
        {#if isSolving}
          <span class="ef-spin"><Loader2 size={12} /></span>
        {:else}
          <Sliders size={12} />
        {/if}
        <span>{SCENARIO_MODE_LABELS[combatState.scenario]}{targetCount > 1 ? ` ${targetCount}目标` : ""}</span>
        <span class={["cpt-chev", showMobileConfig && "is-open"]}><ChevronDown size={12} /></span>
      </button>
    </div>
  </div>

  {#if showMobileConfig}
    <div class="cpt-mob-panel">
      <div class="cpt-mob-field">
        <span class="cpt-field-lbl">练度设定</span>
        <SegmentedControl
          value={combatState.progressionSource}
          options={PROGRESSION_OPTIONS}
          size="md"
          fullWidth
          ariaLabel="练度设定"
          onchange={onChangeProgressionSource}
        />
      </div>

      <div class="cpt-mob-field">
        <span class="cpt-field-lbl">战斗场景</span>
        <div class="cpt-scenario-row">
          <div class="cpt-flex-1">
            <SegmentedControl
              value={combatState.scenario}
              options={SCENARIO_OPTIONS}
              size="md"
              fullWidth
              ariaLabel="战斗场景模式"
              onchange={onChangeScenario}
            />
          </div>
          {#if combatState.scenario === "timed"}
            <label class="cpt-timed-box">
              <input
                type="number"
                min="3"
                max="300"
                step="1"
                aria-label="自定义限时秒数"
                value={timedDraft}
                oninput={(e) => {
                  const raw = (e.currentTarget as HTMLInputElement).value;
                  timedDraft = raw;
                  const parsed = Number(raw);
                  if (raw.trim() !== "" && Number.isFinite(parsed) && parsed >= 3 && parsed <= 300) {
                    onChangeTimedSeconds(parsed);
                  }
                }}
                onblur={commitTimedDraft}
              />
              <span>s</span>
            </label>
          {/if}
        </div>
      </div>

      <div class="cpt-mob-field">
        <span class="cpt-field-lbl is-auto"><Sparkles size={12} />自动配装范围</span>
        <SegmentedControl
          value={combatState.gearScope}
          options={GEAR_SCOPE_OPTIONS}
          size="md"
          fullWidth
          ariaLabel="自动配装范围"
          onchange={onChangeGearScope}
        />
      </div>

      <div class="cpt-mob-grid2">
        <div class="cpt-mob-field">
          <span class="cpt-field-lbl">靶场首领</span>
          <SelectMenu
            value={combatState.target.enemyId}
            options={quickEnemyOptions}
            ariaLabel="切换靶场首领"
            size="md"
            surface="subtle"
            class="cpt-w-full"
            onchange={onSelectEnemy}
          />
        </div>
        <div class="cpt-mob-field">
          <span class="cpt-field-lbl">驻场主控</span>
          <ResponsivePopover bind:open={mainCtrlOpen} title="驻场主控干员" panelClass="cpt-mc-panel">
            {#snippet trigger({ props })}
              <button
                {...props}
                type="button"
                aria-label="驻场主控干员"
                class={["cpt-mc-btn", isPinned ? "is-pinned" : "is-auto"]}
              >
                <span class="cpt-mc-inner">
                  {#if isPinned}<Lock size={12} />{:else}<Sparkles size={12} />{/if}
                  <span class="ef-trunc">{isPinned ? `锁定 ${combatState.pinnedMainControl}` : `自动 (${resolvedMainControl})`}</span>
                </span>
                <ChevronDown size={12} />
              </button>
            {/snippet}
            <button
              type="button"
              class={["ef-menu-item", !isPinned && "is-selected"]}
              onclick={() => { onChangePinnedMainControl(null); mainCtrlOpen = false; }}
            >
              <span class="cpt-mc-opt"><Sparkles size={13} />自动选主控</span>
              <span class="cpt-mc-sub">当前 {resolvedMainControl}</span>
            </button>
            <div class="cpt-mc-sep"></div>
            {#each combatState.squad as s, idx (idx)}
              {#if s.operatorName}
                {const active = $derived(combatState.pinnedMainControl === s.operatorName)}
                <button
                  type="button"
                  class={["ef-menu-item", active && "is-selected"]}
                  onclick={() => { onChangePinnedMainControl(s.operatorName); mainCtrlOpen = false; }}
                >
                  <span class="cpt-mc-opt"><OperatorAvatar name={s.operatorName} size="xs" />锁定 0{idx + 1} {s.operatorName}</span>
                  {#if active}<Lock size={12} />{/if}
                </button>
              {/if}
            {/each}
          </ResponsivePopover>
        </div>
      </div>

      <div class="cpt-mob-field">
        <span class="cpt-field-lbl">
          <span>目标数</span>
          <small class="cpt-field-hint">仅计主目标秒伤</small>
        </span>
        <SegmentedControl
          value={String(targetCount)}
          options={TARGET_COUNT_MOBILE_OPTIONS}
          size="md"
          fullWidth
          ariaLabel="敌方目标数量（仅统计主目标秒伤）"
          onchange={(v) => onChangeTargetCount(Number(v) as TargetCount)}
        />
      </div>
    </div>
  {/if}

  <div class="cpt-row2">
    <div class="cpt-group">
      <span class="cpt-lbl">练度</span>
      <SegmentedControl
        value={combatState.progressionSource}
        options={PROGRESSION_OPTIONS}
        ariaLabel="练度设定"
        onchange={onChangeProgressionSource}
      />
    </div>
    <span class="cpt-div" aria-hidden="true"></span>
    <div class="cpt-group">
      <span class="cpt-lbl">场景</span>
      <SegmentedControl
        value={combatState.scenario}
        options={SCENARIO_OPTIONS}
        ariaLabel="战斗场景模式"
        onchange={onChangeScenario}
      />
      {#if combatState.scenario === "timed"}
        <label class="cpt-timed-box cpt-timed-box--sm">
          <input
            type="number"
            min="3"
            max="300"
            step="1"
            aria-label="自定义限时秒数"
            value={timedDraft}
            oninput={(e) => {
              const raw = (e.currentTarget as HTMLInputElement).value;
              timedDraft = raw;
              const parsed = Number(raw);
              if (raw.trim() !== "" && Number.isFinite(parsed) && parsed >= 3 && parsed <= 300) {
                onChangeTimedSeconds(parsed);
              }
            }}
            onblur={commitTimedDraft}
            onkeydown={(e) => { if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur(); }}
          />
          <span>s</span>
        </label>
      {/if}
    </div>
    <span class="cpt-div" aria-hidden="true"></span>
    <div class="cpt-group">
      <span class="cpt-lbl">靶场</span>
      <SelectMenu
        value={combatState.target.enemyId}
        options={quickEnemyOptions}
        ariaLabel="切换靶场首领"
        surface="raised"
        class="cpt-enemy-sel"
        onchange={onSelectEnemy}
      />
      <span class="cpt-lbl cpt-lbl--sub" title={TARGET_COUNT_TIP}>目标数</span>
      <SegmentedControl
        value={String(targetCount)}
        options={TARGET_COUNT_OPTIONS}
        ariaLabel="敌方目标数量（仅统计主目标秒伤）"
        onchange={(v) => onChangeTargetCount(Number(v) as TargetCount)}
      />
    </div>
    <span class="cpt-div" aria-hidden="true"></span>
    <div class="cpt-group">
      <span class="cpt-lbl is-auto"><Sparkles size={10} />配装</span>
      <SegmentedControl
        value={combatState.gearScope}
        options={GEAR_SCOPE_OPTIONS}
        ariaLabel="自动配装范围"
        onchange={onChangeGearScope}
      />
    </div>
  </div>

  {#if workerError}
    <div role="alert" class="cpt-err">
      <AlertCircle size={14} />
      <span>{workerError}</span>
    </div>
  {/if}
</section>

<style>
  .cpt-root {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border);
    padding-bottom: 0.625rem;
  }
  .cpt-row1 {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  @media (min-width: 768px) {
    .cpt-row1 { flex-direction: row; align-items: center; justify-content: space-between; }
  }
  .cpt-locks-desktop { display: none; flex-shrink: 0; align-items: center; font-size: 0.6875rem; }
  @media (min-width: 768px) { .cpt-locks-desktop { display: inline-flex; } }
  .cpt-lock-pill {
    display: inline-flex;
    height: 1.75rem;
    align-items: center;
    overflow: hidden;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  .cpt-lock-count { display: inline-flex; align-items: center; gap: 0.25rem; padding: 0 0.5rem; font-weight: 700; }
  .cpt-lock-reset {
    display: inline-flex; height: 100%; align-items: center; gap: 0.25rem;
    border: 0; border-left: 1px solid color-mix(in srgb, var(--accent) 50%, transparent);
    background: color-mix(in srgb, var(--surface) 82%, transparent);
    padding: 0 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .cpt-lock-reset:hover { background: var(--surface); color: var(--ink); }
  .cpt-mobile-strip {
    display: flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    border-top: 1px solid var(--border-subtle); padding-top: 0.375rem;
  }
  @media (min-width: 768px) { .cpt-mobile-strip { display: none; } }
  .cpt-mob-metrics { display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.375rem; font-size: 0.6875rem; }
  .cpt-mob-m { display: inline-flex; align-items: baseline; gap: 0.25rem; }
  .cpt-mob-m small { font-size: 0.625rem; color: var(--ink-muted); }
  .cpt-mob-m strong { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .cpt-mob-m strong.is-ok { font-size: 0.75rem; color: var(--ok); }
  .cpt-slash { color: var(--border-strong); }
  .cpt-skel { display: inline-block; width: 2.75rem; height: 0.875rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 70%, transparent); }
  .cpt-mob-lock {
    display: inline-flex; height: 1.5rem; align-items: center; gap: 2px;
    border-radius: 4px; border: 1px solid var(--accent); background: var(--accent-bg);
    padding: 0 0.375rem; font-size: 0.625rem; font-weight: 700; color: var(--ink);
  }
  .cpt-mob-toggle {
    display: inline-flex; height: 1.875rem; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    padding: 0 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink); white-space: nowrap;
  }
  .cpt-mob-toggle.is-open { border-color: var(--ink); background: var(--ink); color: var(--surface); }
  .cpt-chev { display: inline-flex; transition: transform 0.14s ease; }
  .cpt-chev.is-open { transform: rotate(180deg); }
  .cpt-mob-panel {
    display: flex; flex-direction: column; gap: 0.5rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem;
  }
  @media (min-width: 768px) { .cpt-mob-panel { display: none; } }
  .cpt-mob-field { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .cpt-field-lbl { display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .cpt-field-lbl.is-auto { color: var(--auto); }
  .cpt-field-hint { margin-left: auto; font-size: 0.625rem; font-weight: 500; color: var(--ink-muted); }
  .cpt-scenario-row { display: flex; align-items: center; gap: 0.375rem; }
  .cpt-flex-1 { min-width: 0; flex: 1; }
  .cpt-mob-grid2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  :global(.cpt-w-full) { width: 100%; }
  .cpt-mc-btn {
    display: inline-flex; height: 2rem; width: 100%; align-items: center; justify-content: space-between;
    gap: 0.25rem; border-radius: 4px; padding: 0 0.5rem; font-size: 0.75rem; font-weight: 600; color: var(--ink);
  }
  .cpt-mc-btn.is-pinned { border: 1px solid var(--accent); background: var(--accent-bg); }
  .cpt-mc-btn.is-auto { border: 1px dashed var(--auto-border); background: var(--auto-bg); }
  .cpt-mc-inner { display: inline-flex; min-width: 0; align-items: center; gap: 0.25rem; }
  :global(.cpt-mc-panel) { width: 14rem; padding: 0.25rem; }
  .cpt-mc-opt { display: inline-flex; align-items: center; gap: 0.375rem; }
  .cpt-mc-sub { font-size: 0.656rem; color: var(--ink-muted); }
  .cpt-mc-sep { margin: 0.25rem 0; border-top: 1px solid var(--border-subtle); }
  .cpt-timed-box {
    display: inline-flex; height: 2rem; width: 4.25rem; flex-shrink: 0; align-items: center;
    justify-content: space-between; border-radius: 4px; border: 1px solid var(--border-strong);
    background: var(--surface); padding: 0 0.45rem; font-size: 0.6875rem; color: var(--ink-muted);
  }
  .cpt-timed-box--sm { height: 1.75rem; width: 4rem; padding: 0 0.375rem; }
  .cpt-timed-box input {
    width: 2.25rem; border: 0; background: transparent; text-align: right;
    font-family: var(--font-display); font-size: 0.75rem; font-weight: 700; color: var(--ink); outline: none;
  }
  .cpt-row2 { display: none; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.75rem; }
  @media (min-width: 768px) { .cpt-row2 { display: flex; } }
  .cpt-group { display: inline-flex; align-items: center; gap: 0.375rem; }
  .cpt-lbl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 2px; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .cpt-lbl.is-auto { font-weight: 600; color: var(--auto); }
  .cpt-lbl--sub { margin-left: 0.25rem; }
  .cpt-div { height: 0.875rem; width: 1px; background: var(--border); }
  :global(.cpt-enemy-sel) { max-width: 10.5rem; }
  .cpt-err {
    display: flex; align-items: center; gap: 0.375rem; border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    background: var(--danger-bg); padding: 0.375rem 0.625rem; font-size: 0.75rem; color: var(--danger);
  }
</style>
