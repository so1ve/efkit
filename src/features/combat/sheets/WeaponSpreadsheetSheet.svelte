<script lang="ts">
  import {
    COMBAT_CATALOG,
    decomposeWeaponRanks,
    formatWeaponPotentialLabel,
    getCombatOperator,
    type SlotLoadoutState,
    type WeaponTableRowReport,
  } from "#lib/combat";
  import { DragGrip, efDraggable, formatWan, rarityColorVar } from "#ui/index";
  import WeaponPotentialInlineControl from "../WeaponPotentialInlineControl.svelte";
  import type { ChangeSlotFn, MetricBasis } from "./types";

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
      title: "常用对比口径：所有 6★ 武器按 0潜、所有 5★ 及以下武器按 5潜满潜横向对比",
    },
  ];

  let {
    rows,
    metricBasis,
    activeSlotIdx,
    focusSlot,
    onChangeSlot,
  }: {
    rows: readonly WeaponTableRowReport[];
    metricBasis: MetricBasis;
    activeSlotIdx: number;
    focusSlot: SlotLoadoutState;
    onChangeSlot: ChangeSlotFn;
  } = $props();

  const curEquippedPot = $derived(decomposeWeaponRanks(focusSlot.weaponRanks).potential);
  let globalPotMode = $state<WeaponPotentialMode>("0");
  let perWeaponPot = $state<Record<string, number>>({});

  $effect(() => {
    void activeSlotIdx;
    void focusSlot.operatorName;
    globalPotMode = String(curEquippedPot) as WeaponPotentialMode;
    perWeaponPot = {};
  });

  function resolvePotForWeapon(w: WeaponTableRowReport): number {
    if (perWeaponPot[w.weaponId] !== undefined) return perWeaponPot[w.weaponId]!;
    if (globalPotMode === "smart_6p0_5p5") return w.rarity >= 6 ? 0 : 5;
    return Number(globalPotMode) || 0;
  }

  const resolvedRows = $derived.by(() => {
    const mapped = rows.map((w) => {
      const pot = Math.max(0, Math.min(5, resolvePotForWeapon(w)));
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
      const va =
        metricBasis === "personal"
          ? (a.activeTier?.personalDamage ?? 0)
          : (a.activeTier?.teamElapsedDps ?? 0);
      const vb =
        metricBasis === "personal"
          ? (b.activeTier?.personalDamage ?? 0)
          : (b.activeTier?.teamElapsedDps ?? 0);
      return vb - va;
    });
  });

  const maxBar = $derived(
    Math.max(
      115,
      ...resolvedRows.map(({ activeTier, maxTier }) => {
        const curPct =
          metricBasis === "personal"
            ? (activeTier?.relPersonalPct ?? 100)
            : (activeTier?.relTeamPct ?? 100);
        const ceilPct =
          metricBasis === "personal"
            ? (maxTier?.relPersonalPct ?? curPct)
            : (maxTier?.relTeamPct ?? curPct);
        return Math.max(curPct, ceilPct);
      })
    )
  );

  const focusOpWeaponType = $derived(
    getCombatOperator(focusSlot.operatorId || focusSlot.operatorName)?.weaponType ?? 1
  );
  const curWeaponMeta = $derived(COMBAT_CATALOG.weapons[focusSlot.weaponId]);
  const hasRowOverrides = $derived(Object.keys(perWeaponPot).length > 0);

  function equipWeapon(w: WeaponTableRowReport, pot: number, ranks: readonly number[]) {
    onChangeSlot(
      activeSlotIdx,
      {
        ...focusSlot,
        weaponId: w.weaponId,
        weaponRanks: [ranks[0] ?? 0, ranks[1] ?? 0, ranks[2] ?? 0],
        weaponLocked: true,
      },
      `切换「${focusSlot.operatorName}」武器为 ${w.weaponName} (${formatWeaponPotentialLabel(pot)})`
    );
  }
</script>

<div class="wss-root">
  <div class="wss-bar">
    <div class="wss-bar-left">
      <span class="wss-lbl">对比潜能</span>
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
        <button type="button" class="wss-reset-btn" onclick={() => (perWeaponPot = {})}>
          恢复统一潜能
        </button>
      {/if}
    </div>

    <span class="wss-base">
      100% 基准:
      <strong>
        {curWeaponMeta ? curWeaponMeta.name : "当前武器"}
        ({formatWeaponPotentialLabel(curEquippedPot)})
      </strong>
    </span>
  </div>

  <!-- Mobile cards -->
  <div class="wss-mobile tabular-nums">
    {#each resolvedRows as { row: w, pot, isRowOverridden, activeTier, maxTier } (`m-wpn-${w.weaponId}`)}
      {#if activeTier}
        {const pct = $derived(metricBasis === "personal" ? activeTier.relPersonalPct : activeTier.relTeamPct)}
        {const maxPct = $derived(metricBasis === "personal" ? (maxTier?.relPersonalPct ?? pct) : (maxTier?.relTeamPct ?? pct))}
        {const solidWidth = $derived(Math.max(4, Math.min(100, (pct / maxBar) * 100)))}
        {const ceilingWidth = $derived(Math.max(solidWidth, Math.min(100, (maxPct / maxBar) * 100)))}
        {const isExactEquipped = $derived(w.isCurrentWeapon && pot === curEquippedPot)}
        {const wMeta = $derived(COMBAT_CATALOG.weapons[w.weaponId])}
        <div class={["wss-mcard", w.isCurrentWeapon && "is-cur"]}>
          <div class="wss-mtop">
            <div class="wss-mid">
              {#if wMeta?.icon}
                <img src={wMeta.icon} alt={w.weaponName} draggable="false" class="wss-micon" />
              {/if}
              <div class="wss-mmeta">
                <div class="wss-mname-row">
                  <strong>{w.weaponName}</strong>
                  <span class="wss-rarity" style={`color:${rarityColorVar(w.rarity)};`}>{w.rarity}★</span>
                  {#if w.isSignature}
                    <span class="wss-badge is-sig">首推</span>
                  {:else if w.isRecommended}
                    <span class="wss-badge">推荐</span>
                  {/if}
                  {#if w.isCurrentWeapon}
                    <span class="wss-badge is-ink">当前</span>
                  {/if}
                </div>
                {#if w.skillSummary}
                  <div class="wss-msum">{w.skillSummary}</div>
                {/if}
              </div>
            </div>

            <div class="wss-macts">
              <WeaponPotentialInlineControl
                weaponName={w.weaponName}
                value={pot}
                isOverridden={isRowOverridden}
                onchange={(nextPot) => (perWeaponPot = { ...perWeaponPot, [w.weaponId]: nextPot })}
              />
              {#if isExactEquipped}
                <span class="wss-using">使用中</span>
              {:else}
                <button
                  type="button"
                  class="wss-swap-btn"
                  onclick={() => equipWeapon(w, pot, activeTier.weaponRanks)}
                >
                  换上
                </button>
              {/if}
            </div>
          </div>

          <div class="wss-bar-row">
            <div class="wss-track">
              {#if ceilingWidth > solidWidth + 0.5}
                <div class="wss-ceil" style={`width:${ceilingWidth}%;`}></div>
              {/if}
              <div
                class={["wss-fill", w.isCurrentWeapon && "is-cur"]}
                style={`width:${solidWidth}%;`}
              ></div>
            </div>
            <span class="wss-pct font-display-num">{pct.toFixed(1)}%</span>
          </div>

          <div class="wss-mfoot">
            <span>
              攻 {Math.round(activeTier.panelAtk).toLocaleString()} / 充
              <span class={activeTier.meetsCharge ? "" : "wss-warn"}>
                {(activeTier.ultChargeEff * 100).toFixed(1)}%
              </span>
            </span>
            <span>
              个人 <strong>{formatWan(activeTier.personalDamage)}</strong> / 全队
              <strong>{formatWan(activeTier.teamElapsedDps)}/s</strong>
            </span>
          </div>
        </div>
      {/if}
    {/each}
  </div>

  <!-- Desktop table -->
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
        {#each resolvedRows as { row: w, pot, isRowOverridden, activeTier, maxTier, minTier } (w.weaponId)}
          {#if activeTier}
            {const pct = $derived(metricBasis === "personal" ? activeTier.relPersonalPct : activeTier.relTeamPct)}
            {const maxPct = $derived(metricBasis === "personal" ? (maxTier?.relPersonalPct ?? pct) : (maxTier?.relTeamPct ?? pct))}
            {const minPct = $derived(metricBasis === "personal" ? (minTier?.relPersonalPct ?? pct) : (minTier?.relTeamPct ?? pct))}
            {const solidWidth = $derived(Math.max(4, Math.min(100, (pct / maxBar) * 100)))}
            {const ceilingWidth = $derived(Math.max(solidWidth, Math.min(100, (maxPct / maxBar) * 100)))}
            {const isExactEquipped = $derived(w.isCurrentWeapon && pot === curEquippedPot)}
            {const wMeta = $derived(COMBAT_CATALOG.weapons[w.weaponId])}
            <tr
              class={w.isCurrentWeapon ? "is-cur" : ""}
              {@attach efDraggable({
                payload: {
                  channel: "combat-weapon",
                  weaponId: w.weaponId,
                  weaponName: w.weaponName,
                  weaponType: focusOpWeaponType,
                  weaponRanks: [...activeTier.weaponRanks],
                },
                ghost: {
                  kind: "pill",
                  badge: "武器",
                  label: `${w.weaponName} ${formatWeaponPotentialLabel(pot)}`,
                  iconUrl: wMeta?.icon,
                },
              })}
            >
              <td>
                <div class="wss-dcell">
                  <DragGrip title="拖动武器到上方干员卡片即可换上" />
                  {#if wMeta?.icon}
                    <img src={wMeta.icon} alt={w.weaponName} draggable="false" class="wss-dicon" />
                  {/if}
                  <div class="wss-mmeta">
                    <div class="wss-mname-row">
                      <strong>{w.weaponName}</strong>
                      <span class="wss-rarity" style={`color:${rarityColorVar(w.rarity)};`}>{w.rarity}★</span>
                      {#if w.isSignature}
                        <span class="wss-badge is-sig">首推</span>
                      {:else if w.isRecommended}
                        <span class="wss-badge">推荐</span>
                      {/if}
                      {#if w.isCurrentWeapon}
                        <span class="wss-badge is-ink">当前武器</span>
                      {/if}
                    </div>
                    {#if w.skillSummary}
                      <div class="wss-dsum">{w.skillSummary}</div>
                    {/if}
                  </div>
                </div>
              </td>
              <td class="c nowrap">
                <WeaponPotentialInlineControl
                  weaponName={w.weaponName}
                  value={pot}
                  isOverridden={isRowOverridden}
                  onchange={(nextPot) => (perWeaponPot = { ...perWeaponPot, [w.weaponId]: nextPot })}
                />
              </td>
              <td class="r wss-sec">
                <div>{Math.round(activeTier.panelAtk).toLocaleString()}</div>
                <div class={["wss-chg", !activeTier.meetsCharge && "wss-warn"]}>
                  {(activeTier.ultChargeEff * 100).toFixed(1)}%{!activeTier.meetsCharge ? " 缺充能" : ""}
                </div>
              </td>
              <td class="r wss-semi">{formatWan(activeTier.personalDamage)}</td>
              <td class="r wss-bold">{formatWan(activeTier.teamElapsedDps)}/s</td>
              <td title={`0潜 ${minPct.toFixed(1)}% -> 满潜 ${maxPct.toFixed(1)}%`}>
                <div class="wss-bar-row">
                  <div class="wss-track wss-track--lg">
                    {#if ceilingWidth > solidWidth + 0.5}
                      <div class="wss-ceil" style={`width:${ceilingWidth}%;`}></div>
                    {/if}
                    <div
                      class={["wss-fill", w.isCurrentWeapon && "is-cur"]}
                      style={`width:${solidWidth}%;`}
                    ></div>
                  </div>
                  <span class="wss-pct font-display-num">{pct.toFixed(1)}%</span>
                </div>
              </td>
              <td class="r nowrap">
                {#if isExactEquipped}
                  <span class="wss-using">使用中</span>
                {:else}
                  <button
                    type="button"
                    class="wss-apply-link"
                    title={`将该武器 (${formatWeaponPotentialLabel(pot)}) 应用到上方干员卡片`}
                    onclick={() => equipWeapon(w, pot, activeTier.weaponRanks)}
                  >
                    应用
                  </button>
                {/if}
              </td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .wss-root { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.625rem; }
  .wss-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    padding: 0.375rem 0.625rem;
    font-size: 0.75rem;
  }
  .wss-bar-left { display: flex; min-width: 0; max-width: 100%; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .wss-lbl { flex-shrink: 0; font-weight: 600; color: var(--ink-secondary); }
  .wss-group {
    display: flex;
    max-width: 100%;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 2px;
  }
  @media (min-width: 640px) {
    .wss-group { flex-wrap: nowrap; }
  }
  .wss-pot-btn {
    height: 1.5rem;
    border: 0;
    border-radius: 3px;
    background: transparent;
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  .wss-pot-btn:hover { background: var(--surface-subtle); color: var(--ink); }
  .wss-pot-btn.is-active { background: var(--ink); font-weight: 700; color: var(--surface); }
  .wss-reset-btn {
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.125rem 0.375rem;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-secondary);
  }
  .wss-reset-btn:hover { color: var(--ink); }
  .wss-base { font-size: 0.6875rem; color: var(--ink-muted); }
  .wss-base strong { font-weight: 600; color: var(--ink-secondary); }
  .wss-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .wss-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) {
    .wss-mobile { display: none; }
    .wss-desktop { display: block; }
  }
  .wss-mcard {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 35%, transparent);
    padding: 0.625rem;
  }
  .wss-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .wss-mtop { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; flex-wrap: wrap; }
  .wss-mid { display: flex; min-width: 0; align-items: center; gap: 0.5rem; flex: 1; }
  .wss-micon { height: 2rem; width: 2rem; flex-shrink: 0; border-radius: 3px; background: var(--surface-subtle); object-fit: contain; }
  .wss-dicon { height: 1.75rem; width: 1.75rem; flex-shrink: 0; border-radius: 3px; background: var(--surface-subtle); object-fit: contain; }
  .wss-mmeta { min-width: 0; }
  .wss-mname-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; color: var(--ink); }
  .wss-rarity { font-size: 0.6875rem; font-weight: 600; }
  .wss-badge {
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0.0625rem 0.25rem;
    font-size: 0.625rem;
    color: var(--ink-secondary);
  }
  .wss-badge.is-sig { border-color: transparent; background: var(--accent-bright); font-weight: 700; color: var(--accent-ink); }
  .wss-badge.is-ink { border-color: transparent; background: var(--ink); font-weight: 700; color: var(--surface); }
  .wss-msum {
    margin-top: 0.125rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.656rem;
    color: var(--ink-muted);
  }
  .wss-dsum { margin-top: 0.125rem; font-size: 0.656rem; color: var(--ink-muted); }
  .wss-macts { display: flex; flex-shrink: 0; align-items: center; gap: 0.375rem; }
  .wss-using { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .wss-swap-btn {
    display: inline-flex;
    height: 1.75rem;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .wss-bar-row { margin-top: 0.5rem; display: flex; align-items: center; gap: 0.5rem; }
  .wss-desktop .wss-bar-row { margin-top: 0; }
  .wss-track {
    position: relative;
    height: 0.5rem;
    flex: 1;
    overflow: hidden;
    border-radius: 999px;
    background: var(--surface-subtle);
  }
  .wss-track--lg { height: 0.625rem; }
  .wss-ceil {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--cat-op) 25%, transparent);
  }
  .wss-fill {
    position: relative;
    height: 100%;
    border-radius: 999px;
    background: var(--cat-op);
  }
  .wss-fill.is-cur { background: var(--accent-bright); }
  .wss-pct { width: 3rem; flex-shrink: 0; text-align: right; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .wss-mfoot {
    margin-top: 0.375rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .wss-mfoot strong { color: var(--ink); }
  .wss-warn { font-weight: 600; color: var(--warn); }
  .wss-table { width: 100%; min-width: 720px; border-collapse: collapse; font-size: 0.75rem; }
  .wss-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .wss-table th, .wss-table td { padding: 0.5rem; }
  .wss-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .wss-table tbody tr:last-child { border-bottom: 0; }
  .wss-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .wss-table tbody tr.is-cur { background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .wss-col-bar { width: 12rem; }
  .wss-col-act { width: 3rem; }
  .r { text-align: right; }
  .c { text-align: center; }
  .nowrap { white-space: nowrap; }
  .wss-dcell { display: flex; align-items: center; gap: 0.5rem; }
  .wss-sec { color: var(--ink-secondary); }
  .wss-chg { font-size: 0.625rem; color: var(--ink-muted); }
  .wss-semi { font-weight: 600; color: var(--ink); }
  .wss-bold { font-weight: 700; color: var(--ink); }
  .wss-apply-link {
    border: 0;
    background: transparent;
    padding: 0;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-secondary);
    text-underline-offset: 2px;
  }
  .wss-apply-link:hover { color: var(--ink); text-decoration: underline; }
</style>
