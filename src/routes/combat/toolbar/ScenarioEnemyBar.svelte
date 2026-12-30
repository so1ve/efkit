<script lang="ts">
  import { ChevronDown, Lock, RotateCcw, Sparkles } from "@lucide/svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { resolveEnemyAvatar } from "#lib/components/game/enemy-avatar";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import SelectMenu, { type SelectOption } from "#lib/components/ui/SelectMenu.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
  import type { ScenarioMode } from "#lib/domains/combat/api.gen";
  import { getCombatCatalog } from "#lib/domains/combat/catalog";
  import { DEFAULT_PICKUP_FOOTWORK_MS, sanitizeConditions } from "#lib/domains/combat/state";
  import type { TargetCount } from "#lib/domains/combat/types";
  import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getEnemyPicture } from "#lib/utils/assets/enemies";
  import { useCombatUi } from "../context";

  const SCENARIO_OPTIONS: readonly { value: ScenarioMode; label: string; title: string }[] = [
    { value: "sustained", label: "常态", title: "常态循环：从零能量起手求解可持续循环" },
    { value: "hot_burst", label: "爆发", title: "满能爆发：满能量 + 2 格技力起手，最大化窗口总伤" },
    { value: "timed", label: "限时", title: "限时挑战：最大化固定停表窗口内总伤" },
  ];

  const CONDITIONS = [
    ["enemyAttacks", "敌方周期攻击", "触发格挡与受击反击"],
    ["enableFinisher", "失衡穿插处决", "满失衡首次普攻替换为处决"],
    ["targetBelowHalfHp", "目标半血以下", "触发低血线增伤潜能"],
    ["allowTargetKill", "允许击杀触发", "触发击败回技与增益"],
    ["assumeOverheal", "友方满血溢疗", "生物辅助按溢疗 30% 减伤"],
  ] as const;

  const TARGET_TIP = "仅统计主目标秒伤；多目标仅影响范围附着、连携回能与多目标天赋层数";

  let {
    layout = "inline",
  }: {
    layout?: "inline" | "stacked";
  } = $props();

  const ui = useCombatUi();
  let mainCtrlOpen = $state(false);
  let targetPopOpen = $state(false);

  const stacked = $derived(layout === "stacked");
  const ctrlSize = $derived<"sm" | "md">(stacked ? "md" : "sm");
  const enemies = $derived(combatStore.catalogReady ? getCombatCatalog().enemies : []);
  const currentEnemy = $derived(
    enemies.find((e) => e.id === combatStore.state.target.enemyId) ?? enemies[0],
  );
  const currentEnemyPic = $derived(
    currentEnemy ? getEnemyPicture(resolveEnemyAvatar(currentEnemy.id)) : null,
  );
  const enemyOptions = $derived<readonly SelectOption<string>[]>(
    enemies.map((e) => ({
      value: e.id,
      label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${e.name}`,
      triggerLabel: e.name,
      picture: getEnemyPicture(resolveEnemyAvatar(e.id)),
    })),
  );
  const targetOptions = $derived(
    ([1, 2, 3, 4] as const).map((n) => ({
      value: String(n),
      label: `${n}目标`,
      title: `${n}目标。${TARGET_TIP}`,
    })),
  );
  const conditionCount = $derived(combatStore.activeConditionCount);
  const targetCount = $derived<TargetCount>(
    (combatStore.state.target.targetCount as TargetCount) ?? 1,
  );
  const isPinned = $derived(combatStore.state.pinnedMainControl !== null);
  const isHotBurst = $derived(combatStore.state.scenario === "hot_burst");
  const hasWindowInput = $derived(
    combatStore.state.scenario === "timed" || combatStore.state.scenario === "hot_burst",
  );
  const activeWindowSeconds = $derived(
    isHotBurst ? combatStore.state.hotBurstSeconds : combatStore.state.timedSeconds,
  );
  const pickupFootworkMs = $derived(
    combatStore.state.target.conditions.pickupFootworkMs ?? DEFAULT_PICKUP_FOOTWORK_MS,
  );
  const hasCustomTargetSettings = $derived(targetCount > 1 || conditionCount > 0);
  const footworkHint = `${OPERATOR_META[OPERATOR_ID.kay].name}武器/蜜饼与多利影子主控触碰耗时`;

  function setActiveWindowSeconds(next: number) {
    if (isHotBurst) {
      combatStore.setHotBurstSeconds(next);
    } else {
      combatStore.setTimedSeconds(next);
    }
  }
</script>

{#snippet targetPopoverBody()}
  <div class="seb-pop">
    <div class="seb-pop-sec">
      <span class="seb-pop-lbl">靶场首领与等级</span>
      <div class="seb-ctrl-row">
        <SelectMenu
          value={combatStore.state.target.enemyId}
          options={enemyOptions}
          ariaLabel="切换靶场首领"
          size="sm"
          surface="subtle"
          class="seb-flex-1"
          onchange={(id) => combatStore.setEnemy(id)}
        />
        <LevelInput
          value={combatStore.state.target.level}
          min={1}
          max={90}
          compact
          surface="subtle"
          ariaLabel="目标首领等级"
          onchange={(level) => combatStore.patchTarget({ level })}
        />
      </div>
    </div>

    <div class="seb-pop-sec seb-pop-sep">
      <div class="seb-pop-head" title={TARGET_TIP}>
        <span class="seb-pop-lbl">目标数量</span>
        <small class="seb-hint">仅计主目标秒伤</small>
      </div>
      <SegmentedControl
        value={String(targetCount)}
        options={targetOptions}
        size="sm"
        fullWidth
        ariaLabel="敌方目标数量（仅统计主目标秒伤）"
        onchange={(v) => combatStore.patchTarget({ targetCount: Number(v) as TargetCount })}
      />
    </div>

    <div class="seb-pop-sec seb-pop-sep">
      <div class="seb-pop-head">
        <span class="seb-pop-lbl">场景条件</span>
        {#if conditionCount > 0}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--ghost"
            onclick={() => combatStore.patchTarget({ conditions: sanitizeConditions() })}
          >
            <RotateCcw size={11} /><span>重置</span>
          </button>
        {/if}
      </div>
      <div class="seb-cond-list">
        {#each CONDITIONS as [key, label, hint] (key)}
          <label class="seb-condition">
            <span>{label}<small>{hint}</small></span>
            <Switch
              ariaLabel={label}
              checked={combatStore.state.target.conditions[key]}
              onchange={(checked) => combatStore.patchTarget({ conditions: { [key]: checked } })}
            />
          </label>
        {/each}
        <div class="seb-condition seb-condition--num">
          <span>走位拾取耗时<small>{footworkHint}</small></span>
          <UnitNumberInput
            value={pickupFootworkMs}
            min={0}
            max={5000}
            integer
            suffix="ms"
            surface="raised"
            displayNum
            commitMode="immediate"
            ariaLabel="走位拾取耗时"
            class="seb-ms-box"
            inputClass="seb-ms-in"
            onchange={(ms) => combatStore.patchTarget({ conditions: { pickupFootworkMs: ms } })}
          />
        </div>
      </div>
    </div>
  </div>
{/snippet}

<div class={["seb-root", stacked ? "is-stacked" : "is-inline"]}>
  <div class="seb-group">
    <span class="seb-lbl">{stacked ? "战斗场景" : "场景"}</span>
    <div class="seb-ctrl-row">
      <div class={stacked ? "seb-flex-1" : ""}>
        <SegmentedControl
          value={combatStore.state.scenario}
          options={SCENARIO_OPTIONS}
          size={ctrlSize}
          fullWidth={stacked}
          ariaLabel="战斗场景模式"
          onchange={(next) => {
            ui.selectedStepIndex = null;
            combatStore.setScenario(next);
          }}
        />
      </div>
      {#if hasWindowInput}
        {#key combatStore.state.scenario}
          <UnitNumberInput
            value={activeWindowSeconds}
            min={3}
            max={300}
            integer
            suffix="s"
            size={ctrlSize}
            surface="raised"
            displayNum
            commitMode="immediate"
            ariaLabel={isHotBurst ? "满能爆发窗口秒数" : "自定义限时秒数"}
            title={isHotBurst
              ? "2 格技力 + 满终结技进战，最大化设定停表窗口内总伤（3–300s）"
              : "自定义限时挑战停表秒数（3–300s）"}
            class={stacked ? "seb-timed" : "seb-timed seb-timed--sm"}
            inputClass="seb-num-in"
            onchange={setActiveWindowSeconds}
          />
        {/key}
      {/if}
    </div>
  </div>

  <div class="seb-group">
    {#if stacked}
      <span class="seb-lbl">靶场与条件</span>
    {/if}
    <ResponsivePopover
      bind:open={targetPopOpen}
      title="靶场与战斗条件"
      showDesktopHeader
      align="end"
      panelClass="seb-target-panel"
    >
      {#snippet trigger({ props })}
        <button
          {...props}
          type="button"
          data-testid="target-conditions-trigger"
          class={[
            "seb-target-btn tabular-nums",
            stacked && "is-stacked",
            hasCustomTargetSettings && "is-active",
          ]}
          title="点击切换靶场首领、等级、目标数量与战斗条件"
        >
          <span class="seb-target-main">
            {#if currentEnemyPic}
              <EnhancedImg picture={currentEnemyPic} alt="" class="seb-enemy-ic" />
            {/if}
            <span class="ef-trunc seb-enemy-name">{currentEnemy?.name ?? "标准测伤靶"}</span>
            <span class="seb-lv">Lv.{combatStore.state.target.level}</span>
            {#if targetCount > 1}
              <span class="seb-pill">{targetCount}目标</span>
            {/if}
            {#if conditionCount > 0}
              <span class="seb-pill">{conditionCount}条件</span>
            {/if}
          </span>
          <ChevronDown size={12} class="seb-chev" />
        </button>
      {/snippet}
      {@render targetPopoverBody()}
    </ResponsivePopover>
  </div>

  {#if stacked}
    <div class="seb-group">
      <span class="seb-lbl">驻场主控</span>
      <ResponsivePopover bind:open={mainCtrlOpen} title="驻场主控干员" panelClass="seb-mc-panel">
        {#snippet trigger({ props })}
          <button {...props} type="button" aria-label="驻场主控干员" class={["seb-mc-btn", isPinned && "ef-state--locked"]}>
            <span class="seb-mc-inner">
              {#if isPinned}<Lock size={12} />{/if}
              <span class="ef-trunc">{isPinned ? `锁定 ${combatStore.mainControlName}` : `自动 (${combatStore.mainControlName})`}</span>
            </span>
            <ChevronDown size={12} />
          </button>
        {/snippet}
        <button type="button" class={["ef-menu-item", !isPinned && "is-selected"]} onclick={() => { combatStore.setPinnedMainControl(null); mainCtrlOpen = false; }}>
          <span class="seb-mc-opt"><Sparkles size={13} />自动选主控</span>
          <small class="seb-mc-sub">当前 {combatStore.mainControlName}</small>
        </button>
        <div class="seb-mc-sep"></div>
        {#each combatStore.resolvedSquad as s, idx (idx)}
          {const active = $derived(combatStore.state.pinnedMainControl === s.operatorId)}
          <button type="button" class={["ef-menu-item", active && "is-selected"]} onclick={() => { combatStore.setPinnedMainControl(s.userInput.operatorId); mainCtrlOpen = false; }}>
            <span class="seb-mc-opt"><OperatorAvatar name={s.operatorId} size="xs" />锁定 0{idx + 1} {OPERATOR_META[s.operatorId].name}</span>
            {#if active}<Lock size={12} />{/if}
          </button>
        {/each}
      </ResponsivePopover>
    </div>
  {/if}
</div>

<style>
  .seb-root.is-inline { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem 0.65rem; }
  .seb-root.is-stacked { display: flex; flex-direction: column; gap: 0.55rem; }
  .seb-root.is-inline .seb-group { display: inline-flex; align-items: center; gap: 0.375rem; }
  .seb-root.is-stacked .seb-group { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .seb-ctrl-row { display: flex; align-items: center; gap: 0.375rem; }
  .seb-flex-1 { min-width: 0; flex: 1; }
  .seb-lbl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .seb-root.is-stacked .seb-lbl { font-weight: 600; color: var(--ink-secondary); }
  .seb-hint { font-size: 0.625rem; font-weight: 500; color: var(--ink-muted); }
  :global(.seb-timed) { width: 4.25rem; border-color: var(--border-strong); }
  :global(.seb-timed--sm) { width: 3.85rem; padding: 0 0.35rem; }
  :global(.seb-num-in) { width: 2.1rem; font-weight: 700; }

  .seb-target-btn {
    display: inline-flex; height: 1.75rem; max-width: 17.5rem; align-items: center; justify-content: space-between;
    gap: 0.35rem; border-radius: var(--radius-sm); border: 1px solid var(--border);
    background: var(--surface-subtle); padding: 0 0.45rem; font-size: 0.72rem; font-weight: 600; color: var(--ink);
    cursor: pointer; white-space: nowrap;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .seb-target-btn.is-stacked { width: 100%; max-width: none; height: 2.125rem; }
  .seb-target-btn:hover { border-color: var(--border-strong); background: var(--surface-raised); }
  .seb-target-btn.is-active {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface));
  }
  .seb-target-main { display: inline-flex; min-width: 0; align-items: center; gap: 0.3rem; }
  :global(.seb-enemy-ic) {
    width: 1.05rem; height: 1.05rem; flex-shrink: 0; border-radius: var(--radius-xs);
    object-fit: cover; background: var(--surface);
  }
  .seb-enemy-name { max-width: 7.5rem; }
  .seb-target-btn.is-stacked .seb-enemy-name { max-width: none; }
  .seb-lv { flex-shrink: 0; font-size: 0.6875rem; color: var(--ink-secondary); }
  .seb-pill {
    flex-shrink: 0; border-radius: var(--radius-xs);
    background: var(--accent-bg); color: var(--ink);
    padding: 0.06rem 0.28rem; font-size: 0.625rem; font-weight: 700; line-height: 1.25;
  }
  :global(.seb-chev) { flex-shrink: 0; color: var(--ink-muted); }

  :global(.seb-target-panel) { width: min(20.5rem, calc(100vw - 1rem)); }
  .seb-pop { display: flex; flex-direction: column; gap: 0.6rem; }
  .seb-pop-sec { display: flex; flex-direction: column; gap: 0.35rem; }
  .seb-pop-sep { padding-top: 0.55rem; border-top: 1px solid var(--border-subtle); }
  .seb-pop-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .seb-pop-lbl { font-size: 0.72rem; font-weight: 700; color: var(--ink); }
  .seb-cond-list { display: flex; flex-direction: column; gap: 0.1rem; }
  .seb-condition {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    min-height: 2.65rem; padding: 0.3rem 0.45rem; border-radius: var(--radius-sm);
    color: var(--ink); font-size: 0.78rem; font-weight: 600; cursor: pointer;
  }
  .seb-condition:hover, .seb-condition:focus-within { background: var(--surface-subtle); }
  .seb-condition small { display: block; color: var(--ink-secondary); font-size: 0.656rem; font-weight: 400; }
  .seb-condition--num { cursor: default; }
  :global(.seb-ms-box) { width: 4.85rem; border-color: var(--border-strong); padding: 0 0.375rem; }
  :global(.seb-ms-in) { width: 3rem; font-weight: 700; }

  .seb-mc-btn {
    display: inline-flex; height: 2rem; width: 100%; align-items: center; justify-content: space-between;
    gap: 0.25rem; border-width: 1px; border-radius: var(--radius-sm);
    padding: 0 0.5rem; font-size: 0.75rem; font-weight: 600; color: var(--ink);
  }
  .seb-mc-btn:not(.ef-state--locked) {
    border-style: solid; border-color: var(--border); background: var(--surface-subtle);
  }
  .seb-mc-btn:hover:not(.ef-state--locked) { border-color: var(--border-strong); background: var(--surface-raised); }
  .seb-mc-inner { display: inline-flex; min-width: 0; align-items: center; gap: 0.25rem; }
  :global(.seb-mc-panel) { width: 14rem; padding: 0.25rem; }
  .seb-mc-opt { display: inline-flex; align-items: center; gap: 0.375rem; }
  .seb-mc-sub { font-size: 0.656rem; color: var(--ink-muted); }
  .seb-mc-sep { margin: 0.25rem 0; border-top: 1px solid var(--border-subtle); }
</style>
