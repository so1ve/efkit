<script lang="ts">
  import { resolveSuitIcon, type SlotLoadoutState, type SuitTableRowReport } from "#lib/combat";
  import { DragGrip, efDraggable, formatWan } from "#ui/index";
  import EquipMiniStrip from "../EquipMiniStrip.svelte";
  import RelativePctBar from "./RelativePctBar.svelte";
  import type { ChangeSlotFn, MetricBasis } from "./types";

  let {
    rows,
    metricBasis,
    activeSlotIdx,
    focusSlot,
    onChangeSlot,
  }: {
    rows: readonly SuitTableRowReport[];
    metricBasis: MetricBasis;
    activeSlotIdx: number;
    focusSlot: SlotLoadoutState;
    onChangeSlot: ChangeSlotFn;
  } = $props();

  const maxBar = $derived(
    Math.max(110, ...rows.map((x) => (metricBasis === "personal" ? x.relPersonalPct : x.relTeamPct)))
  );

  function applySuit(s: SuitTableRowReport) {
    onChangeSlot(
      activeSlotIdx,
      {
        ...focusSlot,
        equipIds: [...s.equipIds],
        equipLocked: [true, true, true, true],
      },
      `切换「${focusSlot.operatorName}」装备为 ${s.suitName}`
    );
  }
</script>

<div class="sss-root">
  <div class="sss-mobile tabular-nums">
    {#each rows as s, idx (`m-suit-${s.suitId}-${idx}`)}
      {const pct = $derived(metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct)}
      <div class={["sss-mcard", s.isCurrent && "is-cur"]}>
        <div class="sss-mtop">
          <div class="sss-mleft">
            <div class="sss-mtitle">
              <img
                src={resolveSuitIcon(s.suitId)}
                alt={s.suitName}
                loading="lazy"
                draggable="false"
                class="sss-sicon"
              />
              <strong>{s.suitName}</strong>
              {#if s.isCurrent}
                <span class="sss-cur-badge">当前</span>
              {/if}
            </div>
            <div class="sss-mstrip">
              <EquipMiniStrip
                equipIds={s.equipIds}
                activeSuitId={s.suitId}
                forge={focusSlot.equipForge ?? 3}
                size="xs"
              />
              <span class="sss-msum">{s.equipSummary}</span>
            </div>
          </div>
          {#if s.isCurrent}
            <span class="sss-using">使用中</span>
          {:else}
            <button type="button" class="sss-swap-btn" onclick={() => applySuit(s)}>换上</button>
          {/if}
        </div>

        <div class="sss-bar">
          <RelativePctBar
            {pct}
            {maxBar}
            color={s.isCurrent ? "var(--accent-bright)" : s.meetsCharge ? "var(--ok)" : "var(--warn)"}
          />
        </div>

        <div class="sss-mfoot">
          <span>
            攻 {Math.round(s.panelAtk).toLocaleString()} / 充 {(s.ultChargeEff * 100).toFixed(1)}%
            {#if s.meetsCharge}
              <span class="sss-ok">达标</span>
            {:else}
              <span class="sss-warn">缺充能</span>
            {/if}
          </span>
          <span>
            个人 <strong>{formatWan(s.personalDamage)}</strong> / 全队
            <strong>{formatWan(s.teamElapsedDps)}/s</strong>
          </span>
        </div>
      </div>
    {/each}
  </div>

  <div class="sss-desktop">
    <table class="sss-table tabular-nums">
      <thead>
        <tr>
          <th>套装与散件搭配 (当前配装 = 100%)</th>
          <th class="r">面板攻</th>
          <th class="r">充能 / 阈值</th>
          <th class="r">个人总伤</th>
          <th class="r">全队实机秒伤</th>
          <th class="sss-col-bar">相对百分比</th>
          <th class="r">操作</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as s, idx (`${s.suitId}-${idx}`)}
          {const pct = $derived(metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct)}
          <tr
            class={s.isCurrent ? "is-cur" : ""}
            {@attach efDraggable({
              payload: {
                channel: "combat-suit",
                suitId: s.suitId,
                suitName: s.suitName,
                equipIds: [...s.equipIds],
              },
              ghost: {
                kind: "pill",
                badge: "套装",
                label: s.suitName,
                iconUrl: resolveSuitIcon(s.suitId),
              },
            })}
          >
            <td>
              <div class="sss-dtitle">
                <DragGrip title="拖动此套装搭配到干员卡片即可换上并锁定" />
                <img
                  src={resolveSuitIcon(s.suitId)}
                  alt={s.suitName}
                  loading="lazy"
                  draggable="false"
                  class="sss-sicon"
                />
                <strong>{s.suitName}</strong>
                {#if s.isCurrent}
                  <span class="sss-cur-badge">当前</span>
                {/if}
              </div>
              <div class="sss-dstrip">
                <EquipMiniStrip
                  equipIds={s.equipIds}
                  activeSuitId={s.suitId}
                  forge={focusSlot.equipForge ?? 3}
                  size="xs"
                />
                <span class="sss-dsum">{s.equipSummary}</span>
              </div>
            </td>
            <td class="r sss-sec">{Math.round(s.panelAtk).toLocaleString()}</td>
            <td class="r">
              <span class="sss-semi">{(s.ultChargeEff * 100).toFixed(1)}%</span>
              {#if s.meetsCharge}
                <span class="sss-tag sss-ok">达标</span>
              {:else}
                <span class="sss-tag sss-warn">缺充能</span>
              {/if}
            </td>
            <td class="r sss-semi">{formatWan(s.personalDamage)}</td>
            <td class="r sss-bold">{formatWan(s.teamElapsedDps)}/s</td>
            <td>
              <RelativePctBar
                {pct}
                {maxBar}
                color={s.isCurrent ? "var(--accent-bright)" : s.meetsCharge ? "var(--ok)" : "var(--warn)"}
              />
            </td>
            <td class="r">
              {#if s.isCurrent}
                <span class="sss-using">使用中</span>
              {:else}
                <button type="button" class="sss-desk-btn" onclick={() => applySuit(s)}>换上</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .sss-root { margin-top: 0.75rem; }
  .sss-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .sss-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) {
    .sss-mobile { display: none; }
    .sss-desktop { display: block; }
  }
  .sss-mcard {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 35%, transparent);
    padding: 0.625rem;
  }
  .sss-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .sss-mtop { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; }
  .sss-mleft { min-width: 0; }
  .sss-mtitle, .sss-dtitle { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .sss-sicon {
    height: 1.5rem;
    width: 1.5rem;
    flex-shrink: 0;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    object-fit: contain;
    padding: 2px;
  }
  .sss-cur-badge {
    border-radius: 3px;
    background: var(--ink);
    padding: 0.0625rem 0.375rem;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--surface);
  }
  .sss-mstrip, .sss-dstrip { margin-top: 0.25rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .sss-msum {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.6875rem;
    color: var(--ink-muted);
  }
  .sss-dsum { font-size: 0.6875rem; color: var(--ink-muted); }
  .sss-using { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .sss-swap-btn {
    display: inline-flex;
    height: 1.75rem;
    flex-shrink: 0;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.625rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .sss-bar { margin-top: 0.5rem; }
  .sss-mfoot {
    margin-top: 0.375rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .sss-mfoot strong { color: var(--ink); }
  .sss-ok { font-weight: 600; color: var(--ok); }
  .sss-warn { font-weight: 600; color: var(--warn); }
  .sss-tag { margin-left: 0.25rem; font-size: 0.6875rem; }
  .sss-table { width: 100%; min-width: 720px; border-collapse: collapse; font-size: 0.75rem; }
  .sss-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .sss-table th, .sss-table td { padding: 0.5rem; }
  .sss-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .sss-table tbody tr:last-child { border-bottom: 0; }
  .sss-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .sss-table tbody tr.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .sss-col-bar { width: 11rem; }
  .r { text-align: right; }
  .sss-sec { color: var(--ink-secondary); }
  .sss-semi { font-weight: 600; color: var(--ink); }
  .sss-bold { font-weight: 700; color: var(--ink); }
  .sss-desk-btn {
    display: inline-flex;
    height: 1.5rem;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .sss-desk-btn:hover { border-color: var(--accent); background: var(--accent-bg); }
</style>
