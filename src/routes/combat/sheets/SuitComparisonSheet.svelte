<script lang="ts">
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { SuitTableRowReport } from "#lib/domains/combat/api.gen";
  import { resolveSuitIcon } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import DeltaBarCell from "./DeltaBarCell.svelte";
  import EquipThumbStrip from "./EquipThumbStrip.svelte";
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

  const store = useCombatUi().store;
  const maxBar = $derived(
    Math.max(110, ...rows.map((x) => (metricBasis === "personal" ? x.relPersonalPct : x.relTeamPct))),
  );
  const forge = $derived(focusSlot.equipForge ?? 3);

  function applySuit(s: SuitTableRowReport) {
    store.applyTableEquips(activeSlotIdx, s.equipIds, s.suitName);
  }
</script>

<div class="scs-root">
  <div class="scs-mobile tabular-nums">
    {#each rows as s, idx (`m-suit-${s.suitId}-${idx}`)}
      {const pct = $derived(metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct)}
      {const suitPic = $derived(getEquipPicture(resolveSuitIcon(s.suitId)))}
      <div class={["scs-mcard", s.isCurrent && "is-cur"]}>
        <div class="scs-mtop">
          <div class="scs-mleft">
            <div class="scs-title">
              <EnhancedImg picture={suitPic} alt={s.suitName} class="scs-sicon" />
              <strong>{s.suitName}</strong>
              {#if s.isCurrent}<span class="scs-cur-badge">当前</span>{/if}
            </div>
            <div class="scs-strip">
              <EquipThumbStrip equipIds={s.equipIds} activeSuitId={s.suitId} {forge} size="xs" />
              <span class="ef-trunc scs-sum">{s.equipSummary}</span>
            </div>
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
            tone={s.isCurrent ? "accent" : s.meetsCharge ? "ok" : "warn"}
          />
        </div>

        <div class="scs-mfoot">
          <span>
            攻 {Math.round(s.panelAtk).toLocaleString()} / 充 {(s.ultChargeEff * 100).toFixed(1)}%
            <span class={s.meetsCharge ? "scs-ok" : "scs-warn"}>{s.meetsCharge ? "达标" : "缺充能"}</span>
          </span>
          <span>个人 <strong>{formatWan(s.personalDamage)}</strong> / 全队 <strong>{formatWan(s.teamElapsedDps)}/s</strong></span>
        </div>
      </div>
    {/each}
  </div>

  <div class="scs-desktop">
    <table class="scs-table tabular-nums">
      <thead>
        <tr>
          <th>套装与散件搭配 (当前配装 = 100%)</th>
          <th class="r">面板攻</th>
          <th class="r">充能 / 阈值</th>
          <th class="r">个人总伤</th>
          <th class="r">全队实机秒伤</th>
          <th class="scs-col-bar">相对百分比</th>
          <th class="r">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as s, idx (`${s.suitId}-${idx}`)}
          {const pct = $derived(metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct)}
          {const suitPic = $derived(getEquipPicture(resolveSuitIcon(s.suitId)))}
          <tr
            class={s.isCurrent ? "is-cur" : ""}
            {@attach efDraggable({
              payload: { channel: "combat-suit", suitId: s.suitId, suitName: s.suitName, equipIds: [...s.equipIds] },
              ghost: { kind: "pill", badge: "套装", label: s.suitName },
            })}
          >
            <td>
              <div class="scs-title">
                <DragGrip title="拖动此套装搭配到干员标签即可换上并锁定" />
                <EnhancedImg picture={suitPic} alt={s.suitName} class="scs-sicon" />
                <strong>{s.suitName}</strong>
                {#if s.isCurrent}<span class="scs-cur-badge">当前</span>{/if}
              </div>
              <div class="scs-strip">
                <EquipThumbStrip equipIds={s.equipIds} activeSuitId={s.suitId} {forge} size="xs" />
                <span class="scs-dsum">{s.equipSummary}</span>
              </div>
            </td>
            <td class="r scs-sec">{Math.round(s.panelAtk).toLocaleString()}</td>
            <td class="r">
              <span class="scs-semi">{(s.ultChargeEff * 100).toFixed(1)}%</span>
              <span class={["scs-tag", s.meetsCharge ? "scs-ok" : "scs-warn"]}>{s.meetsCharge ? "达标" : "缺充能"}</span>
            </td>
            <td class="r scs-semi">{formatWan(s.personalDamage)}</td>
            <td class="r scs-bold">{formatWan(s.teamElapsedDps)}/s</td>
            <td>
              <DeltaBarCell
                {pct}
                {maxBar}
                tone={s.isCurrent ? "accent" : s.meetsCharge ? "ok" : "warn"}
              />
            </td>
            <td class="r">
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
  .scs-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .scs-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) { .scs-mobile { display: none; } .scs-desktop { display: block; } }
  .scs-mcard { border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 35%, transparent); padding: 0.625rem; }
  .scs-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .scs-mtop { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; }
  .scs-mleft { min-width: 0; }
  .scs-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .scs-title :global(.scs-sicon) { height: 1.5rem; width: 1.5rem; flex-shrink: 0; border-radius: 3px; border: 1px solid var(--border); background: var(--surface-subtle); object-fit: contain; padding: 2px; pointer-events: none; }
  .scs-cur-badge { border-radius: 3px; background: var(--ink); padding: 0.0625rem 0.375rem; font-size: 0.625rem; font-weight: 700; color: var(--surface); }
  .scs-strip { margin-top: 0.25rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .scs-sum, .scs-dsum { font-size: 0.6875rem; color: var(--ink-muted); }
  .scs-using { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .scs-bar { margin-top: 0.5rem; }
  .scs-mfoot { margin-top: 0.375rem; display: flex; align-items: center; justify-content: space-between; font-size: 0.6875rem; color: var(--ink-secondary); }
  .scs-mfoot strong { color: var(--ink); }
  .scs-ok { font-weight: 600; color: var(--ok); }
  .scs-warn { font-weight: 600; color: var(--warn); }
  .scs-tag { margin-left: 0.25rem; font-size: 0.6875rem; }
  .scs-table { width: 100%; min-width: 720px; border-collapse: collapse; font-size: 0.75rem; }
  .scs-table thead tr { border-bottom: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); text-align: left; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .scs-table th, .scs-table td { padding: 0.5rem; }
  .scs-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .scs-table tbody tr:last-child { border-bottom: 0; }
  .scs-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .scs-table tbody tr.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .scs-col-bar { width: 11rem; }
  .r { text-align: right; }
  .scs-sec { color: var(--ink-secondary); }
  .scs-semi { font-weight: 600; color: var(--ink); }
  .scs-bold { font-weight: 700; color: var(--ink); }
</style>
