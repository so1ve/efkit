<script lang="ts">
  import { Sparkles } from "@lucide/svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { GearScope } from "#lib/domains/combat/api.gen";
  import { GEAR_SCOPE_LABELS, PROGRESSION_SOURCE_LABELS } from "#lib/domains/combat/catalog";
  import type { ProgressionSource } from "#lib/domains/combat/types";
  import { CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";

  const PROGRESSION_OPTIONS: readonly { value: ProgressionSource; label: string; title: string }[] = [
    { value: "roster", label: PROGRESSION_SOURCE_LABELS.roster, title: "读取干员名册中已录入的个人等级、专精与武器" },
    { value: "benchmark_01", label: PROGRESSION_SOURCE_LABELS.benchmark_01, title: "全员 0潜 + 武器0潜（毕业基质）+ 精四 Lv.90 全专三 + 精锻+3" },
    { value: "benchmark_56", label: PROGRESSION_SOURCE_LABELS.benchmark_56, title: "全员满潜 + 武器满潜（毕业基质）+ 精四 Lv.90 全专三 + 精锻+3" },
    { value: "custom", label: PROGRESSION_SOURCE_LABELS.custom, title: "按各干员卡片手动输入的潜能、基质与技能等级计算" },
  ];

  const GEAR_SCOPE_OPTIONS: readonly { value: GearScope; label: string; title: string }[] = [
    { value: "keep_weapons", label: GEAR_SCOPE_LABELS.keep_weapons, title: "保留当前武器不变，仅自动推荐 4 件金装与充能散件" },
    { value: "weapons_and_equips", label: GEAR_SCOPE_LABELS.weapons_and_equips, title: "武器与 4 件金装均自动推荐（手动锁定项除外）" },
    { value: "locked_only", label: GEAR_SCOPE_LABELS.locked_only, title: "保留全部武器与金装不变，仅计算排轴" },
  ];

  let {
    layout = "inline",
  }: {
    layout?: "inline" | "stacked";
  } = $props();
</script>

{#snippet autoConsumablesToggle()}
  <button
    type="button"
    class="psc-consumables-toggle"
    aria-pressed={combatStore.state.autoConsumables}
    title={CONSUMABLE_LABELS.autoHelp}
    onclick={() => combatStore.setAutoConsumables(!combatStore.state.autoConsumables)}
  >
    <Sparkles size={11} />{CONSUMABLE_LABELS.auto}
  </button>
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
    </div>
    <div class="psc-field">
      <span class="psc-field-lbl is-auto"><Sparkles size={12} />自动配装范围</span>
      <SegmentedControl
        value={combatStore.state.gearScope}
        options={GEAR_SCOPE_OPTIONS}
        size="md"
        fullWidth
        ariaLabel="自动配装范围"
        onchange={(next) => combatStore.setGearScope(next)}
      />
      {@render autoConsumablesToggle()}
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
    </div>
    <span class="psc-div" aria-hidden="true"></span>
    <div class="psc-group">
      <span class="psc-lbl is-auto"><Sparkles size={10} />配装</span>
      <SegmentedControl
        value={combatStore.state.gearScope}
        options={GEAR_SCOPE_OPTIONS}
        ariaLabel="自动配装范围"
        onchange={(next) => combatStore.setGearScope(next)}
      />
    </div>
    {@render autoConsumablesToggle()}
  </div>
{/if}

<style>
  .psc-stack { display: flex; flex-direction: column; gap: 0.5rem; }
  .psc-field { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .psc-field-lbl {
    display: inline-flex; align-items: center; gap: 0.25rem;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .psc-field-lbl.is-auto { color: var(--auto); }
  .psc-inline { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.625rem; }
  .psc-group { display: inline-flex; align-items: center; gap: 0.375rem; }
  .psc-lbl {
    display: inline-flex; flex-shrink: 0; align-items: center; gap: 2px;
    font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted);
  }
  .psc-lbl.is-auto { font-weight: 600; color: var(--auto); }
  .psc-div { height: 0.875rem; width: 1px; background: var(--border); }
  .psc-consumables-toggle {
    display: inline-flex; height: 1.75rem; align-items: center; justify-content: center; gap: 0.25rem;
    padding: 0 0.5rem; border-radius: 4px; border: 1px solid var(--border);
    background: var(--surface-subtle); color: var(--ink-secondary); font-size: 0.6875rem; font-weight: 600;
    white-space: nowrap;
  }
  .psc-consumables-toggle[aria-pressed="true"] { border-color: var(--auto-border); background: var(--auto-bg); color: var(--auto); }
  .psc-consumables-toggle:hover { border-color: currentColor; }
  .psc-stack .psc-consumables-toggle { height: 2.25rem; }
</style>
