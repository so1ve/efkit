<script lang="ts">
  import { AlertTriangle, CheckCircle2 } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { SlotChargeReport, TierSolutionReport } from "#lib/domains/combat/api.gen";
  import { CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { RESOLVED_ROLE_LABELS, ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { formatChargeMargin, formatChargeStatus, formatLimitingCast } from "#lib/i18n/combat-reports";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { EMPTY_CELL } from "#lib/utils/format";

  let {
    squad,
    solution,
    activeSlotIdx,
    onSelectSlot,
  }: {
    squad: readonly ResolvedSlotLoadout[];
    solution: TierSolutionReport;
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();

  // The solver includes tactical-item energy in its fixed-energy total.
  const talentEnergy = (ch: SlotChargeReport) => ch.flatEnergy - ch.tacticalItemEnergy;
</script>

{#snippet itemEnergy(ch: SlotChargeReport, label: string)}
  {#if ch.tacticalItemEnergy > 0 || ch.tacticalItemUses > 0}
    <span class="ef-badge ef-badge--accent ctt-item-energy">
      {label}{ch.tacticalItemEnergy > 0 ? ` +${ch.tacticalItemEnergy.toFixed(1)}` : `×${ch.tacticalItemUses}`}
    </span>
  {/if}
{/snippet}

<section class="ef-card ef-card--compact">
  <div class="ef-sec-head ctt-head">
    <h3 class="ef-sec-title">全队充能阈值与回能拆解</h3>
  </div>

  <div class="ef-resp-cards tabular-nums">
    {#each squad as slot, idx (`m-thr-${idx}-${slot.operatorId}`)}
      {const ch = $derived(solution.chargeBySlot.find((c) => c.slot === idx))}
      {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
      {#if ch}
        <button type="button" class={["ef-subcard ctt-mcard", idx === activeSlotIdx && "is-cur"]} onclick={() => onSelectSlot(idx)}>
          <div class="ctt-mtop">
            <div class="ctt-op-id">
              <OperatorAvatar name={slot.operatorId} size="xs" />
              <strong>{OPERATOR_META[slot.operatorId].name}</strong>
              <span class="ef-badge">{rl?.badge ? ROLE_BADGE_LABELS[rl.badge] : RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}</span>
            </div>
            <div class="ctt-mstat">
              {#if ch.status === "no_target" || ch.status === "hot_start_full"}
                <span class="ctt-muted">{formatChargeStatus(ch)} ({(ch.actualEff * 100).toFixed(1)}%)</span>
              {:else if ch.status === "unreachable"}
                <span class="ef-badge ef-badge--danger">{formatChargeStatus(ch)}</span>
              {:else}
                <span class="ctt-mreq">
                  需 <strong class="font-display-num">{(ch.requiredEff * 100).toFixed(1)}%</strong>
                  {#if ch.limitingCast.kind !== "none"}<small class="ctt-lim">({formatLimitingCast(ch.limitingCast)})</small>{/if}
                  / 面板 <strong class="font-display-num">{(ch.actualEff * 100).toFixed(1)}%</strong>
                </span>
                {#if ch.status === "deficit"}
                  <span class="ef-badge ef-badge--danger">{formatChargeMargin(ch.marginPctPoints)}</span>
                {:else}
                  <span class={["ef-badge", ch.status === "tight" ? "ef-badge--warn" : "ef-badge--ok"]}>{formatChargeMargin(ch.marginPctPoints)}</span>
                {/if}
              {/if}
            </div>
          </div>
          <div class="ctt-mgrid">
            <span>能量 <strong>{Math.round(ch.ultCost)}{#if ch.ultCasts > 1} <small class="ctt-casts">(×{ch.ultCasts}大)</small>{/if}</strong></span>
            <span>耗技 <strong>{ch.acceptsSpConvert ? `+${ch.baseFromSpConvert.toFixed(1)}` : EMPTY_CELL}</strong></span>
            <span>战技 <strong>+{ch.baseFromBattle.toFixed(1)}</strong></span>
            <span>连携 <strong>+{ch.baseFromCombo.toFixed(1)}</strong></span>
            {#if talentEnergy(ch) > 0}<span>固定 <strong>+{talentEnergy(ch).toFixed(1)}</strong></span>{/if}
            {@render itemEnergy(ch, CONSUMABLE_LABELS.chargeDetail)}
          </div>
        </button>
      {/if}
    {/each}
  </div>

  <div class="ef-resp-table">
    <table class="ef-table ctt-table tabular-nums">
      <thead>
        <tr>
          <th>干员 / 实际定位</th>
          <th class="is-num">大招能量</th>
          <th class="is-num">全队耗技转化</th>
          <th class="is-num">战技基础能</th>
          <th class="is-num">连携基础能</th>
          <th class="is-num">固定返能</th>
          <th class="is-num">精确充能阈值</th>
          <th class="is-num">当前面板充能</th>
          <th class="is-num">达标状态</th>
        </tr>
      </thead>
      <tbody>
        {#each squad as slot, idx (`thr-${idx}-${slot.operatorId}`)}
          {const ch = $derived(solution.chargeBySlot.find((c) => c.slot === idx))}
          {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
          {#if ch}
            <tr
              class={["ctt-row", idx === activeSlotIdx && "is-cur"]}
              tabindex="0"
              aria-selected={idx === activeSlotIdx}
              onclick={() => onSelectSlot(idx)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onSelectSlot(idx);
                }
              }}
            >
              <td>
                <div class="ctt-op-id">
                  <OperatorAvatar name={slot.operatorId} size="xs" />
                  <strong>{OPERATOR_META[slot.operatorId].name}</strong>
                  <span class="ef-badge">{rl?.badge ? ROLE_BADGE_LABELS[rl.badge] : RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}</span>
                </div>
              </td>
              <td class="is-num ctt-semi">
                {Math.round(ch.ultCost)}{#if ch.ultCasts > 1}<small class="ctt-casts"> (×{ch.ultCasts}大)</small>{/if}
              </td>
              <td class="is-num ctt-sec">{ch.acceptsSpConvert ? `+${ch.baseFromSpConvert.toFixed(1)}` : "不吃耗技"}</td>
              <td class="is-num ctt-sec">+{ch.baseFromBattle.toFixed(1)}</td>
              <td class="is-num ctt-sec">+{ch.baseFromCombo.toFixed(1)}</td>
              <td class="is-num ctt-sec">
                {talentEnergy(ch) > 0 ? `+${talentEnergy(ch).toFixed(1)}` : "0.0"}
                {@render itemEnergy(ch, CONSUMABLE_LABELS.chargeBadge)}
              </td>
              <td class="is-num">
                {#if ch.status === "no_target" || ch.status === "unreachable"}
                  <span class="ctt-big font-display-num">{EMPTY_CELL}</span>
                {:else}
                  <div class="ctt-req-cell">
                    <span class="ctt-big font-display-num">{(ch.requiredEff * 100).toFixed(1)}%</span>
                    {#if ch.limitingCast.kind !== "none"}
                      <small class="ctt-lim">{formatLimitingCast(ch.limitingCast)}</small>
                    {/if}
                  </div>
                {/if}
              </td>
              <td class="is-num ctt-big font-display-num">{(ch.actualEff * 100).toFixed(1)}%</td>
              <td class="is-num">
                {#if ch.status === "no_target"}
                  <span class="ctt-muted">{formatChargeStatus(ch)}</span>
                {:else if ch.status === "hot_start_full"}
                  <span class="ctt-status is-ok"><CheckCircle2 size={14} /><span>{formatChargeStatus(ch)}</span></span>
                {:else if ch.status === "unreachable"}
                  <span class="ctt-status is-danger"><AlertTriangle size={14} /><span>{formatChargeStatus(ch)}</span></span>
                {:else if ch.status === "deficit"}
                  <span class="ctt-status is-danger"><AlertTriangle size={14} /><span>{formatChargeMargin(ch.marginPctPoints)}</span></span>
                {:else if ch.status === "tight"}
                  <span class="ctt-status is-warn"><AlertTriangle size={14} /><span>{formatChargeMargin(ch.marginPctPoints)}</span></span>
                {:else}
                  <span class="ctt-status is-ok"><CheckCircle2 size={14} /><span>{formatChargeMargin(ch.marginPctPoints)}</span></span>
                {/if}
              </td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .ctt-head { margin-bottom: 0.625rem; }
  .ctt-mcard { display: flex; width: 100%; flex-direction: column; gap: 0.375rem; padding: 0.5rem; text-align: left; color: var(--ink); }
  .ctt-mtop { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ctt-op-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .ctt-op-id strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ctt-mstat { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; text-align: right; }
  .ctt-mreq { font-size: 0.6875rem; color: var(--ink-secondary); }
  .ctt-mreq strong { color: var(--ink); font-size: 0.75rem; }
  .ctt-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .ctt-mgrid { display: grid; grid-template-columns: repeat(auto-fit, minmax(3rem, 1fr)); gap: 0.25rem; border-top: 1px solid var(--border-subtle); padding-top: 0.35rem; font-size: 0.656rem; color: var(--ink-secondary); }
  .ctt-mgrid strong { display: block; color: var(--ink); }
  .ctt-item-energy { width: fit-content; align-self: center; white-space: nowrap; }
  .ctt-mgrid .ctt-item-energy { grid-column: span 2; }
  .ctt-table { min-width: 740px; }
  .ctt-row { cursor: pointer; }
  .ctt-semi { font-weight: 600; color: var(--ink); }
  .ctt-sec { color: var(--ink-secondary); }
  .ctt-big { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ctt-casts { font-size: 0.656rem; font-weight: 700; color: var(--auto); }
  .ctt-req-cell { display: inline-flex; flex-direction: column; align-items: flex-end; line-height: 1.2; }
  .ctt-lim { font-size: 0.625rem; font-weight: 500; color: var(--ink-muted); }
  .ctt-status { display: inline-flex; align-items: center; justify-content: flex-end; gap: 0.25rem; font-weight: 600; }
  .ctt-status.is-danger { font-weight: 700; color: var(--danger); }
  .ctt-status.is-warn { color: var(--warn); }
  .ctt-status.is-ok { color: var(--ok); }
</style>
