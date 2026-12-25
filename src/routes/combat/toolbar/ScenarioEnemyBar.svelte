<script lang="ts">
  import { ChevronDown, Lock, Sparkles } from "@lucide/svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { resolveEnemyAvatar } from "#lib/components/game/enemy-avatar";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import SelectMenu, { type SelectOption } from "#lib/components/ui/SelectMenu.svelte";
  import type { ScenarioMode } from "#lib/domains/combat/api.gen";
  import { getCombatCatalog, SCENARIO_MODE_LABELS } from "#lib/domains/combat/catalog";
  import { DEFAULT_PICKUP_FOOTWORK_MS, sanitizeConditions } from "#lib/domains/combat/state";
  import type { TargetCount } from "#lib/domains/combat/types";
  import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getEnemyPicture } from "#lib/utils/assets/enemies";
  import { clampInt } from "#lib/utils/math";
  import { useCombatUi } from "../context";

  const SCENARIO_OPTIONS: readonly { value: ScenarioMode; label: string }[] = [
    { value: "sustained", label: SCENARIO_MODE_LABELS.sustained },
    { value: "hot_burst", label: SCENARIO_MODE_LABELS.hot_burst },
    { value: "timed", label: SCENARIO_MODE_LABELS.timed },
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
  let editingTimed = $state<string | null>(null);
  let editingFootwork = $state<string | null>(null);
  let mainCtrlOpen = $state(false);

  const stacked = $derived(layout === "stacked");
  const ctrlSize = $derived<"sm" | "md">(stacked ? "md" : "sm");
  const enemyOptions = $derived<readonly SelectOption<string>[]>(
    combatStore.catalogReady
      ? getCombatCatalog().enemies.map((e) => ({
          value: e.id,
          label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${e.name}`,
          triggerLabel: e.name,
          picture: getEnemyPicture(resolveEnemyAvatar(e.id)),
        }))
      : [],
  );
  const targetOptions = $derived(
    ([1, 2, 3, 4] as const).map((n) => ({
      value: String(n),
      label: stacked ? `${n}目标` : String(n),
      title: `${n}目标。${TARGET_TIP}`,
    })),
  );
  const conditionCount = $derived(combatStore.activeConditionCount);
  const targetCount = $derived<TargetCount>((combatStore.state.target.targetCount as TargetCount) ?? 1);
  const isPinned = $derived(combatStore.state.pinnedMainControl !== null);
  const isHotBurst = $derived(combatStore.state.scenario === "hot_burst");
  const hasWindowInput = $derived(
    combatStore.state.scenario === "timed" || combatStore.state.scenario === "hot_burst",
  );
  const activeWindowSeconds = $derived(
    isHotBurst ? combatStore.state.hotBurstSeconds : combatStore.state.timedSeconds,
  );
  const timedValue = $derived(editingTimed ?? String(activeWindowSeconds));
  const pickupFootworkMs = $derived(
    combatStore.state.target.conditions.pickupFootworkMs ?? DEFAULT_PICKUP_FOOTWORK_MS,
  );
  const footworkValue = $derived(editingFootwork ?? String(pickupFootworkMs));
  const footworkHint = `${OPERATOR_META[OPERATOR_ID.kay].name}武器/蜜饼与多利影子主控触碰耗时`;

  function setActiveWindowSeconds(next: number) {
    if (isHotBurst) {
      combatStore.setHotBurstSeconds(next);
    } else {
      combatStore.setTimedSeconds(next);
    }
  }

  function onTimedInput(raw: string) {
    editingTimed = raw;
    const parsed = Number(raw);
    if (raw.trim() !== "" && Number.isFinite(parsed) && parsed >= 3 && parsed <= 300) {
      setActiveWindowSeconds(Math.round(parsed));
    }
  }

  function commitTimed() {
    if (editingTimed === null) return;
    const clamped = clampInt(editingTimed, 3, 300, activeWindowSeconds);
    if (clamped !== activeWindowSeconds) setActiveWindowSeconds(clamped);
    editingTimed = null;
  }

  function setPickupFootworkMs(next: number) {
    combatStore.patchTarget({ conditions: { pickupFootworkMs: next } });
  }

  function onFootworkInput(raw: string) {
    editingFootwork = raw;
    const parsed = Number(raw);
    if (raw.trim() !== "" && Number.isFinite(parsed) && parsed >= 0 && parsed <= 5000) {
      setPickupFootworkMs(Math.round(parsed));
    }
  }

  function commitFootwork() {
    if (editingFootwork === null) return;
    const clamped = clampInt(editingFootwork, 0, 5000, pickupFootworkMs);
    if (clamped !== pickupFootworkMs) setPickupFootworkMs(clamped);
    editingFootwork = null;
  }
</script>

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
            editingTimed = null;
            ui.selectedStepIndex = null;
            combatStore.setScenario(next);
          }}
        />
      </div>
      {#if hasWindowInput}
        <label
          class={["seb-timed", !stacked && "seb-timed--sm"]}
          title={isHotBurst
            ? "2 格技力 + 满终结技进战，最大化设定停表窗口内总伤（3–300s）"
            : "自定义限时挑战停表秒数（3–300s）"}
        >
          <input
            type="number"
            min="3"
            max="300"
            step="1"
            aria-label={isHotBurst ? "满能爆发窗口秒数" : "自定义限时秒数"}
            value={timedValue}
            oninput={(e) => onTimedInput((e.currentTarget as HTMLInputElement).value)}
            onblur={commitTimed}
            onkeydown={(e) => { if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur(); }}
          />
          <span>s</span>
        </label>
      {/if}
    </div>
  </div>

  {#if !stacked}<span class="seb-div" aria-hidden="true"></span>{/if}

  <div class="seb-group">
    <span class="seb-lbl">{stacked ? "靶场首领与等级" : "靶场"}</span>
    <div class="seb-ctrl-row">
      <SelectMenu
        value={combatStore.state.target.enemyId}
        options={enemyOptions}
        ariaLabel="切换靶场首领"
        size={ctrlSize}
        surface={stacked ? "subtle" : "raised"}
        class={stacked ? "seb-flex-1" : "seb-enemy-sel"}
        onchange={(id) => combatStore.setEnemy(id)}
      />
      <LevelInput
        value={combatStore.state.target.level}
        min={1}
        max={90}
        compact
        surface={stacked ? "subtle" : "raised"}
        ariaLabel="目标首领等级"
        onchange={(level) => combatStore.patchTarget({ level })}
      />
    </div>
  </div>

  <div class="seb-group">
    <span class="seb-lbl" title={TARGET_TIP}>
      <span>目标数</span>
      {#if stacked}<small class="seb-hint">仅计主目标秒伤</small>{/if}
    </span>
    <div class="seb-ctrl-row">
      <div class={stacked ? "seb-flex-1" : ""}>
        <SegmentedControl
          value={String(targetCount)}
          options={targetOptions}
          size={ctrlSize}
          fullWidth={stacked}
          ariaLabel="敌方目标数量（仅统计主目标秒伤）"
          onchange={(v) => combatStore.patchTarget({ targetCount: Number(v) as TargetCount })}
        />
      </div>
      <ResponsivePopover title="场景条件" showDesktopHeader align="end" panelClass="seb-conditions-panel">
        {#snippet trigger({ props })}
          <button
            {...props}
            type="button"
            class={["ef-btn seb-conditions-btn", !stacked && "ef-btn--sm", conditionCount > 0 && "is-active"]}
          >
            条件{#if conditionCount}<span class="seb-count">{conditionCount}</span>{/if}<ChevronDown size={12} />
          </button>
        {/snippet}
        {#each CONDITIONS as [key, label, hint] (key)}
          <label class="seb-condition">
            <span>{label}<small>{hint}</small></span>
            <input
              type="checkbox"
              aria-label={label}
              checked={combatStore.state.target.conditions[key]}
              onchange={(event) => combatStore.patchTarget({ conditions: { [key]: event.currentTarget.checked } })}
            />
          </label>
        {/each}
        <label class="seb-condition seb-condition--num">
          <span>走位拾取耗时<small>{footworkHint}</small></span>
          <span class="seb-footwork-ctrl">
            <span class="seb-ms-box">
              <input
                type="number"
                min="0"
                max="5000"
                step="1"
                aria-label="走位拾取耗时"
                value={footworkValue}
                oninput={(e) => onFootworkInput((e.currentTarget as HTMLInputElement).value)}
                onblur={commitFootwork}
                onkeydown={(e) => { if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur(); }}
              />
              <small>ms</small>
            </span>
          </span>
        </label>
        {#if conditionCount}
          <div class="seb-reset">
            <button
              type="button"
              class="ef-btn ef-btn--sm"
              onclick={() => {
                editingFootwork = null;
                combatStore.patchTarget({ conditions: sanitizeConditions() });
              }}
            >
              重置
            </button>
          </div>
        {/if}
      </ResponsivePopover>
    </div>
  </div>

  {#if stacked}
    <div class="seb-group">
      <span class="seb-lbl">驻场主控</span>
      <ResponsivePopover bind:open={mainCtrlOpen} title="驻场主控干员" panelClass="seb-mc-panel">
        {#snippet trigger({ props })}
          <button {...props} type="button" aria-label="驻场主控干员" class={["seb-mc-btn", isPinned ? "is-pinned" : "is-auto"]}>
            <span class="seb-mc-inner">
              {#if isPinned}<Lock size={12} />{:else}<Sparkles size={12} />{/if}
              <span class="ef-trunc">{isPinned ? `锁定 ${combatStore.mainControlName}` : `自动 (${combatStore.mainControlName})`}</span>
            </span>
            <ChevronDown size={12} />
          </button>
        {/snippet}
        <button type="button" class={["ef-menu-item", !isPinned && "is-selected--auto"]} onclick={() => { combatStore.setPinnedMainControl(null); mainCtrlOpen = false; }}>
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
  .seb-root.is-inline { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.625rem; }
  .seb-root.is-stacked { display: flex; flex-direction: column; gap: 0.5rem; }
  .seb-root.is-inline .seb-group { display: inline-flex; align-items: center; gap: 0.375rem; }
  .seb-root.is-stacked .seb-group { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .seb-ctrl-row { display: flex; align-items: center; gap: 0.375rem; }
  .seb-flex-1 { min-width: 0; flex: 1; }
  .seb-lbl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .seb-root.is-stacked .seb-lbl { font-weight: 600; color: var(--ink-secondary); }
  .seb-hint { margin-left: auto; font-size: 0.625rem; font-weight: 500; color: var(--ink-muted); }
  .seb-div { height: 0.875rem; width: 1px; background: var(--border); }
  :global(.seb-enemy-sel) { max-width: 10.5rem; }
  .seb-timed {
    display: inline-flex; height: 2rem; width: 4.25rem; flex-shrink: 0; align-items: center; justify-content: space-between;
    border-radius: 4px; border: 1px solid var(--border-strong); background: var(--surface); padding: 0 0.45rem; font-size: 0.6875rem; color: var(--ink-muted);
  }
  .seb-timed--sm { height: 1.75rem; width: 4rem; padding: 0 0.375rem; }
  .seb-timed input {
    width: 2.25rem; border: 0; background: transparent; text-align: right;
    font-family: var(--font-display); font-size: 0.75rem; font-weight: 700; color: var(--ink); outline: none;
  }
  .seb-conditions-btn { min-width: 4.5rem; flex-shrink: 0; }
  .seb-count { display: inline-flex; align-items: center; gap: 0.25rem; }
  .seb-count::before { content: ""; width: 2px; height: 2px; border-radius: 50%; background: currentColor; }
  .seb-conditions-btn.is-active { background: var(--accent-bg); border-color: var(--accent); color: var(--ink); font-weight: 600; }
  :global(.seb-conditions-panel) { width: min(18rem, calc(100vw - 1rem)); }
  .seb-condition {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    min-height: 3rem; padding: 0.375rem 0.5rem; border-radius: var(--radius-sm);
    color: var(--ink); font-size: 0.8125rem; font-weight: 600; cursor: pointer;
  }
  .seb-condition:hover, .seb-condition:focus-within { background: var(--surface-subtle); }
  .seb-condition small { display: block; color: var(--ink-secondary); font-size: 0.6875rem; font-weight: 400; }
  .seb-condition input[type="checkbox"] { width: 1rem; height: 1rem; flex-shrink: 0; accent-color: var(--accent); cursor: pointer; }
  .seb-condition--num { cursor: default; }
  .seb-footwork-ctrl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem; }
  .seb-ms-box {
    display: inline-flex; height: 1.75rem; width: 4.85rem; align-items: center; justify-content: space-between;
    border-radius: 4px; border: 1px solid var(--border-strong); background: var(--surface); padding: 0 0.375rem;
  }
  .seb-ms-box input {
    width: 3rem; border: 0; background: transparent; text-align: right;
    font-family: var(--font-display); font-size: 0.75rem; font-weight: 700; color: var(--ink); outline: none;
  }
  .seb-ms-box small { display: inline; font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); }
  .seb-condition input[type="checkbox"]:focus-visible, .seb-ms-box:focus-within, .seb-conditions-btn:focus-visible, .seb-reset button:focus-visible {
    outline: 2px solid var(--accent); outline-offset: 2px;
  }
  .seb-reset { display: flex; justify-content: flex-end; border-top: 1px solid var(--border-subtle); padding: 0.375rem 0.5rem 0; }
  .seb-mc-btn {
    display: inline-flex; height: 2rem; width: 100%; align-items: center; justify-content: space-between;
    gap: 0.25rem; border-radius: 4px; padding: 0 0.5rem; font-size: 0.75rem; font-weight: 600; color: var(--ink);
  }
  .seb-mc-btn.is-pinned { border: 1px solid var(--accent); background: var(--accent-bg); }
  .seb-mc-btn.is-auto { border: 1px dashed var(--auto-border); background: var(--auto-bg); }
  .seb-mc-inner { display: inline-flex; min-width: 0; align-items: center; gap: 0.25rem; }
  :global(.seb-mc-panel) { width: 14rem; padding: 0.25rem; }
  .seb-mc-opt { display: inline-flex; align-items: center; gap: 0.375rem; }
  .seb-mc-sub { font-size: 0.656rem; color: var(--ink-muted); }
  .seb-mc-sep { margin: 0.25rem 0; border-top: 1px solid var(--border-subtle); }
</style>
