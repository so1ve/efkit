<script lang="ts">
  import { ChevronDown, Sparkles } from "@lucide/svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl, { type SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import type { GearScope } from "#lib/domains/combat/api.gen";
  import type {
    ProgressionSource,
    RosterStage,
    WeaponPoolMode,
  } from "#lib/domains/combat/types";
  import {
    GEAR_SCOPE_LABELS,
    ROSTER_STAGE_SHORT_LABELS,
    WEAPON_POOL_LABELS,
  } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import AutoConsumablesPopover from "./AutoConsumablesPopover.svelte";

  const PROGRESSION_OPTIONS: readonly SegmentedOption<ProgressionSource>[] = [
    {
      value: "roster",
      label: "我的名册",
      title: "读取干员名册与武器库中的个人潜能、等级、专精与武器",
    },
    {
      value: "benchmark_01",
      label: "0+1",
      title: "0+1 基准：全员 0潜 + 武器0潜（毕业基质）+ 精四 Lv.90 全专三 + 精锻+3",
    },
    {
      value: "benchmark_56",
      label: "5+6",
      title: "5+6 满配：全员满潜 + 武器满潜（毕业基质）+ 精四 Lv.90 全专三 + 精锻+3",
    },
    {
      value: "protocol_lv85",
      label: "85试用",
      title: "破碎协议 85级试用基准：全员 0潜 Lv.85 全9级技能 + 武器 Lv.85 0潜毕业基质 + 精锻+3",
    },
    {
      value: "custom",
      label: "自定义",
      title: "按各干员卡片手动输入的潜能、词条与技能等级计算",
    },
  ];

  const GEAR_SCOPE_OPTIONS: readonly SegmentedOption<GearScope>[] = [
    {
      value: "keep_weapons",
      label: GEAR_SCOPE_LABELS.keep_weapons,
      title: "保留当前武器不变，仅自动推荐 4 件金装与充能散件",
    },
    {
      value: "weapons_and_equips",
      label: GEAR_SCOPE_LABELS.weapons_and_equips,
      title: "武器与 4 件金装均自动推荐（手动锁定项除外）",
    },
    {
      value: "locked_only",
      label: GEAR_SCOPE_LABELS.locked_only,
      title: "保留全部武器与金装不变，仅计算排轴",
    },
  ];

  const WEAPON_POOL_OPTIONS: readonly SegmentedOption<WeaponPoolMode>[] = [
    {
      value: "owned",
      label: WEAPON_POOL_LABELS.owned,
      title: "仅从玩家武器库中已持有的武器（按各自真实等级与词条）自动选最优",
    },
    {
      value: "all",
      label: WEAPON_POOL_LABELS.all,
      title: "在全图鉴同类型武器中搜索理论最优",
    },
  ];

  let {
    layout = "inline",
  }: {
    layout?: "inline" | "stacked";
  } = $props();

  let gearOpen = $state(false);

  const isRoster = $derived(combatStore.state.progressionSource === "roster");
  const hasPlanned = $derived(combatStore.hasPlannedSquadMember);
  const gearScope = $derived(combatStore.state.gearScope);
  const weaponPoolMode = $derived(combatStore.state.weaponPoolMode);
  const weaponCopyStrict = $derived(combatStore.state.weaponCopyStrict);
  const hasAutoConsumables = $derived(combatStore.hasAutoConsumables);
  const hasAnyAutoGear = $derived(gearScope !== "locked_only" || hasAutoConsumables);

  const rosterStageOptions = $derived<readonly SegmentedOption<RosterStage>[]>([
    {
      value: "actual",
      label: ROSTER_STAGE_SHORT_LABELS.actual,
      title: "当前实际：按名册与武器库当前练度与潜能计算",
    },
    {
      value: "planned",
      label: ROSTER_STAGE_SHORT_LABELS.planned,
      disabled: !hasPlanned,
      title: hasPlanned
        ? "养成目标：对已在养成规划队列中的成员按目标等级、技能与目标武器预览"
        : "养成规划队列暂无当前队成员",
    },
    {
      value: "maxed",
      label: ROSTER_STAGE_SHORT_LABELS.maxed,
      title: "满练预览：保留个人干员/武器潜能，假设拉满至精四 Lv.90 全专三 / 武器 Lv.90 毕业基质",
    },
  ]);

  const gearSummaryText = $derived.by(() => {
    if (gearScope === "locked_only") return "全部手动";
    if (gearScope === "keep_weapons") return "仅配金装";
    if (weaponPoolMode === "owned") {
      return weaponCopyStrict ? "自动选武+金装 (仅已有/互斥)" : "自动选武+金装 (仅已有)";
    }
    return "自动选武+金装 (全图鉴)";
  });
</script>

{#snippet gearPopoverContent()}
  <div class="psc-pop">
    <div class="psc-pop-sec">
      <div class="psc-pop-head">
        <strong>配装自动化范围</strong>
      </div>
      <SegmentedControl
        value={gearScope}
        options={GEAR_SCOPE_OPTIONS}
        size="sm"
        fullWidth
        ariaLabel="配装自动化范围"
        onchange={(next) => combatStore.setGearScope(next)}
      />
    </div>

    {#if gearScope === "weapons_and_equips"}
      <div class="psc-pop-sec psc-pop-sep">
        <div class="psc-pop-head">
          <strong>武器候选池</strong>
        </div>
        <SegmentedControl
          value={weaponPoolMode}
          options={WEAPON_POOL_OPTIONS}
          size="sm"
          fullWidth
          ariaLabel="武器候选池"
          onchange={(next) => combatStore.setWeaponPoolMode(next)}
        />
        {#if weaponPoolMode === "owned"}
          <label class="psc-mutex-row">
            <span>
              按持有数量严格互斥
              <small>开启后同款武器不超持有份数；关闭则允许共用并标轻提示</small>
            </span>
            <Switch
              ariaLabel="按持有数量严格互斥"
              checked={weaponCopyStrict}
              onchange={(checked) => combatStore.setWeaponCopyStrict(checked)}
            />
          </label>
        {/if}
      </div>
    {/if}

    <div class="psc-pop-sec psc-pop-sep">
      <div class="psc-pop-head">
        <strong>战术物品与战前料理</strong>
      </div>
      <AutoConsumablesPopover onOpenFineTuneSlot={() => (gearOpen = false)} />
    </div>
  </div>
{/snippet}

{#if layout === "stacked"}
  <div class="psc-stack">
    <div class="psc-field">
      <span class="psc-field-lbl">练度设定</span>
      <SegmentedControl
        value={combatStore.state.progressionSource}
        options={PROGRESSION_OPTIONS}
        size="md"
        fullWidth
        ariaLabel="练度设定"
        onchange={(next) => combatStore.setProgressionSource(next)}
      />
      {#if isRoster}
        <SegmentedControl
          value={combatStore.state.rosterStage}
          options={rosterStageOptions}
          size="sm"
          fullWidth
          ariaLabel="名册练度阶段"
          onchange={(next) => combatStore.setRosterStage(next)}
        />
      {/if}
    </div>

    <div class="psc-field">
      <span class="psc-field-lbl">配装与消耗品策略</span>
      <ResponsivePopover
        bind:open={gearOpen}
        title="配装与消耗品策略"
        align="start"
        showDesktopHeader
        panelStyle="width: min(25rem, calc(100vw - 1rem));"
      >
        {#snippet trigger({ props })}
          <button
            {...props}
            type="button"
            data-testid="gear-strategy-trigger"
            class={["psc-gear-btn is-stacked", hasAnyAutoGear && "ef-state--auto is-auto"]}
          >
            <span class="psc-gear-main">
              {#if hasAnyAutoGear}
                <Sparkles size={12} class="psc-auto-ic" />
              {/if}
              <span class="ef-trunc">{gearSummaryText}</span>
              {#if hasAutoConsumables}
                <span class="psc-med-badge">+配药</span>
              {/if}
            </span>
            <ChevronDown size={13} class="psc-chev" />
          </button>
        {/snippet}
        {@render gearPopoverContent()}
      </ResponsivePopover>
    </div>
  </div>
{:else}
  <div class="psc-inline">
    <div class="psc-group">
      <span class="psc-lbl">练度</span>
      <SegmentedControl
        value={combatStore.state.progressionSource}
        options={PROGRESSION_OPTIONS}
        ariaLabel="练度设定"
        onchange={(next) => combatStore.setProgressionSource(next)}
      />
      {#if isRoster}
        <SegmentedControl
          value={combatStore.state.rosterStage}
          options={rosterStageOptions}
          size="xs"
          ariaLabel="名册练度阶段"
          class="psc-stage-seg"
          onchange={(next) => combatStore.setRosterStage(next)}
        />
      {/if}
    </div>

    <div class="psc-group">
      <ResponsivePopover
        bind:open={gearOpen}
        title="配装与消耗品策略"
        align="start"
        showDesktopHeader
        panelStyle="width: 25.5rem;"
      >
        {#snippet trigger({ props })}
          <button
            {...props}
            type="button"
            data-testid="gear-strategy-trigger"
            class={["psc-gear-btn", hasAnyAutoGear && "ef-state--auto is-auto"]}
            title="点击调整配装自动化范围、武器候选池、副本互斥与自动配药"
          >
            <span class="psc-gear-main">
              {#if hasAnyAutoGear}
                <Sparkles size={11} class="psc-auto-ic" />
              {/if}
              <span class="ef-trunc">{gearSummaryText}</span>
              {#if hasAutoConsumables}
                <span class="psc-med-badge">+配药</span>
              {/if}
            </span>
            <ChevronDown size={12} class="psc-chev" />
          </button>
        {/snippet}
        {@render gearPopoverContent()}
      </ResponsivePopover>
    </div>
  </div>
{/if}

<style>
  .psc-stack { display: flex; flex-direction: column; gap: 0.625rem; }
  .psc-field { display: flex; flex-direction: column; gap: 0.3rem; min-width: 0; }
  .psc-field-lbl {
    display: inline-flex; align-items: center; gap: 0.25rem;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .psc-inline { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem 0.65rem; }
  .psc-group { display: inline-flex; align-items: center; gap: 0.375rem; }
  .psc-lbl {
    display: inline-flex; flex-shrink: 0; align-items: center;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted);
  }
  :global(.psc-stage-seg) { height: 1.75rem; }
  .psc-gear-btn {
    display: inline-flex; height: 1.75rem; align-items: center; justify-content: space-between; gap: 0.35rem;
    border-width: 1px; border-radius: var(--radius-sm);
    padding: 0 0.5rem; font-size: 0.72rem; font-weight: 600; color: var(--ink);
    cursor: pointer; white-space: nowrap;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .psc-gear-btn.is-stacked { width: 100%; height: 2.125rem; }
  .psc-gear-btn:not(.ef-state--auto) {
    border-style: solid; border-color: var(--border); background: var(--surface-subtle);
  }
  .psc-gear-btn:hover:not(.ef-state--auto) {
    border-color: var(--border-strong); background: var(--surface-raised);
  }
  .psc-gear-btn.is-auto:hover {
    border-color: color-mix(in srgb, var(--auto) 55%, var(--border));
  }
  .psc-gear-main { display: inline-flex; min-width: 0; align-items: center; gap: 0.3rem; }
  :global(.psc-auto-ic) { flex-shrink: 0; color: var(--auto); }
  :global(.psc-chev) { flex-shrink: 0; color: var(--ink-muted); }
  .psc-med-badge {
    flex-shrink: 0; border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--auto) 15%, transparent);
    color: var(--auto); padding: 0.08rem 0.28rem; font-size: 0.625rem; font-weight: 700; line-height: 1.25;
  }
  .psc-pop { display: flex; flex-direction: column; gap: 0.65rem; }
  .psc-pop-sec { display: flex; flex-direction: column; gap: 0.375rem; }
  .psc-pop-sep { padding-top: 0.6rem; border-top: 1px solid var(--border-subtle); }
  .psc-pop-head { display: flex; align-items: center; justify-content: space-between; font-size: 0.72rem; color: var(--ink); }
  .psc-mutex-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.625rem;
    padding: 0.4rem 0.5rem; border-radius: var(--radius-sm);
    background: var(--surface-subtle); border: 1px solid var(--border-subtle);
    font-size: 0.75rem; font-weight: 600; color: var(--ink); cursor: pointer;
  }
  .psc-mutex-row small {
    display: block; margin-top: 2px; font-size: 0.656rem; font-weight: 400; color: var(--ink-secondary);
  }
</style>
