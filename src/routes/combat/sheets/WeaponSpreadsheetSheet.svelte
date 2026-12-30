<script lang="ts">
  import HorizontalScrollStrip from "#lib/components/ui/HorizontalScrollStrip.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { clamp } from "#lib/utils/math";
  import type { WeaponTableRowReport } from "#lib/domains/combat/api.gen";
  import {
    getCombatCatalog,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import {
    decomposeWeaponRanks,
    formatWeaponPotentialLabel,
  } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import type { MetricBasis } from "./TheorycraftToolbar.svelte";
  import WeaponSheetCard from "./WeaponSheetCard.svelte";
  import WeaponSheetRow from "./WeaponSheetRow.svelte";

  type WeaponPotentialMode = "armory" | "0" | "1" | "2" | "3" | "4" | "5" | "smart_6p0_5p5";

  const GLOBAL_WPN_POT_OPTIONS: readonly {
    value: WeaponPotentialMode;
    label: string;
    title?: string;
  }[] = [
    {
      value: "armory",
      label: "我的武器库",
      title: "已持有武器按武器库真实潜能对比，未持有武器按 0潜",
    },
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

  const curEquippedPot = $derived(
    decomposeWeaponRanks(focusSlot.weaponRanks, weaponSkillCountFor(focusSlot.weaponId))
      .potential,
  );
  let globalPotMode = $derived<WeaponPotentialMode>(
    combatStore.state.progressionSource === "roster" && rosterStore.hasPersonalData
      ? "armory"
      : (String(curEquippedPot) as WeaponPotentialMode),
  );
  let perWeaponPot = $state<Record<string, number>>({});
  let onlyOwned = $state(false);

  const ownedRowCount = $derived(
    rows.reduce((n, w) => n + (rosterStore.isWeaponOwned(w.weaponId) ? 1 : 0), 0),
  );
  const showOwnership = $derived(
    rosterStore.hasPersonalData || globalPotMode === "armory" || onlyOwned,
  );

  function resolvePotForWeapon(w: WeaponTableRowReport): number {
    if (perWeaponPot[w.weaponId] !== undefined) return perWeaponPot[w.weaponId]!;
    if (globalPotMode === "armory") {
      const prog = rosterStore.getWeaponProgress(w.weaponId);
      if (prog.owned) {
        return decomposeWeaponRanks(prog.ranks, weaponSkillCountFor(w.weaponId)).potential;
      }
      return 0;
    }
    if (globalPotMode === "smart_6p0_5p5") return w.rarity >= 6 ? 0 : 5;
    return Number(globalPotMode) || 0;
  }

  const resolvedRows = $derived.by(() => {
    const filtered = onlyOwned
      ? rows.filter((w) => rosterStore.isWeaponOwned(w.weaponId))
      : rows;
    const mapped = filtered.map((w) => {
      const pot = clamp(resolvePotForWeapon(w), 0, 5);
      const activeTier = w.tiers[pot] ?? w.tiers[0];
      const maxTier = w.tiers[5] ?? activeTier;
      const minTier = w.tiers[0] ?? activeTier;
      return {
        row: w,
        pot,
        isOwned: rosterStore.isWeaponOwned(w.weaponId),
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

  const curWeaponMeta = $derived(
    isCombatCatalogLoaded() ? getCombatCatalog().weapons[focusSlot.weaponId] : undefined,
  );
  const hasRowOverrides = $derived(Object.keys(perWeaponPot).length > 0);
</script>

<div class="wss-root">
  <div class="ef-panel--subtle wss-bar">
    <div class="wss-bar-main">
      <span class="wss-bar-label">对比潜能</span>
      <div class="wss-bar-strip">
        <HorizontalScrollStrip fadeFrom="subtle" ariaLabel="武器拉表统一对比潜能">
          <div class="wss-controls">
            <SegmentedControl
              value={hasRowOverrides ? null : globalPotMode}
              options={GLOBAL_WPN_POT_OPTIONS}
              ariaLabel="武器拉表统一对比潜能"
              onchange={(next) => {
                globalPotMode = next;
                perWeaponPot = {};
              }}
            />
            {#if hasRowOverrides}
              <button type="button" class="ef-btn ef-btn--xs" onclick={() => (perWeaponPot = {})}>恢复统一潜能</button>
            {/if}
            {#if ownedRowCount > 0}
              <button
                type="button"
                aria-pressed={onlyOwned}
                class={["ef-btn ef-btn--xs", onlyOwned && "ef-btn--accent"]}
                onclick={() => (onlyOwned = !onlyOwned)}
              >
                仅看已持有 ({ownedRowCount})
              </button>
            {/if}
          </div>
        </HorizontalScrollStrip>
      </div>
    </div>
    <span class="wss-bar-trailing">
      100% 基准:
      <strong class="wss-base-strong">
        {curWeaponMeta ? curWeaponMeta.name : "当前武器"} ({formatWeaponPotentialLabel(curEquippedPot)})
      </strong>
    </span>
  </div>

  <div class="ef-resp-cards tabular-nums">
    {#each resolvedRows as { row, pot, isOwned, isRowOverridden, activeTier, maxTier } (`m-wpn-${row.weaponId}`)}
      {#if activeTier}
        <WeaponSheetCard
          {row}
          {pot}
          {isOwned}
          {showOwnership}
          {isRowOverridden}
          isExactEquipped={row.isCurrentWeapon && pot === curEquippedPot}
          {activeTier}
          {maxTier}
          {maxBar}
          {metricBasis}
          onChangePot={(nextPot) => (perWeaponPot = { ...perWeaponPot, [row.weaponId]: nextPot })}
          onApply={() => combatStore.applyTableWeapon(activeSlotIdx, row.weaponId, activeTier.weaponRanks)}
        />
      {/if}
    {/each}
  </div>

  <div class="ef-resp-table">
    <table class="ef-table wss-table tabular-nums">
      <thead>
        <tr>
          <th>武器与技能词条</th>
          <th class="c">对比潜能</th>
          <th class="is-num">面板攻 / 充能</th>
          <th class="is-num">个人总伤</th>
          <th class="is-num">全队实机秒伤</th>
          <th class="wss-col-bar">相对基准 (浅条为满潜上限)</th>
          <th class="is-num wss-col-act">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each resolvedRows as { row, pot, isOwned, isRowOverridden, activeTier, minTier, maxTier } (row.weaponId)}
          {#if activeTier}
            <WeaponSheetRow
              {row}
              {pot}
              {isOwned}
              {showOwnership}
              {isRowOverridden}
              isExactEquipped={row.isCurrentWeapon && pot === curEquippedPot}
              {activeTier}
              {minTier}
              {maxTier}
              {maxBar}
              {metricBasis}
              onChangePot={(nextPot) => (perWeaponPot = { ...perWeaponPot, [row.weaponId]: nextPot })}
              onApply={() => combatStore.applyTableWeapon(activeSlotIdx, row.weaponId, activeTier.weaponRanks)}
            />
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .wss-root { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.625rem; }
  .wss-bar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; border-radius: var(--radius-sm); padding: 0.375rem 0.625rem; font-size: 0.75rem;
  }
  .wss-bar-main { display: flex; min-width: 0; max-width: 100%; flex: 1; align-items: center; gap: 0.375rem; }
  .wss-bar-label { flex-shrink: 0; font-weight: 600; color: var(--ink-secondary); white-space: nowrap; }
  .wss-bar-strip { min-width: 0; flex: 1; }
  .wss-bar-trailing { flex-shrink: 0; font-size: 0.6875rem; color: var(--ink-muted); }
  .wss-controls { display: inline-flex; align-items: center; gap: 0.375rem; }
  .wss-base-strong { font-weight: 600; color: var(--ink-secondary); }
  .wss-table { min-width: 720px; }
  .wss-col-bar { width: 12rem; }
  .wss-col-act { width: 3.5rem; }
  .c { text-align: center; }
</style>
