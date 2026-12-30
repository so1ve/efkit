<script lang="ts">
  import EquipMiniStrip from "#lib/components/game/EquipMiniStrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { SuitTableRowReport } from "#lib/domains/combat/api.gen";
  import { getCombatOperator, resolveSuitIcon } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { formatEquipNames, formatSuitDisplayName } from "#lib/i18n/combat-reports";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { formatWan } from "#lib/utils/format";
  import DeltaBarCell from "./DeltaBarCell.svelte";
  import type { MetricBasis } from "./TheorycraftToolbar.svelte";

  let {
    rows,
    metricBasis,
    activeSlotIdx,
    focusSlot,
  }: {
    rows: readonly SuitTableRowReport[];
    metricBasis: MetricBasis;
    activeSlotIdx: number;
    focusSlot: ResolvedSlotLoadout;
  } = $props();

  const unreachable = $derived(
    combatStore.activeSolution?.chargeBySlot.find((c) => c.slot === activeSlotIdx)?.status === "unreachable",
  );
  const maxBar = $derived(
    Math.max(110, ...rows.map((x) => (metricBasis === "personal" ? x.relPersonalPct : x.relTeamPct))),
  );
  const forge = $derived(focusSlot.equipForge ?? 3);
  const focusOp = $derived(getCombatOperator(focusSlot.operatorId));
  const mainLabel = $derived(focusOp ? ATTR_KEY_LABELS[focusOp.mainAttr] : "主能力");
  const subLabel = $derived(focusOp ? ATTR_KEY_LABELS[focusOp.subAttr] : "副能力");

  function suitMeta(s: SuitTableRowReport) {
    const suitName = formatSuitDisplayName(s.suitId, "散搭极品 (无套装)");
    const equipSummary = s.chargePieces > 0 ? `含 ${s.chargePieces} 件充能部位` : "全直伤输出部位";
    const equipNames = formatEquipNames(s.equipIds);
    return { suitName, equipSummary, equipNames };
  }

  function applySuit(s: SuitTableRowReport) {
    combatStore.applyTableEquips(activeSlotIdx, s.equipIds, suitMeta(s).suitName);
  }
</script>

<div class="scs-root">
  <div class="ef-resp-cards tabular-nums">
    {#each rows as s, idx (`m-suit-${s.suitId ?? "scatter"}-${idx}`)}
      {const pct = $derived(metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct)}
      {const suitPic = $derived(getEquipPicture(resolveSuitIcon(s.suitId)))}
      {const meta = $derived(suitMeta(s))}
      <div class={["ef-subcard", s.isCurrent && "is-cur"]}>
        <div class="scs-mtop">
          <div class="scs-mleft">
            <div class="scs-title">
              <EnhancedImg picture={suitPic} alt={meta.suitName} class="scs-sicon" />
              <strong>{meta.suitName}</strong>
              {#if s.isCurrent}<span class="ef-badge ef-badge--solid-accent">当前</span>{/if}
            </div>
            <div class="scs-strip">
              <EquipMiniStrip equipIds={s.equipIds} activeSuitId={s.suitId} {forge} {mainLabel} {subLabel} size="xs" />
              <span class="ef-trunc scs-sum">{meta.equipSummary}</span>
            </div>
            <div class="ef-trunc scs-names" title={meta.equipNames.join(" / ")}>{meta.equipNames.join(" / ")}</div>
          </div>
          {#if s.isCurrent}
            <span class="scs-using">使用中</span>
          {:else}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => applySuit(s)}>换上</button>
          {/if}
        </div>

        <div class="scs-bar">
          <DeltaBarCell
            {pct}
            {maxBar}
            size="sm"
            tone={s.isCurrent ? "accent" : !unreachable && s.meetsCharge ? "ok" : "warn"}
          />
        </div>

        <div class="scs-mfoot">
          <span>
            攻 {Math.round(s.panelAtk).toLocaleString()} / 充 {(s.ultChargeEff * 100).toFixed(1)}%
            <span class={!unreachable && s.meetsCharge ? "scs-ok" : "scs-warn"}>{unreachable ? "无法靠充能补足" : s.meetsCharge ? "达标" : "缺充能"}</span>
          </span>
          <span>个人 <strong>{formatWan(s.personalDamage)}</strong> / 全队 <strong>{formatWan(s.teamElapsedDps)}/s</strong></span>
        </div>
      </div>
    {/each}
  </div>

  <div class="ef-resp-table">
    <table class="ef-table scs-table tabular-nums">
      <thead>
        <tr>
          <th>套装与散件搭配 (当前配装 = 100%)</th>
          <th class="is-num">面板攻</th>
          <th class="is-num">充能 / 阈值</th>
          <th class="is-num">个人总伤</th>
          <th class="is-num">全队实机秒伤</th>
          <th class="scs-col-bar">相对百分比</th>
          <th class="is-num">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as s, idx (`${s.suitId ?? "scatter"}-${idx}`)}
          {const pct = $derived(metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct)}
          {const suitPic = $derived(getEquipPicture(resolveSuitIcon(s.suitId)))}
          {const meta = $derived(suitMeta(s))}
          <tr class={s.isCurrent ? "is-cur" : ""}>
            <td>
              <div class="scs-title">
                <EnhancedImg picture={suitPic} alt={meta.suitName} class="scs-sicon" />
                <strong>{meta.suitName}</strong>
                {#if s.isCurrent}<span class="ef-badge ef-badge--solid-accent">当前</span>{/if}
              </div>
              <div class="scs-strip">
                <EquipMiniStrip equipIds={s.equipIds} activeSuitId={s.suitId} {forge} {mainLabel} {subLabel} size="xs" />
                <span class="scs-dsum">{meta.equipSummary}</span>
              </div>
              <div class="scs-names">{meta.equipNames.join(" / ")}</div>
            </td>
            <td class="is-num scs-sec">{Math.round(s.panelAtk).toLocaleString()}</td>
            <td class="is-num">
              <span class="scs-semi">{(s.ultChargeEff * 100).toFixed(1)}%</span>
              <span class={["scs-tag", !unreachable && s.meetsCharge ? "scs-ok" : "scs-warn"]}>{unreachable ? "无法靠充能补足" : s.meetsCharge ? "达标" : "缺充能"}</span>
            </td>
            <td class="is-num scs-semi">{formatWan(s.personalDamage)}</td>
            <td class="is-num scs-bold">{formatWan(s.teamElapsedDps)}/s</td>
            <td>
              <DeltaBarCell
                {pct}
                {maxBar}
                tone={s.isCurrent ? "accent" : !unreachable && s.meetsCharge ? "ok" : "warn"}
              />
            </td>
            <td class="is-num">
              {#if s.isCurrent}
                <span class="scs-using">使用中</span>
              {:else}
                <button type="button" class="ef-btn ef-btn--xs" onclick={() => applySuit(s)}>换上</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .scs-root { margin-top: 0.75rem; }

  .scs-mtop { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; }
  .scs-mleft { min-width: 0; }
  .scs-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .scs-title :global(.scs-sicon) { height: 1.5rem; width: 1.5rem; flex-shrink: 0; border-radius: var(--radius-xs); border: 1px solid var(--border); background: var(--surface-subtle); object-fit: contain; padding: 2px; pointer-events: none; }
  .scs-strip { margin-top: 0.25rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .scs-sum, .scs-dsum { font-size: 0.6875rem; color: var(--ink-muted); }
  .scs-names { margin-top: 2px; font-size: 0.6875rem; color: var(--ink-secondary); }
  .scs-using { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .scs-bar { margin-top: 0.5rem; }
  .scs-mfoot { margin-top: 0.375rem; display: flex; align-items: center; justify-content: space-between; font-size: 0.6875rem; color: var(--ink-secondary); }
  .scs-mfoot strong { color: var(--ink); }
  .scs-ok { font-weight: 600; color: var(--ok); }
  .scs-warn { font-weight: 600; color: var(--warn); }
  .scs-tag { margin-left: 0.25rem; font-size: 0.6875rem; }
  .scs-table { min-width: 720px; }
  .scs-col-bar { width: 11rem; }
  .scs-sec { color: var(--ink-secondary); }
  .scs-semi { font-weight: 600; color: var(--ink); }
  .scs-bold { font-weight: 700; color: var(--ink); }
</style>
