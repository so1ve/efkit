<script lang="ts">
  import { ChevronDown, ChevronUp, ShieldAlert } from "@lucide/svelte";
  import { getEssenceCatalog, termName } from "#lib/domains/essence/catalog";
  import { prioritizeSpotCoverage, recommendEssenceSpots } from "#lib/domains/essence/route";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";

  let {
    activeTargetIds,
    effectiveFocusId,
    regionFilter,
    onFocusWeapon,
  }: {
    activeTargetIds: string[];
    effectiveFocusId: string | null;
    regionFilter: "all" | "四号谷地" | "武陵";
    onFocusWeapon: (wid: string | null) => void;
  } = $props();

  let showZeroSpots = $state(false);

  const catalog = $derived(getEssenceCatalog());
  const mode = $derived(essenceStore.mode);
  const focusedWeapon = $derived(effectiveFocusId ? catalog.weapons[effectiveFocusId] : undefined);

  const recommendations = $derived(
    recommendEssenceSpots(activeTargetIds, mode, effectiveFocusId),
  );
  const filtered = $derived.by(() => {
    const regional = recommendations.filter(
      (r) => regionFilter === "all" || r.spot.region === regionFilter,
    );
    return effectiveFocusId ? regional : prioritizeSpotCoverage(regional, mode);
  });
  const matching = $derived(
    filtered.filter((r) =>
      mode === "engrave" ? r.bestEngrave.hitOutcomesOutOf24 > 0 : r.rawOutcomesOutOf320 > 0,
    ),
  );
  const nonMatching = $derived(
    filtered.filter((r) =>
      mode === "engrave" ? r.bestEngrave.hitOutcomesOutOf24 === 0 : r.rawOutcomesOutOf320 === 0,
    ),
  );
</script>

<div class="er-body">
  {#if activeTargetIds.length === 0}
    <div class="ef-empty">左侧暂无未毕业的目标武器。请添加需要刷基质的武器，或取消某把武器的「已毕业」标记。</div>
  {:else if matching.length === 0}
    <div class="ef-empty">
      {focusedWeapon
        ? `当前地区筛选下没有可掉落「${focusedWeapon.name}」毕业基质的淤积点，请切换为「全地区」。`
        : "当前地区筛选下没有可掉落目标武器毕业基质的淤积点，请切换为「全地区」。"}
    </div>
  {:else}
    {#each matching as rec, idx (rec.spot.id)}
      {const { spot, bestEngrave, rawCompatibleTargets } = $derived(rec)}
      {const isTop = $derived(idx === 0)}
      {const hitPct = $derived(
        focusedWeapon
          ? (mode === "engrave" ? 1 / 24 : 1 / 320) * 100
          : (mode === "engrave" ? bestEngrave.hitProbPerDrop : rec.rawHitProbPerDrop) * 100,
      )}
      {const covered = $derived(mode === "engrave" ? bestEngrave.matchedTargets : rawCompatibleTargets)}
      {const coveredIds = $derived(new Set(covered.map((w) => w.id)))}
      {const altTargets = $derived(rawCompatibleTargets.filter((w) => !coveredIds.has(w.id)))}

      <article class={["er-card", isTop && "is-top"]}>
        <div class="er-card-head">
          <div class="er-spot-meta">
            <div class="er-spot-title">
              <span class={["ef-badge tabular-nums", isTop && "ef-badge--solid-accent"]}>#{idx + 1}</span>
              <h3>{spot.fullName}</h3>
              <span class="ef-badge">
                <EnhancedImg
                  picture={getItemPicture(spot.ticketIcon)}
                  alt={spot.ticketName}
                  class="er-ticket"
                />
                <span>{spot.region}</span>
              </span>
            </div>
            <div class="er-muted tabular-nums">
              单次消耗 {spot.stamina} 理智<span class="ef-divider-slash">/</span>该点总池可出 {rawCompatibleTargets.length} 把目标武器
            </div>
          </div>

          <div class="er-prob-box">
            <div class="er-prob-val">
              <span class="font-display-num">{hitPct.toFixed(2)}%</span>
              <small>/ 金基质</small>
            </div>
            <div class="er-prob-sub tabular-nums">
              {#if focusedWeapon}
                {#if mode === "engrave"}
                  {covered.length > 1
                    ? `1/24 命中该武器（顺带 +${covered.length - 1} 把，合刷 ${(bestEngrave.hitProbPerDrop * 100).toFixed(2)}%）`
                    : "1 / 24 毕业组合（单武器聚焦）"}
                {:else}
                  {covered.length > 1 ? `1/320 命中（同池 ${covered.length} 把）` : "1 / 320 毕业组合"}
                {/if}
              {:else if mode === "engrave"}
                {bestEngrave.hitOutcomesOutOf24} / 24 毕业组合（同时刷 {covered.length} 把）
              {:else}
                {rec.rawOutcomesOutOf320} / 320 毕业组合（覆盖 {covered.length} 把）
              {/if}
            </div>
          </div>
        </div>

        {#if mode === "engrave"}
          <div class="er-blueprint">
            <div class="er-bp-col">
              <div class="er-bp-label">预刻写基础属性（勾选这 3 项）</div>
              <div class="er-bp-pills">
                {#each bestEngrave.primThree as tid (tid)}
                  <span class="er-prim">{termName(tid)}</span>
                {/each}
              </div>
            </div>
            <div class="er-bp-col">
              <div class="er-bp-label">预刻写锁定项（锁定这 1 项{bestEngrave.lockKind === "sec" ? "附加属性" : "技能属性"}）</div>
              <div><span class="er-lock">{termName(bestEngrave.lockTermId)}</span></div>
            </div>
          </div>
        {/if}

        <div class="er-targets">
          <span class="er-t-label">{focusedWeapon ? "聚焦命中：" : "命中目标："}</span>
          {#each covered as w (w.id)}
            {const thisFocused = $derived(effectiveFocusId === w.id)}
            {#if activeTargetIds.length > 1}
              <button
                type="button"
                class={["ef-btn ef-btn--xs", thisFocused && "is-focused"]}
                onclick={() => onFocusWeapon(thisFocused ? null : w.id)}
              >
                <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="er-wpn-ic" />
                <span>{w.name}</span>
              </button>
            {:else}
              <span class="ef-badge">
                <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="er-wpn-ic" />
                <span>{w.name}</span>
              </span>
            {/if}
          {/each}

          {#if mode === "engrave" && altTargets.length > 0}
            <span class="ef-divider-slash">/</span>
            <span class="er-muted">同点换刻写可刷：</span>
            {#each altTargets as w (w.id)}
              <button type="button" class="ef-btn ef-btn--xs er-alt" onclick={() => onFocusWeapon(w.id)}>
                <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="er-wpn-ic" />
                <span>{w.name}</span>
              </button>
            {/each}
          {/if}
        </div>

        {#if mode === "engrave" && bestEngrave.bonusWeapons.length > 0}
          <div class="er-bonus">
            <span class="er-bonus-label">
              <ShieldAlert size={13} color="var(--warn)" />同方案顺带毕业（出货勿拆）：
            </span>
            {#each bestEngrave.bonusWeapons.slice(0, 6) as bw (bw.id)}
              <span class="ef-badge" title="{bw.name} ({bw.rarity}★)：{bw.terms.map(termName).join(' + ')}">
                <EnhancedImg picture={getWeaponPicture(bw.icon)} alt={bw.name} class="er-wpn-ic" />
                <span>{bw.name}</span>
                <span style:color={rarityColorVar(bw.rarity)}>{bw.rarity}★</span>
              </span>
            {/each}
            {#if bestEngrave.bonusWeapons.length > 6}
              <span class="er-muted">等 {bestEngrave.bonusWeapons.length} 把</span>
            {/if}
          </div>
        {/if}
      </article>
    {/each}

    {#if nonMatching.length > 0}
      <div>
        <button type="button" class="er-zero-toggle" onclick={() => (showZeroSpots = !showZeroSpots)}>
          <span>
            {showZeroSpots ? "收起" : "查看"}其余 {nonMatching.length} 个不掉落{focusedWeapon ? `「${focusedWeapon.name}」` : "当前目标"}的淤积点
          </span>
          {#if showZeroSpots}<ChevronUp size={14} />{:else}<ChevronDown size={14} />{/if}
        </button>
        {#if showZeroSpots}
          <div class="er-zero-grid">
            {#each nonMatching as r (r.spot.id)}
              <div class="er-zero-row"><span>{r.spot.fullName}</span><span>{r.spot.region}</span></div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .er-body { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; }
  .er-card { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; border-radius: 6px; border: 1px solid var(--border); background: var(--surface); }
  .er-card.is-top { border-color: var(--accent); background: var(--surface-raised); }
  .er-card-head { display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: 0.5rem; }
  .er-spot-meta { display: flex; flex-direction: column; gap: 0.25rem; }
  .er-spot-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .er-spot-title h3 { margin: 0; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  :global(.er-ticket) { width: 0.875rem; height: 0.875rem; object-fit: contain; }
  .er-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .er-prob-box { text-align: right; }
  .er-prob-val { display: flex; align-items: baseline; justify-content: flex-end; gap: 0.25rem; line-height: 1; }
  .er-prob-val span { font-size: 1.5rem; font-weight: 600; color: var(--ink); }
  .er-prob-val small { font-size: 0.6875rem; color: var(--ink-muted); }
  .er-prob-sub { margin-top: 0.25rem; font-size: 0.6875rem; font-weight: 500; color: var(--ok); }
  .er-blueprint { display: grid; grid-template-columns: 1fr; gap: 0.625rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); }
  @media (min-width: 640px) { .er-blueprint { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .er-bp-col { display: flex; flex-direction: column; gap: 0.35rem; }
  .er-bp-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .er-bp-pills { display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .er-prim { padding: 0.2rem 0.5rem; border-radius: 4px; border: 1px solid var(--border-strong); background: var(--surface); font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .er-lock { display: inline-flex; padding: 0.2rem 0.55rem; border-radius: 4px; background: var(--accent-bright); color: var(--accent-ink); font-size: 0.75rem; font-weight: 700; }
  .er-targets { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; }
  .er-t-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  :global(.er-wpn-ic) { width: 0.9rem; height: 0.9rem; object-fit: contain; }
  .is-focused { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .er-alt { border-style: dashed; border-color: var(--border-strong); }
  .er-bonus { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle); font-size: 0.6875rem; color: var(--ink-muted); }
  .er-bonus-label { display: inline-flex; align-items: center; gap: 0.25rem; font-weight: 500; color: var(--ink-secondary); }
  .er-zero-toggle { display: inline-flex; align-items: center; gap: 0.25rem; border: 0; padding: 0; background: transparent; color: var(--ink-muted); font-size: 0.75rem; }
  .er-zero-toggle:hover { color: var(--ink); }
  .er-zero-grid { display: grid; grid-template-columns: 1fr; gap: 0.35rem; margin-top: 0.5rem; }
  @media (min-width: 640px) { .er-zero-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .er-zero-row { display: flex; justify-content: space-between; padding: 0.5rem 0.75rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); font-size: 0.75rem; color: var(--ink-muted); }
</style>
