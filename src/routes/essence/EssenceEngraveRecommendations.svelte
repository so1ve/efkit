<script lang="ts">
  import { AlertTriangle, Lock, ShieldAlert } from "@lucide/svelte";
  import { RadioGroup, mergeProps } from "bits-ui";
  import {
    getEssenceCatalog,
    getEssenceWeapon,
    termName,
    type EssenceWeapon,
  } from "#lib/domains/essence/catalog";
  import {
    buildEssenceFarmingRoute,
    groupWeaponsByEssence,
    recommendEssenceSpots,
    type EssenceRouteOption,
    type EssenceRouteStop,
  } from "#lib/domains/essence/route";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { weaponHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import CollapsibleSection from "#lib/components/ui/CollapsibleSection.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import Tooltip from "#lib/components/ui/Tooltip.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";

  let {
    activeTargetIds,
    effectiveFocusId,
    regionFilter,
    onFocusWeapon,
    onResetRegion,
  }: {
    activeTargetIds: string[];
    effectiveFocusId: string | null;
    regionFilter: string;
    onFocusWeapon: (wid: string | null) => void;
    onResetRegion?: () => void;
  } = $props();

  const BONUS_COLLAPSE_LIMIT = 6;

  let showAllMatchingSpots = $state(false);
  let showZeroSpots = $state(false);
  let selectedAltByStop = $state<Record<string, string>>({});
  let expandedBonusKeys = $state<Record<string, boolean>>({});

  const catalog = $derived(getEssenceCatalog());
  const mode = $derived(essenceStore.mode);
  const focusedWeapon = $derived(
    effectiveFocusId ? getEssenceWeapon(catalog, effectiveFocusId) : undefined,
  );

  // Route mode (all active targets) uses exact minimum set-cover + same-spot consolidation.
  const route = $derived(
    effectiveFocusId
      ? null
      : buildEssenceFarmingRoute(activeTargetIds, [], { mode, regionFilter }),
  );

  // Full ranked spot list powers single-weapon focus view & the collapsible all-spots drawer.
  const allSpotRecs = $derived(
    recommendEssenceSpots(activeTargetIds, mode, effectiveFocusId).filter(
      (r) => regionFilter === "all" || r.spot.region === regionFilter,
    ),
  );
  const matchingSpots = $derived(
    allSpotRecs.filter((r) =>
      mode === "engrave" ? r.bestEngrave.hitOutcomesOutOf24 > 0 : r.rawOutcomesOutOf320 > 0,
    ),
  );
  const nonMatchingSpots = $derived(
    allSpotRecs.filter((r) =>
      mode === "engrave" ? r.bestEngrave.hitOutcomesOutOf24 === 0 : r.rawOutcomesOutOf320 === 0,
    ),
  );

  function weaponOwnerName(w: EssenceWeapon): string | null {
    if (w.foresight) return w.foresightOwners?.[0]?.name ?? null;
    const opId = w.signatureFor[0] ?? w.recommendedFor[0];
    return opId ? OPERATOR_META[opId].name : null;
  }

  function weaponOwnerSummary(w: EssenceWeapon): string | null {
    if (w.foresight) {
      const names = w.foresightOwners?.map((o) => o.name) ?? [];
      return names.length > 0 ? `配套：${names.join(" / ")}` : null;
    }
    if (w.signatureFor.length > 0) {
      return `专武：${w.signatureFor.map((id) => OPERATOR_META[id].name).join(" / ")}`;
    }
    if (w.recommendedFor.length > 0) {
      return `适配：${w.recommendedFor.slice(0, 3).map((id) => OPERATOR_META[id].name).join(" / ")}`;
    }
    return null;
  }

  function stopCoveredWeapons(stop: EssenceRouteOption): EssenceWeapon[] {
    return mode === "engrave" ? stop.plan.matchedTargets : stop.rawCompatibleTargets;
  }

  function stopKey(stop: EssenceRouteStop): string {
    const ids = stopCoveredWeapons(stop)
      .map((w) => w.id)
      .join(",");
    return `${mode}:${regionFilter}:${ids}`;
  }

  function resolveActiveOption(stop: EssenceRouteStop): EssenceRouteOption {
    const key = stopKey(stop);
    const chosenId = selectedAltByStop[key];
    if (!chosenId || chosenId === stop.spot.id) return stop;
    return stop.alternatives.find((a) => a.spot.id === chosenId) ?? stop;
  }

  function selectStopSpot(stop: EssenceRouteStop, spotId: string) {
    const key = stopKey(stop);
    if (spotId === stop.spot.id) {
      const { [key]: _, ...rest } = selectedAltByStop;
      selectedAltByStop = rest;
    } else {
      selectedAltByStop = { ...selectedAltByStop, [key]: spotId };
    }
  }

  function toggleBonusExpanded(sectionId: string) {
    expandedBonusKeys = {
      ...expandedBonusKeys,
      [sectionId]: !expandedBonusKeys[sectionId],
    };
  }

  const resolvedRouteStops = $derived.by(() => {
    if (!route) return [];
    const firstSpotIdx = new Map<string, number>();
    return route.stops.map((stop, idx) => {
      const active = resolveActiveOption(stop);
      const prevIdx = firstSpotIdx.get(active.spot.id);
      if (prevIdx === undefined) firstSpotIdx.set(active.spot.id, idx);
      const options: EssenceRouteOption[] = [stop, ...stop.alternatives];
      const regions = new Set(options.map((o) => o.spot.region));
      return {
        stop,
        active,
        options,
        hasMultiRegions: regions.size > 1,
        sameSpotStopIndex: prevIdx,
        key: stopKey(stop),
      };
    });
  });

  const resolvedDistinctSpots = $derived(
    new Set(resolvedRouteStops.map((s) => s.active.spot.id)).size,
  );
  const commonStamina = $derived(
    resolvedRouteStops[0]?.active.spot.stamina ?? matchingSpots[0]?.spot.stamina ?? 80,
  );
</script>

{#snippet bonusWeaponChip(bw: EssenceWeapon)}
  {const ownerLine = $derived(weaponOwnerSummary(bw))}
  {#if bw.foresight}
    <Tooltip side="top" triggerClass="er-bonus-wpn is-static">
      {#snippet trigger()}
        <EnhancedImg picture={getWeaponPicture(bw.icon)} alt="" class="er-mini-ic" />
        <span>{bw.name}</span>
        <span class="er-bonus-rarity tabular-nums">{bw.rarity}★</span>
        <span class="er-bonus-fs">前瞻</span>
      {/snippet}
      <div class="er-wpn-tip">
        <div class="er-wpn-tip-head">
          <strong>{bw.name}</strong>
          <span class="tabular-nums er-wpn-tip-rarity">{bw.rarity}★</span>
          <span class="ef-badge ef-badge--accent er-fs-pill">前瞻</span>
        </div>
        <div class="er-wpn-tip-terms">{bw.terms.map(termName).join(" / ")}</div>
        {#if ownerLine}
          <div class="er-wpn-tip-owner">{ownerLine}</div>
        {/if}
      </div>
    </Tooltip>
  {:else}
    <Tooltip side="top">
      {#snippet child({ props })}
        <a href={weaponHref(bw.id)} {...props} class="er-bonus-wpn">
          <EnhancedImg picture={getWeaponPicture(bw.icon)} alt="" class="er-mini-ic" />
          <span>{bw.name}</span>
          <span class="er-bonus-rarity tabular-nums">{bw.rarity}★</span>
        </a>
      {/snippet}
      <div class="er-wpn-tip">
        <div class="er-wpn-tip-head">
          <strong>{bw.name}</strong>
          <span class="tabular-nums er-wpn-tip-rarity">{bw.rarity}★</span>
        </div>
        <div class="er-wpn-tip-terms">{bw.terms.map(termName).join(" / ")}</div>
        {#if ownerLine}
          <div class="er-wpn-tip-owner">{ownerLine}</div>
        {/if}
      </div>
    </Tooltip>
  {/if}
{/snippet}

{#snippet bonusEssenceSection(
  bonusWeapons: readonly EssenceWeapon[],
  lockTermId: string | null,
  sectionId: string,
)}
  {const groups = $derived(groupWeaponsByEssence(bonusWeapons))}
  {const isExpanded = $derived(Boolean(expandedBonusKeys[sectionId]))}
  {const visibleGroups = $derived(
    isExpanded || groups.length <= BONUS_COLLAPSE_LIMIT
      ? groups
      : groups.slice(0, BONUS_COLLAPSE_LIMIT),
  )}
  {#if groups.length > 0}
    <div class="er-bonus-block">
      <div class="er-bonus-head">
        <span class="er-foot-label er-bonus-label">
          <ShieldAlert size={12} />
          <span>顺带勿拆</span>
          <span class="er-bonus-count tabular-nums">
            {groups.length} 种基质 / {bonusWeapons.length} 把
          </span>
        </span>
        {#if groups.length > BONUS_COLLAPSE_LIMIT}
          <button
            type="button"
            class="er-bonus-toggle"
            aria-expanded={isExpanded}
            onclick={() => toggleBonusExpanded(sectionId)}
          >
            {isExpanded ? "收起" : `展开其余 ${groups.length - BONUS_COLLAPSE_LIMIT} 种`}
          </button>
        {/if}
      </div>

      <div class="er-bonus-list">
        {#each visibleGroups as group (group.key)}
          <div class="er-bonus-row">
            <div class="er-bonus-terms">
              {#each group.terms as tid, tIdx (tid)}
                {#if tIdx > 0}<span class="er-bt-sep" aria-hidden="true">/</span>{/if}
                <span class={["er-bt", lockTermId && tid === lockTermId && "is-locked"]}>
                  {termName(tid)}
                </span>
              {/each}
            </div>
            <div class="er-bonus-weapons">
              {#each group.weapons as bw (bw.id)}
                {@render bonusWeaponChip(bw)}
              {/each}
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}
{/snippet}

<div class="er-root">
  {#if activeTargetIds.length === 0}
    <div class="er-pad">
      <div class="ef-empty">左侧暂无未毕业的目标武器。请添加需要刷基质的武器，或取消某把武器的「已毕业」标记。</div>
    </div>
  {:else if effectiveFocusId && focusedWeapon}
    <!-- Single-weapon focus view: compare every spot that drops the focused weapon -->
    {#if matchingSpots.length === 0}
      <div class="er-pad">
        <div class="ef-empty">
          <span>当前地区筛选下没有可掉落「{focusedWeapon.name}」毕业基质的淤积点。</span>
          {#if regionFilter !== "all" && onResetRegion}
            <button type="button" class="ef-btn ef-btn--sm" onclick={onResetRegion}>
              切换为全地区
            </button>
          {/if}
        </div>
      </div>
    {:else}
      <div class="er-summary">
        <span class="er-summary-text">
          聚焦 <strong>{focusedWeapon.name}</strong>，共 {matchingSpots.length} 处淤积点可掉落
          <span class="er-summary-hint tabular-nums">（单次 {commonStamina} 理智）</span>
        </span>
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => onFocusWeapon(null)}>
          返回全部联刷方案
        </button>
      </div>

      <div class="er-spots">
        {#each matchingSpots as rec, idx (rec.spot.id)}
          {const { spot, bestEngrave, rawCompatibleTargets } = $derived(rec)}
          {const covered = $derived(mode === "engrave" ? bestEngrave.matchedTargets : rawCompatibleTargets)}
          {const coveredIds = $derived(new Set(covered.map((w) => w.id)))}
          {const altTargets = $derived(rawCompatibleTargets.filter((w) => !coveredIds.has(w.id)))}
          {const focusPct = $derived((mode === "engrave" ? 1 / 24 : 1 / 320) * 100)}
          {const bonusWeapons = $derived(bestEngrave.bonusWeapons)}

          <article class={["er-card", idx === 0 && "is-primary"]}>
            <div class="er-head">
              <div class="er-title-row">
                <span class={["ef-badge tabular-nums er-step", idx === 0 ? "ef-badge--solid-accent" : "er-step--sub"]}>
                  #{idx + 1}
                </span>
                <Tooltip text={spot.fullName}>
                  {#snippet child({ props })}
                    <h3 {...props}>{spot.shortName}</h3>
                  {/snippet}
                </Tooltip>
                <span class="ef-badge er-region-badge">
                  <EnhancedImg
                    picture={getItemPicture(spot.ticketIcon)}
                    alt={spot.ticketName}
                    class="er-ticket"
                  />
                  <span>{spot.region}</span>
                </span>
              </div>

              <div class="er-prob-box">
                <div class="er-prob-val">
                  <span class="font-display-num">{focusPct.toFixed(2)}%</span>
                  <small>/ 金</small>
                </div>
                <div class="er-prob-sub tabular-nums">
                  {#if mode === "engrave"}
                    {covered.length > 1
                      ? `1/24 合刷 ${covered.length} 把 (${(bestEngrave.hitProbPerDrop * 100).toFixed(2)}%)`
                      : "1/24 单刷聚焦"}
                  {:else}
                    {covered.length > 1 ? `1/320 同池 ${covered.length} 把` : "1/320 单刷"}
                  {/if}
                </div>
              </div>
            </div>

            <div class="er-targets">
              {#each covered as w (w.id)}
                {const isFocus = $derived(w.id === effectiveFocusId)}
                {const owner = $derived(weaponOwnerName(w))}
                <button
                  type="button"
                  aria-pressed={isFocus}
                  class={["er-target-tile", isFocus && "is-focus"]}
                  onclick={() => onFocusWeapon(isFocus ? null : w.id)}
                >
                  <ItemIconBox
                    picture={getWeaponPicture(w.icon)}
                    name={w.name}
                    rarity={w.rarity}
                    size="md"
                    surface="raised"
                  />
                  <span class="er-target-meta">
                    <span class="er-target-top">
                      <span class="er-target-name">{w.name}</span>
                      {#if w.foresight}<span class="ef-badge ef-badge--accent er-fs-pill">前瞻</span>{/if}
                    </span>
                    <span class="er-target-sub tabular-nums">
                      {w.rarity}★{owner ? ` ${owner}` : ""}
                    </span>
                  </span>
                </button>
              {/each}
              {#if mode === "engrave" && altTargets.length > 0}
                <div class="er-alt-inline">
                  <span class="er-inline-note">同点换锁可刷</span>
                  {#each altTargets as w (w.id)}
                    <button
                      type="button"
                      class="ef-btn ef-btn--xs er-alt-target"
                      onclick={() => onFocusWeapon(w.id)}
                    >
                      <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="er-mini-ic" />
                      <span>{w.name}</span>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>

            {#if mode === "engrave"}
              <div class="er-blueprint">
                <div class="er-bp-zone">
                  <span class="er-bp-label">基础 3 选</span>
                  <div class="er-bp-pills">
                    {#each bestEngrave.primThree as tid (tid)}
                      <span class="er-prim">{termName(tid)}</span>
                    {/each}
                  </div>
                </div>
                <div class="er-bp-zone er-bp-zone--lock">
                  <span class="er-bp-label">锁定{bestEngrave.lockKind === "sec" ? "附加" : "技能"}</span>
                  <span class="er-lock">
                    <Lock size={12} aria-hidden="true" />
                    <span>{termName(bestEngrave.lockTermId)}</span>
                  </span>
                </div>
              </div>
            {/if}

            {#if mode === "engrave" && bonusWeapons.length > 0}
              <div class="er-foot">
                {@render bonusEssenceSection(
                  bonusWeapons,
                  bestEngrave.lockTermId,
                  `focus:${spot.id}`,
                )}
              </div>
            {/if}
          </article>
        {/each}
      </div>
    {/if}
  {:else if route && route.stops.length === 0}
    <div class="er-pad">
      <div class="ef-empty">
        <span>当前地区筛选下没有可掉落目标武器毕业基质的淤积点。</span>
        {#if regionFilter !== "all" && onResetRegion}
          <button type="button" class="ef-btn ef-btn--sm" onclick={onResetRegion}>
            切换为全地区
          </button>
        {/if}
      </div>
    </div>
  {:else if route}
    <!-- Minimum-stop joint farming route covering every reachable target weapon -->
    <div class={["er-summary", route.uncoveredTargets.length > 0 && "is-warn"]}>
      <div class="er-summary-left">
        {#if route.uncoveredTargets.length > 0}
          <AlertTriangle size={14} color="var(--warn)" />
          <span class="er-summary-text">
            {regionFilter}覆盖 <strong>{activeTargetIds.length - route.uncoveredTargets.length} / {activeTargetIds.length}</strong> 把，缺少：{route.uncoveredTargets.map((w) => w.name).join("、")}
          </span>
        {:else if activeTargetIds.length > 1}
          <span class="er-summary-text">
            共 <strong>{resolvedRouteStops.length} 套方案</strong>，覆盖全部 <strong>{activeTargetIds.length} 把</strong>目标
            {#if resolvedDistinctSpots < resolvedRouteStops.length}
              <span class="er-summary-hint">（仅需 {resolvedDistinctSpots} 个淤积点，同点换刻写）</span>
            {/if}
          </span>
        {:else}
          <span class="er-summary-text">单武器最优淤积点</span>
        {/if}
      </div>
      <div class="er-summary-right">
        <span class="er-summary-hint tabular-nums">单次 {commonStamina} 理智</span>
        {#if route.uncoveredTargets.length > 0 && regionFilter !== "all" && onResetRegion}
          <button type="button" class="ef-btn ef-btn--xs ef-btn--accent" onclick={onResetRegion}>
            切换全地区
          </button>
        {/if}
      </div>
    </div>

    <div class="er-spots">
      {#each resolvedRouteStops as item, idx (item.key)}
        {const { stop, active, options, hasMultiRegions, sameSpotStopIndex } = $derived(item)}
        {const covered = $derived(stopCoveredWeapons(active))}
        {const hitPct = $derived(
          (mode === "engrave" ? active.plan.hitProbPerDrop : active.rawHitProbPerDrop) * 100,
        )}
        {const bonusWeapons = $derived(
          mode === "engrave" ? active.plan.bonusWeapons : active.rawBonusWeapons,
        )}

        <article class={["er-card", idx === 0 && "is-primary"]}>
          <div class="er-head">
            <div class="er-title-row">
              {#if resolvedRouteStops.length > 1}
                <span class={["ef-badge tabular-nums er-step", idx === 0 ? "ef-badge--solid-accent" : "er-step--sub"]}>
                  方案 {idx + 1}
                </span>
              {:else}
                <span class="ef-badge ef-badge--solid-accent er-step">最优</span>
              {/if}
              <Tooltip text={active.spot.fullName}>
                {#snippet child({ props })}
                  <h3 {...props}>{active.spot.shortName}</h3>
                {/snippet}
              </Tooltip>
              <span class="ef-badge er-region-badge">
                <EnhancedImg
                  picture={getItemPicture(active.spot.ticketIcon)}
                  alt={active.spot.ticketName}
                  class="er-ticket"
                />
                <span>{active.spot.region}</span>
              </span>
              {#if sameSpotStopIndex !== undefined}
                <span class="ef-badge ef-badge--auto">
                  同点换刻写
                </span>
              {/if}
            </div>

            <div class="er-prob-box">
              <div class="er-prob-val">
                <span class="font-display-num">{hitPct.toFixed(2)}%</span>
                <small>/ 金</small>
              </div>
              <div class="er-prob-sub tabular-nums">
                {#if mode === "engrave"}
                  {active.plan.hitOutcomesOutOf24}/24 {covered.length > 1
                    ? `联刷 ${covered.length} 把`
                    : "单刷"}
                {:else}
                  {active.rawOutcomesOutOf320}/320 覆盖 {covered.length} 把
                {/if}
              </div>
            </div>
          </div>

          <div class="er-targets">
            {#each covered as w (w.id)}
              {const owner = $derived(weaponOwnerName(w))}
              {#if activeTargetIds.length > 1}
                <Tooltip text="查看「{w.name}」全部可刷点位">
                  {#snippet child({ props })}
                    <button
                      {...props}
                      type="button"
                      class="er-target-tile"
                      onclick={() => onFocusWeapon(w.id)}
                    >
                      <ItemIconBox
                        picture={getWeaponPicture(w.icon)}
                        name={w.name}
                        rarity={w.rarity}
                        size="md"
                        surface="raised"
                      />
                      <span class="er-target-meta">
                        <span class="er-target-top">
                          <span class="er-target-name">{w.name}</span>
                          {#if w.foresight}<span class="ef-badge ef-badge--accent er-fs-pill">前瞻</span>{/if}
                        </span>
                        <span class="er-target-sub tabular-nums">
                          {w.rarity}★{owner ? ` ${owner}` : ""}
                        </span>
                      </span>
                    </button>
                  {/snippet}
                </Tooltip>
              {:else}
                <div class="er-target-tile is-static">
                  <ItemIconBox
                    picture={getWeaponPicture(w.icon)}
                    name={w.name}
                    rarity={w.rarity}
                    size="md"
                    surface="raised"
                  />
                  <span class="er-target-meta">
                    <span class="er-target-top">
                      <span class="er-target-name">{w.name}</span>
                      {#if w.foresight}<span class="ef-badge ef-badge--accent er-fs-pill">前瞻</span>{/if}
                    </span>
                    <span class="er-target-sub tabular-nums">
                      {w.rarity}★{owner ? ` ${owner}` : ""}
                    </span>
                  </span>
                </div>
              {/if}
            {/each}
          </div>

          {#if mode === "engrave"}
            <div class="er-blueprint">
              <div class="er-bp-zone">
                <span class="er-bp-label">基础 3 选</span>
                <div class="er-bp-pills">
                  {#each active.plan.primThree as tid (tid)}
                    <span class="er-prim">{termName(tid)}</span>
                  {/each}
                </div>
              </div>
              <div class="er-bp-zone er-bp-zone--lock">
                <span class="er-bp-label">
                  锁定{active.plan.lockKind === "sec" ? "附加" : "技能"}
                </span>
                <span class="er-lock">
                  <Lock size={12} aria-hidden="true" />
                  <span>{termName(active.plan.lockTermId)}</span>
                </span>
              </div>
            </div>
          {/if}

          {#if options.length > 1 || bonusWeapons.length > 0}
            <div class="er-foot">
              {#if options.length > 1}
                <div class="er-alts-wrap">
                  <span class="er-foot-label">同效率点位</span>
                  <RadioGroup.Root
                    orientation="horizontal"
                    value={active.spot.id}
                    onValueChange={(nextId) => selectStopSpot(stop, nextId)}
                    aria-label="同效率备选点位"
                    class="er-alts"
                  >
                    {#each options as opt (opt.spot.id)}
                      <Tooltip text={opt.spot.fullName}>
                        {#snippet child({ props: tipProps })}
                          <RadioGroup.Item value={opt.spot.id}>
                            {#snippet child({ props: radioProps })}
                              <button
                                {...mergeProps(tipProps, radioProps)}
                                class="er-alt-btn"
                              >
                                <span>{opt.spot.shortName}</span>
                                {#if hasMultiRegions}
                                  <span class="er-alt-region">{opt.spot.region}</span>
                                {/if}
                              </button>
                            {/snippet}
                          </RadioGroup.Item>
                        {/snippet}
                      </Tooltip>
                    {/each}
                  </RadioGroup.Root>
                </div>
              {/if}

              {@render bonusEssenceSection(
                bonusWeapons,
                mode === "engrave" ? active.plan.lockTermId : null,
                `stop:${item.key}:${active.spot.id}`,
              )}
            </div>
          {/if}
        </article>
      {/each}
    </div>

    {#if matchingSpots.length > resolvedDistinctSpots}
      <div class="er-drawer-wrap">
        <CollapsibleSection
          bind:open={showAllMatchingSpots}
          title="查看全部 {matchingSpots.length} 处可掉落淤积点"
        >
          <div class="er-all-list">
            {#each matchingSpots as rec (rec.spot.id)}
              {const covered = $derived(mode === "engrave" ? rec.bestEngrave.matchedTargets : rec.rawCompatibleTargets)}
              {const pct = $derived(
                (mode === "engrave" ? rec.bestEngrave.hitProbPerDrop : rec.rawHitProbPerDrop) * 100,
              )}
              <div class="er-all-row">
                <div class="er-all-spot">
                  <strong>{rec.spot.shortName}</strong>
                  <span class="er-muted">{rec.spot.region}</span>
                </div>
                <div class="er-all-targets">
                  {#each covered as w (w.id)}
                    <button
                      type="button"
                      class="ef-btn ef-btn--xs"
                      onclick={() => onFocusWeapon(w.id)}
                    >
                      <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="er-mini-ic" />
                      <span>{w.name}</span>
                    </button>
                  {/each}
                  {#if mode === "engrave"}
                    <span class="er-muted er-all-lock">
                      锁 {termName(rec.bestEngrave.lockTermId)}
                    </span>
                  {/if}
                </div>
                <span class="er-all-pct tabular-nums">{pct.toFixed(2)}%</span>
              </div>
            {/each}
          </div>
        </CollapsibleSection>
      </div>
    {/if}
  {/if}

  {#if activeTargetIds.length > 0 && nonMatchingSpots.length > 0}
    <div class="er-drawer-wrap">
      <CollapsibleSection
        bind:open={showZeroSpots}
        title="其余 {nonMatchingSpots.length} 处不掉落{focusedWeapon ? `「${focusedWeapon.name}」` : '当前目标'}的淤积点"
      >
        <div class="ef-grid-2 er-zero-grid">
          {#each nonMatchingSpots as r (r.spot.id)}
            <div class="ef-subcard er-zero-row">
              <span>{r.spot.shortName}</span>
              <span>{r.spot.region}</span>
            </div>
          {/each}
        </div>
      </CollapsibleSection>
    </div>
  {/if}
</div>

<style>
  .er-root { display: flex; flex-direction: column; }
  .er-pad { padding: 0.875rem; }

  .er-summary {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.5rem 0.9rem;
    border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
    font-size: 0.75rem; color: var(--ink-secondary);
  }
  .er-summary.is-warn {
    background: color-mix(in srgb, var(--warn-bg) 55%, transparent);
  }
  .er-summary-left, .er-summary-right { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  .er-summary-text strong { color: var(--ink); font-weight: 600; }
  .er-summary-hint { color: var(--ink-muted); font-size: 0.6875rem; }

  /* Distinct mission cards with real figure-ground separation */
  .er-spots {
    display: flex; flex-direction: column; gap: 0.75rem;
    padding: 0.875rem;
  }
  .er-card {
    display: flex; flex-direction: column; gap: 0.75rem;
    padding: 0.95rem 1.05rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  .er-card.is-primary {
    border-color: color-mix(in srgb, var(--accent) 42%, var(--border));
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent-bg) 42%, var(--surface-raised)) 0%,
      var(--surface-raised) 52%
    );
    box-shadow: inset 3px 0 0 var(--accent);
  }

  /* Header: bold spot title + crisp big probability */
  .er-head {
    display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: 0.5rem 1rem;
  }
  .er-title-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; min-width: 0; }
  .er-step { padding: 0.15rem 0.45rem; font-size: 0.6875rem; }
  .er-step--sub {
    background: var(--surface-subtle);
    border-color: var(--border-strong);
    color: var(--ink);
    font-weight: 700;
  }
  .er-title-row h3 {
    margin: 0;
    font-size: 1.125rem; font-weight: 700; line-height: 1.2; letter-spacing: -0.015em;
    color: var(--ink);
  }
  .er-region-badge { color: var(--ink-muted); border-color: var(--border-subtle); background: var(--surface); }
  :global(.er-ticket) { width: 0.85rem; height: 0.85rem; object-fit: contain; }

  .er-prob-box { text-align: left; flex-shrink: 0; }
  .er-prob-val { display: flex; align-items: baseline; justify-content: flex-start; gap: 0.2rem; line-height: 1; }
  @media (min-width: 640px) {
    .er-prob-box { text-align: right; }
    .er-prob-val { justify-content: flex-end; }
  }
  .er-prob-val span { font-size: 1.65rem; font-weight: 700; color: var(--ink); letter-spacing: -0.02em; }
  .er-prob-val small { font-size: 0.72rem; color: var(--ink-muted); }
  .er-prob-sub { margin-top: 0.2rem; font-size: 0.72rem; font-weight: 600; color: var(--ok); }

  /* Hero Level 1: Real weapon portrait tiles (ItemIconBox md + 2-line identity) */
  .er-targets { display: flex; flex-wrap: wrap; align-items: stretch; gap: 0.5rem; }
  .er-target-tile {
    display: inline-flex; align-items: center; gap: 0.55rem;
    padding: 0.4rem 0.75rem 0.4rem 0.45rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .er-target-tile:hover:not(.is-static) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface));
  }
  .er-target-tile.is-focus {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .er-target-tile.is-static { cursor: default; }
  .er-target-meta { display: flex; flex-direction: column; gap: 0.125rem; min-width: 0; }
  .er-target-top { display: flex; align-items: center; gap: 0.35rem; }
  .er-target-name { font-size: 0.875rem; font-weight: 700; line-height: 1.2; color: var(--ink); }
  .er-target-sub { font-size: 0.6875rem; line-height: 1.2; color: var(--ink-muted); }
  .er-fs-pill { padding: 0.05rem 0.3rem; font-size: 0.6rem; color: var(--accent-text); }

  .er-alt-inline { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; padding-left: 0.25rem; }
  .er-inline-note { font-size: 0.6875rem; color: var(--ink-muted); }
  .er-alt-target { border-style: dashed; border-color: var(--border-strong); color: var(--ink-secondary); }

  /* Hero Level 2: Full-width structured 3+1 Pre-Engrave panel */
  .er-blueprint {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.625rem 1.25rem;
    padding: 0.65rem 0.85rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .er-bp-zone { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .er-bp-zone--lock {
    padding-left: 1rem;
    border-left: 1px solid var(--border);
  }
  @media (max-width: 639px) {
    .er-bp-zone--lock { padding-left: 0; border-left: 0; }
  }
  .er-bp-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .er-bp-pills { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .er-prim {
    padding: 0.25rem 0.625rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--surface-subtle);
    font-size: 0.8125rem; font-weight: 600; color: var(--ink);
  }
  .er-lock {
    display: inline-flex; align-items: center; gap: 0.3rem;
    padding: 0.25rem 0.7rem;
    border-radius: var(--radius-sm);
    border: 1.5px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 20%, var(--surface));
    font-size: 0.875rem; font-weight: 700; color: var(--accent-text);
  }

  /* Quiet Level 3 & 4 footer metadata */
  .er-foot {
    display: flex; flex-direction: column; gap: 0.6rem;
    padding-top: 0.6rem;
    border-top: 1px solid var(--border-subtle);
  }
  .er-foot-label { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); flex-shrink: 0; }

  .er-alts-wrap { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.45rem; }
  :global(.er-alts) { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; }
  .er-alt-btn {
    display: inline-flex; align-items: center; gap: 0.25rem;
    height: 1.45rem; padding: 0 0.45rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.6875rem; font-weight: 500;
    cursor: pointer;
    transition: border-color var(--motion-fast) ease, color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .er-alt-btn:hover { border-color: var(--border-strong); color: var(--ink); background: var(--surface-subtle); }
  .er-alt-btn[data-state="checked"] {
    background: var(--seg-active);
    border-color: var(--ink-muted);
    color: var(--ink);
    font-weight: 600;
  }
  .er-alt-region { font-size: 0.625rem; opacity: 0.72; font-weight: 400; }

  /* Bonus drops grouped by distinct 3-term Essence */
  .er-bonus-block { display: flex; flex-direction: column; gap: 0.35rem; }
  .er-bonus-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem;
  }
  .er-bonus-label { display: inline-flex; align-items: center; gap: 0.3rem; }
  .er-bonus-count { color: var(--ink-muted); opacity: 0.85; font-size: 0.656rem; }
  .er-bonus-toggle {
    padding: 0.1rem 0.4rem;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-secondary);
    font-size: 0.6875rem; font-weight: 500;
    cursor: pointer;
    transition: color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .er-bonus-toggle:hover { color: var(--ink); background: var(--surface-subtle); }

  .er-bonus-list { display: flex; flex-direction: column; }
  .er-bonus-row {
    display: grid;
    grid-template-columns: 1fr;
    align-items: center;
    gap: 0.25rem 0.75rem;
    padding: 0.3rem 0;
    border-top: 1px solid color-mix(in srgb, var(--border-subtle) 75%, transparent);
    font-size: 0.6875rem;
  }
  .er-bonus-row:first-child { border-top: 0; padding-top: 0.1rem; }
  .er-bonus-row:last-child { padding-bottom: 0; }
  @media (min-width: 640px) {
    .er-bonus-row {
      grid-template-columns: minmax(12.25rem, auto) 1fr;
    }
  }
  .er-bonus-terms {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.22rem;
    line-height: 1.35;
  }
  .er-bt { color: var(--ink-secondary); font-weight: 600; white-space: nowrap; }
  .er-bt.is-locked { color: var(--ink-muted); font-weight: 500; }
  .er-bt-sep { color: var(--border-strong); user-select: none; }

  .er-bonus-weapons {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.28rem 0.45rem;
    min-width: 0;
  }
  :global(.er-bonus-wpn) {
    display: inline-flex; align-items: center; gap: 0.22rem;
    padding: 0.1rem 0.35rem 0.1rem 0.22rem;
    border-radius: var(--radius-xs);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-secondary);
    font-family: inherit;
    font-size: inherit;
    text-decoration: none;
    line-height: 1.3;
    transition:
      border-color var(--motion-fast) ease,
      background-color var(--motion-fast) ease,
      color var(--motion-fast) ease;
  }
  :global(.er-bonus-wpn:hover),
  :global(.er-bonus-wpn:focus-visible) {
    border-color: var(--border);
    background: var(--surface);
    color: var(--ink);
  }
  :global(.er-bonus-wpn.is-static) { cursor: help; }
  .er-bonus-rarity { font-size: 0.625rem; color: var(--ink-muted); }
  .er-bonus-fs { font-size: 0.6rem; font-weight: 600; color: var(--accent-text); }

  .er-wpn-tip { display: flex; flex-direction: column; gap: 0.2rem; }
  .er-wpn-tip-head { display: flex; align-items: center; gap: 0.35rem; font-size: 0.75rem; color: var(--ink); }
  .er-wpn-tip-rarity { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .er-wpn-tip-terms { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .er-wpn-tip-owner { font-size: 0.6875rem; color: var(--ink-muted); }

  :global(.er-mini-ic) { width: 0.85rem; height: 0.85rem; object-fit: contain; flex-shrink: 0; }
  .er-muted { font-size: 0.6875rem; color: var(--ink-muted); }

  /* Secondary collapsible drawers */
  .er-drawer-wrap { padding: 0.65rem 0.875rem; border-top: 1px solid var(--border-subtle); }
  .er-all-list { display: flex; flex-direction: column; gap: 0.35rem; margin-top: 0.5rem; }
  .er-all-row {
    display: grid; grid-template-columns: minmax(7rem, auto) 1fr auto; align-items: center; gap: 0.6rem;
    padding: 0.45rem 0.625rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    font-size: 0.75rem;
  }
  .er-all-spot { display: flex; align-items: baseline; gap: 0.35rem; }
  .er-all-spot strong { color: var(--ink); font-weight: 600; }
  .er-all-targets { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; min-width: 0; }
  .er-all-lock { margin-left: 0.15rem; }
  .er-all-pct { font-weight: 600; color: var(--ink-secondary); }
  .er-zero-grid { gap: 0.35rem; margin-top: 0.5rem; }
  .er-zero-row { display: flex; justify-content: space-between; padding: 0.45rem 0.7rem; font-size: 0.75rem; color: var(--ink-muted); }

  @media (max-width: 639px) {
    .er-all-row { grid-template-columns: 1fr auto; }
    .er-all-targets { grid-column: 1 / -1; }
  }
</style>
