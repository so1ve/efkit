<script lang="ts">
  import { toast } from "svelte-sonner";
  import { clampInt } from "#lib/utils/math";
  import type { PotentialLadderRowReport } from "#lib/domains/combat/api.gen";
  import type { ResolvedSlotLoadout, SlotUserInput } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import {
    decomposeWeaponRanks,
    weaponRanksForPotential,
  } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { formatPotentialLadderLabel, formatPotentialLadderNote } from "#lib/i18n/combat-reports";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { EMPTY_CELL, formatWan } from "#lib/utils/format";
  import DeltaBarCell from "./DeltaBarCell.svelte";
  import type { MetricBasis } from "./TheorycraftToolbar.svelte";

  let {
    rows,
    metricBasis,
    activeSlotIdx,
    focusSlot,
  }: {
    rows: readonly PotentialLadderRowReport[];
    metricBasis: MetricBasis;
    activeSlotIdx: number;
    focusSlot: ResolvedSlotLoadout;
  } = $props();

  const focusWeaponSkillCount = $derived(weaponSkillCountFor(focusSlot.weaponId));
  const curWeaponRanks = $derived(
    decomposeWeaponRanks(focusSlot.weaponRanks, focusWeaponSkillCount).ranks,
  );
  const ladder = $derived(rows.map((row, index) => {
    const previous = rows[index - 1]?.personalDamage;
    const stepGainPct = metricBasis === "team"
      ? row.stepGainPct
      : previous > 0 ? ((row.personalDamage - previous) / previous) * 100 : 0;
    const rowRanks = weaponRanksForPotential(
      clampInt(row.refine - 1, 0, 5, 0),
      curWeaponRanks,
      focusWeaponSkillCount,
    );
    const isCurrent =
      row.isCurrent &&
      focusSlot.potential === row.potential &&
      rowRanks[0] === curWeaponRanks[0] &&
      rowRanks[1] === curWeaponRanks[1] &&
      rowRanks[2] === curWeaponRanks[2];
    return { ...row, stepGainPct, rowRanks, isCurrent };
  }));
  const maxBar = $derived(
    Math.max(
      130,
      ...rows.map((x) =>
        metricBasis === "personal" ? x.relFromP0r1PersonalPct : x.relFromP0r1TeamPct,
      ),
    ),
  );

  function applyPotential(p: PotentialLadderRowReport & { rowRanks: [number, number, number] }) {
    const clampedPot = clampInt(p.potential, 0, 5, 0) as SlotUserInput["potential"];
    combatStore.updateSlot(activeSlotIdx, { potential: clampedPot, weaponRanks: p.rowRanks }, true);
    toast.success(`已切换 ${OPERATOR_META[focusSlot.operatorId].name} 练度为 ${clampedPot}潜`);
  }
</script>

<div class="pls-root">
  <div class="ef-resp-cards tabular-nums">
    {#each ladder as p (`m-pot-${p.potential}-${p.refine}`)}
      {const relPct = $derived(metricBasis === "personal" ? p.relFromP0r1PersonalPct : p.relFromP0r1TeamPct)}
      {const pLabel = $derived(formatPotentialLadderLabel(p.potential, p.refine))}
      {const pNote = $derived(formatPotentialLadderNote(p.potential, p.refine))}
      <div class={["ef-subcard", p.isCurrent && "is-cur"]}>
        <div class="pls-mtop">
          <div class="pls-mleft">
            <span class="pls-label font-display-num">{pLabel}</span>
            {#if p.isCurrent}<span class="ef-badge ef-badge--solid-accent">当前</span>{/if}
            {#if Math.abs(p.stepGainPct) > 0.02}
              <span class={["pls-step", p.stepGainPct > 0 && "is-pos"]}>
                单步 {p.stepGainPct >= 0 ? "+" : ""}{p.stepGainPct.toFixed(1)}%
              </span>
            {/if}
          </div>
          {#if p.isCurrent}
            <span class="pls-using">使用中</span>
          {:else}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => applyPotential(p)}>应用</button>
          {/if}
        </div>

        {#if pNote}<div class="pls-mnote">{pNote}</div>{/if}

        <div class="pls-bar">
          <DeltaBarCell pct={relPct} {maxBar} size="sm" tone={p.isCurrent ? "accent" : "default"} />
        </div>

        <div class="pls-mfoot">
          <span>{Math.round(p.effectiveUltCost)}能 / {Math.round(p.panelAtk).toLocaleString()}攻</span>
          <strong>
            {metricBasis === "personal" ? formatWan(p.personalDamage) : `${formatWan(p.teamElapsedDps)}/s`}
          </strong>
        </div>
      </div>
    {/each}
  </div>

  <div class="ef-resp-table">
    <table class="ef-table pls-table tabular-nums">
      <thead>
        <tr>
          <th>配置阶梯</th>
          <th>干员与武器潜能说明</th>
          <th class="is-num">大招能量 / 面板攻</th>
          <th class="is-num">{metricBasis === "personal" ? "个人总伤" : "全队实机秒伤"}</th>
          <th class="pls-col-bar">相对 0+1 基准</th>
          <th class="is-num">单步提升</th>
          <th class="is-num">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each ladder as p (`${p.potential}-${p.refine}`)}
          {const relPct = $derived(metricBasis === "personal" ? p.relFromP0r1PersonalPct : p.relFromP0r1TeamPct)}
          {const pLabel = $derived(formatPotentialLadderLabel(p.potential, p.refine))}
          {const pNote = $derived(formatPotentialLadderNote(p.potential, p.refine))}
          <tr class={p.isCurrent ? "is-cur" : ""}>
            <td class="nowrap">
              <span class="pls-label font-display-num">{pLabel}</span>
              {#if p.isCurrent}<span class="ef-badge ef-badge--solid-accent pls-cur-gap">当前</span>{/if}
            </td>
            <td class="pls-dnote">{pNote}</td>
            <td class="is-num nowrap pls-sec">
              <span>{Math.round(p.effectiveUltCost)}能</span>
              <span class="pls-sep">/</span>
              <span class="pls-semi">{Math.round(p.panelAtk).toLocaleString()}攻</span>
            </td>
            <td class="is-num pls-bold">
              {metricBasis === "personal" ? formatWan(p.personalDamage) : `${formatWan(p.teamElapsedDps)}/s`}
            </td>
            <td>
              <DeltaBarCell pct={relPct} {maxBar} tone={p.isCurrent ? "accent" : "default"} />
            </td>
            <td class="is-num">
              {#if Math.abs(p.stepGainPct) > 0.02}
                <span class={["pls-step", p.stepGainPct > 0 && "is-pos"]}>
                  {p.stepGainPct >= 0 ? "+" : ""}{p.stepGainPct.toFixed(1)}%
                </span>
              {:else}
                <span class="pls-muted">{EMPTY_CELL}</span>
              {/if}
            </td>
            <td class="is-num">
              {#if p.isCurrent}
                <span class="pls-using">使用中</span>
              {:else}
                <button type="button" class="ef-btn ef-btn--xs" onclick={() => applyPotential(p)}>应用</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .pls-root { margin-top: 0.75rem; }

  .pls-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .pls-mleft { display: flex; align-items: center; gap: 0.375rem; flex-wrap: wrap; }
  .pls-label { display: inline-flex; min-width: 2.5rem; align-items: center; justify-content: center; border-radius: 4px; background: var(--ink); padding: 0.125rem 0.375rem; font-size: 0.75rem; font-weight: 700; color: var(--surface); }
  .pls-cur-gap { margin-left: 0.375rem; }
  .pls-step { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .pls-step.is-pos { color: var(--ok); }
  .pls-using { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .pls-mnote { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .pls-bar { margin-top: 0.5rem; }
  .pls-mfoot { margin-top: 0.375rem; display: flex; align-items: center; justify-content: space-between; font-size: 0.6875rem; color: var(--ink-secondary); }
  .pls-mfoot strong { color: var(--ink); }
  .pls-table { min-width: 740px; }
  .pls-col-bar { width: 11rem; }
  .nowrap { white-space: nowrap; }
  .pls-dnote { max-width: 20rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .pls-sec { color: var(--ink-secondary); }
  .pls-sep { margin: 0 0.25rem; color: var(--border-strong); }
  .pls-semi { font-weight: 600; color: var(--ink); }
  .pls-bold { font-weight: 700; color: var(--ink); }
  .pls-muted { color: var(--ink-muted); }
</style>
