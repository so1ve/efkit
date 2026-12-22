<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import type { WeaponTableRowReport } from "#lib/domains/combat/api.gen";
  import {
    getCombatCatalog,
    getCombatOperator,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import { decomposeWeaponRanks, formatWeaponPotentialLabel } from "#lib/domains/combat/loadout";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { useCombatUi } from "../context";
  import SheetControlsBar from "./SheetControlsBar.svelte";
  import type { MetricBasis } from "./TheorycraftToolbar.svelte";
  import WeaponSheetCard from "./WeaponSheetCard.svelte";
  import WeaponSheetRow from "./WeaponSheetRow.svelte";

  type WeaponPotentialMode = "0" | "1" | "2" | "3" | "4" | "5" | "smart_6p0_5p5";

  const GLOBAL_WPN_POT_OPTIONS: readonly {
    value: WeaponPotentialMode;
    label: string;
    title?: string;
  }[] = [
    { value: "0", label: "0潜" },
    { value: "1", label: "1潜" },
    { value: "2", label: "2潜" },
    { value: "3", label: "3潜" },
    { value: "4", label: "4潜" },
    { value: "5", label: "满潜" },
    {
      value: "smart_6p0_5p5",
      label: "6★0潜 / 5★满潜",
      title: "所有 6★ 武器按 0潜、5★ 及以下武器按满潜横向对比",
    },
  ];

  let {
    rows,
    metricBasis,
    activeSlotIdx,
    focusSlot,
  }: {
    rows: readonly WeaponTableRowReport[];
    metricBasis: MetricBasis;
    activeSlotIdx: number;
    focusSlot: ResolvedSlotLoadout;
  } = $props();

  const store = useCombatUi().store;
  const curEquippedPot = $derived(decomposeWeaponRanks(focusSlot.weaponRanks).potential);
  let globalPotMode = $derived<WeaponPotentialMode>(
    String(curEquippedPot) as WeaponPotentialMode,
  );
  let perWeaponPot = $state<Record<string, number>>({});

  function resolvePotForWeapon(w: WeaponTableRowReport): number {
    if (perWeaponPot[w.weaponId] !== undefined) return perWeaponPot[w.weaponId]!;
    if (globalPotMode === "smart_6p0_5p5") return w.rarity >= 6 ? 0 : 5;
    return Number(globalPotMode) || 0;
  }

  const resolvedRows = $derived.by(() => {
    const mapped = rows.map((w) => {
      const pot = clamp(resolvePotForWeapon(w), 0, 5);
      const activeTier = w.tiers[pot] ?? w.tiers[0];
      const maxTier = w.tiers[5] ?? activeTier;
      const minTier = w.tiers[0] ?? activeTier;
      return {
        row: w,
        pot,
        isRowOverridden: perWeaponPot[w.weaponId] !== undefined,
        activeTier,
        maxTier,
        minTier,
      };
    });
    return mapped.sort((a, b) => {
      const va = metricBasis === "personal" ? (a.activeTier?.personalDamage ?? 0) : (a.activeTier?.teamElapsedDps ?? 0);
      const vb = metricBasis === "personal" ? (b.activeTier?.personalDamage ?? 0) : (b.activeTier?.teamElapsedDps ?? 0);
      return vb - va;
    });
  });

  const maxBar = $derived(
    Math.max(
      115,
      ...resolvedRows.map(({ activeTier, maxTier }) => {
        const curPct = metricBasis === "personal" ? (activeTier?.relPersonalPct ?? 100) : (activeTier?.relTeamPct ?? 100);
        const ceilPct = metricBasis === "personal" ? (maxTier?.relPersonalPct ?? curPct) : (maxTier?.relTeamPct ?? curPct);
        return Math.max(curPct, ceilPct);
      }),
    ),
  );

  const focusOpWeaponType = $derived(
    getCombatOperator(focusSlot.operatorId || focusSlot.operatorName)?.weaponType ?? 1,
  );
  const curWeaponMeta = $derived(
    isCombatCatalogLoaded() ? getCombatCatalog().weapons[focusSlot.weaponId] : undefined,
  );
  const hasRowOverrides = $derived(Object.keys(perWeaponPot).length > 0);
</script>

<div class="wss-root">
  <SheetControlsBar label="对比潜能" ariaLabel="武器拉表统一对比潜能">
    <div role="group" aria-label="武器拉表统一对比潜能" class="wss-group">
      {#each GLOBAL_WPN_POT_OPTIONS as opt (opt.value)}
        {const active = $derived(globalPotMode === opt.value && !hasRowOverrides)}
        <button
          type="button"
          title={opt.title}
          class={["wss-pot-btn", active && "is-active"]}
          onclick={() => {
            globalPotMode = opt.value;
            perWeaponPot = {};
          }}
        >
          {opt.label}
        </button>
      {/each}
    </div>
    {#if hasRowOverrides}
      <button type="button" class="ef-btn ef-btn--xs" onclick={() => (perWeaponPot = {})}>恢复统一潜能</button>
    {/if}

    {#snippet trailing()}
      <span>
        100% 基准:
        <strong class="wss-base-strong">
          {curWeaponMeta ? curWeaponMeta.name : "当前武器"} ({formatWeaponPotentialLabel(curEquippedPot)})
        </strong>
      </span>
    {/snippet}
  </SheetControlsBar>

  <div class="wss-mobile tabular-nums">
    {#each resolvedRows as { row, pot, isRowOverridden, activeTier, maxTier } (`m-wpn-${row.weaponId}`)}
      {#if activeTier}
        <WeaponSheetCard
          {row}
          {pot}
          {isRowOverridden}
          isExactEquipped={row.isCurrentWeapon && pot === curEquippedPot}
          {activeTier}
          {maxTier}
          {maxBar}
          {metricBasis}
          onChangePot={(nextPot) => (perWeaponPot = { ...perWeaponPot, [row.weaponId]: nextPot })}
          onApply={() => store.applyTableWeapon(activeSlotIdx, row.weaponId, activeTier.weaponRanks)}
        />
      {/if}
    {/each}
  </div>

  <div class="wss-desktop">
    <table class="wss-table tabular-nums">
      <thead>
        <tr>
          <th>武器与词条特性</th>
          <th class="c">对比潜能</th>
          <th class="r">面板攻 / 充能</th>
          <th class="r">个人总伤</th>
          <th class="r">全队实机秒伤</th>
          <th class="wss-col-bar">相对基准 (浅条为满潜上限)</th>
          <th class="r wss-col-act">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each resolvedRows as { row, pot, isRowOverridden, activeTier, minTier, maxTier } (row.weaponId)}
          {#if activeTier}
            <WeaponSheetRow
              {row}
              {pot}
              {isRowOverridden}
              isExactEquipped={row.isCurrentWeapon && pot === curEquippedPot}
              {activeTier}
              {minTier}
              {maxTier}
              {maxBar}
              {metricBasis}
              weaponType={focusOpWeaponType}
              onChangePot={(nextPot) => (perWeaponPot = { ...perWeaponPot, [row.weaponId]: nextPot })}
              onApply={() => store.applyTableWeapon(activeSlotIdx, row.weaponId, activeTier.weaponRanks)}
            />
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .wss-root { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.625rem; }
  .wss-group { display: inline-flex; align-items: center; gap: 2px; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 2px; }
  .wss-pot-btn { height: 1.5rem; border: 0; border-radius: 3px; background: transparent; padding: 0 0.5rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-secondary); white-space: nowrap; }
  .wss-pot-btn:hover { background: var(--surface-subtle); color: var(--ink); }
  .wss-pot-btn.is-active { background: var(--ink); font-weight: 700; color: var(--surface); }
  .wss-base-strong { font-weight: 600; color: var(--ink-secondary); }
  .wss-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .wss-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) { .wss-mobile { display: none; } .wss-desktop { display: block; } }
  .wss-table { width: 100%; min-width: 720px; border-collapse: collapse; font-size: 0.75rem; }
  .wss-table thead tr { border-bottom: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); text-align: left; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .wss-table th { padding: 0.5rem; }
  .wss-col-bar { width: 12rem; }
  .wss-col-act { width: 3.5rem; }
  .r { text-align: right; }
  .c { text-align: center; }
</style>
