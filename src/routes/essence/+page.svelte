<script lang="ts">
  import { afterNavigate, replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { ToggleGroup } from "bits-ui";
  import { untrack } from "svelte";
  import {
    ensureEssenceCatalog,
    getEssenceCatalog,
    getEssenceWeapon,
    hasEssenceWeapon,
    isEssenceCatalogLoaded,
  } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { ensurePlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import HelpTip from "#lib/components/ui/HelpTip.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import SegmentedControl, { type SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import type { Snapshot } from "./$types";
  import EssenceEngraveRecommendations from "./EssenceEngraveRecommendations.svelte";
  import EssenceRawLookup from "./EssenceRawLookup.svelte";
  import EssenceWeaponQueue from "./EssenceWeaponQueue.svelte";
  import type { EquippedWeaponOwner } from "./EssenceWeaponRow.svelte";

  type ViewTab = "engrave" | "raw";

  const VIEW_TABS: readonly SegmentedOption<ViewTab>[] = [
    { value: "engrave", label: "最优淤积点与预刻写" },
    { value: "raw", label: "掉落基质防误拆速查" },
  ];

  const MODE_OPTIONS = [
    { value: "engrave" as const, label: "预刻写" },
    { value: "raw" as const, label: "无券裸刷" },
  ];

  let viewTab = $state<ViewTab>("engrave");
  let regionFilter = $state<string>("all");
  let focusWeaponId = $state<string | null>(null);

  export const snapshot: Snapshot<{
    focusWeaponId: string | null;
    viewTab: "engrave" | "raw";
  }> = {
    capture: () => ({ focusWeaponId, viewTab }),
    restore: (value) => {
      focusWeaponId = value.focusWeaponId;
      viewTab = value.viewTab;
    },
  };

  const gate = useCatalogGate(
    () => isEssenceCatalogLoaded() && isPlannerCatalogLoaded(),
    () => Promise.all([ensureEssenceCatalog(), ensurePlannerCatalog()]),
  );

  let initialized = false;
  let pendingFocus: string | null = null;

  $effect(() => {
    if (!gate.ready || initialized) return;
    initialized = true;
    untrack(() => {
      const cat = getEssenceCatalog();
      plannerStore.hydrateMissingWeaponIds();
      essenceStore.reconcileWithCatalog();
      const navFocus = pendingFocus;
      pendingFocus = null;
      if (hasEssenceWeapon(cat, navFocus)) {
        focusWeaponId = navFocus;
        viewTab = "engrave";
      } else {
        const initialFocus = page.url.searchParams.get("focus");
        if (hasEssenceWeapon(cat, initialFocus) && !focusWeaponId) {
          focusWeaponId = initialFocus;
        } else if (focusWeaponId && !hasEssenceWeapon(cat, focusWeaponId)) {
          focusWeaponId = null;
        }
      }
      essenceStore.ensureInitialized([
        ...plannerStore.weaponIds,
        ...rosterStore.weaponIds.slice(0, 5),
      ]);
      if (hasEssenceWeapon(cat, focusWeaponId)) {
        essenceStore.ensureSelected(focusWeaponId);
      }
    });
  });

  afterNavigate(({ from, to, type }) => {
    if (type === "popstate") return;
    const nextFocus = to?.url.searchParams.get("focus");
    if (!nextFocus) return;
    if (!gate.ready) {
      if (from && to && from.route.id === to.route.id) {
        pendingFocus = nextFocus;
      }
      return;
    }
    const cat = getEssenceCatalog();
    if (hasEssenceWeapon(cat, nextFocus)) {
      essenceStore.ensureSelected(nextFocus);
      focusWeaponId = nextFocus;
      viewTab = "engrave";
    }
  });

  const catalog = $derived(gate.ready ? getEssenceCatalog() : null);
  const regionOptions = $derived.by<readonly SegmentedOption<string>[]>(() => {
    const regions: string[] = [];
    for (const spot of catalog?.spots ?? []) {
      if (spot.region && !regions.includes(spot.region)) regions.push(spot.region);
    }
    return [
      { value: "all", label: "全地区" },
      ...regions.map((r) => ({ value: r, label: r })),
    ];
  });
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const activeTargetIds = $derived(
    catalog
      ? essenceStore.selectedWeaponIds.filter(
          (id) => hasEssenceWeapon(catalog, id) && !gradSet.has(id),
        )
      : [],
  );
  const effectiveFocusId = $derived(
    catalog &&
      focusWeaponId &&
      hasEssenceWeapon(catalog, focusWeaponId) &&
      activeTargetIds.includes(focusWeaponId)
      ? focusWeaponId
      : null,
  );

  const equippedOwnersByWeapon = $derived.by(() => {
    const map = new Map<string, EquippedWeaponOwner[]>();
    for (const [wid, opIds] of rosterStore.equippedByWeapon) {
      const wpnProg = rosterStore.getWeaponProgress(wid);
      map.set(
        wid,
        opIds.map((operatorId) => ({
          operatorId,
          name: OPERATOR_META[operatorId].name,
          weaponLevel: wpnProg.level,
        })),
      );
    }
    return map;
  });

  const poolHelp = $derived.by(() => {
    const spots = catalog?.spots ?? [];
    if (spots.length === 0) return null;
    const prims = new Set(spots.map((s) => s.primTerms.length));
    const secs = new Set(spots.map((s) => s.secTerms.length));
    const skills = new Set(spots.map((s) => s.skillTerms.length));
    if (prims.size === 1 && secs.size === 1 && skills.size === 1) {
      const p = [...prims][0]!;
      const s = [...secs][0]!;
      const sk = [...skills][0]!;
      if (s === sk) {
        const rawTotal = p * s * sk;
        const engraveTotal = 3 * s;
        return {
          uniform: true as const,
          p,
          s,
          sk,
          rawTotal,
          rawPct: ((1 / rawTotal) * 100).toFixed(2),
          engraveTotal,
          engravePct: ((1 / engraveTotal) * 100).toFixed(2),
          boost: (rawTotal / engraveTotal).toFixed(1),
        };
      }
    }
    return { uniform: false as const };
  });

  const FOCUS_ALL_VALUE = "__all__";

  function setFocusWeapon(wid: string | null) {
    focusWeaponId = wid;
    if (wid) viewTab = "engrave";
    const url = new URL(page.url.href);
    if (wid) url.searchParams.set("focus", wid);
    else url.searchParams.delete("focus");
    void replaceState(url, page.state);
  }

  function getFocusToggleValue(): string {
    return effectiveFocusId ?? FOCUS_ALL_VALUE;
  }

  function setFocusToggleValue(next: string) {
    setFocusWeapon(!next || next === FOCUS_ALL_VALUE ? null : next);
  }
</script>

<svelte:head>
  <title>武器基质刷取 | EFKit</title>
</svelte:head>

{#if gate.ready && catalog}
  <div class="es-grid">
  <div class="es-left">
    <EssenceWeaponQueue
      {activeTargetIds}
      {effectiveFocusId}
      {equippedOwnersByWeapon}
      onFocusWeapon={setFocusWeapon}
    />
  </div>

  <div data-tour="essence-step2" class="es-right">
    <section class="ef-panel ef-panel--clip">
      <header data-tour="essence-mode" class="ef-panel-head es-head">
        <div class="es-head-left">
          <span class="ef-step-num">2</span>
          <SegmentedControl
            value={viewTab}
            options={VIEW_TABS}
            size="sm"
            ariaLabel="基质工具视图"
            onchange={(v) => (viewTab = v)}
          />
          <HelpTip title="基质预刻写原理">
            {#if poolHelp?.uniform}
              <p>当前重度能量淤积点包含 {poolHelp.p} 种基础属性、{poolHelp.s} 种附加属性与 {poolHelp.sk} 种技能属性。裸刷单把武器全中概率为 1/{poolHelp.rawTotal}（{poolHelp.rawPct}%）。</p>
              <p>使用刻写券预刻写限定 3 种基础属性 + 锁定 1 条附加或技能属性后，可能组合降至 {poolHelp.engraveTotal} 种（{poolHelp.engravePct}%，提升 {poolHelp.boost} 倍）。</p>
            {:else}
              <p>各重度能量淤积点按自身基础、附加与技能词条池计算掉落组合，单把裸刷概率为 1 /（基础池 × 附加池 × 技能池）。</p>
              <p>使用刻写券预刻写限定 3 种基础属性 + 锁定 1 条附加或技能属性后，可能组合缩减为 3 × 未锁定词条池容量，列表按各点位真实命中概率实时排序。</p>
            {/if}
          </HelpTip>
        </div>

        {#if viewTab === "engrave"}
          <div class="es-head-right">
            <SegmentedControl
              value={essenceStore.mode}
              ariaLabel="刻写券策略"
              options={MODE_OPTIONS}
              onchange={(m) => essenceStore.setMode(m)}
            />
            <SegmentedControl
              value={regionFilter}
              ariaLabel="地区筛选"
              options={regionOptions}
              onchange={(v) => (regionFilter = v)}
            />
          </div>
        {/if}
      </header>

      {#if viewTab === "engrave" && activeTargetIds.length > 1}
        <div class="es-focus-bar">
          <span class="es-focus-label">目标筛选</span>
          <ToggleGroup.Root
            type="single"
            orientation="horizontal"
            bind:value={getFocusToggleValue, setFocusToggleValue}
            aria-label="按目标武器筛选刷取方案"
            class="es-focus-group"
          >
            <ToggleGroup.Item
              value={FOCUS_ALL_VALUE}
              class={["ef-btn ef-btn--sm", effectiveFocusId === null && "ef-btn--accent"]}
            >
              全部目标 ({activeTargetIds.length})
            </ToggleGroup.Item>
            {#each activeTargetIds as wid (wid)}
              {const w = $derived(getEssenceWeapon(catalog, wid))}
              {#if w}
                <ToggleGroup.Item
                  value={w.id}
                  class={["ef-btn ef-btn--sm", effectiveFocusId === w.id && "ef-btn--accent"]}
                >
                  <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="es-focus-ic" />
                  <span>{w.name}</span>
                </ToggleGroup.Item>
              {/if}
            {/each}
          </ToggleGroup.Root>
        </div>
      {/if}

      {#if viewTab === "engrave"}
        <EssenceEngraveRecommendations
          {activeTargetIds}
          {effectiveFocusId}
          {regionFilter}
          onFocusWeapon={setFocusWeapon}
          onResetRegion={() => (regionFilter = "all")}
        />
      {:else}
        <EssenceRawLookup {equippedOwnersByWeapon} />
      {/if}
    </section>
  </div>
</div>
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>基质数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载基质数据" />
{/if}

<style>
  .es-grid { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .es-grid { grid-template-columns: minmax(0, 5fr) minmax(0, 7fr); gap: 1.25rem; } }
  .es-left, .es-right { min-width: 0; }
  .es-head { padding: 0.625rem 0.875rem; }
  .es-head-left, .es-head-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .es-focus-bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; padding: 0.625rem 0.875rem; border-bottom: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  :global(.es-focus-group) { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .es-focus-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); margin-right: 0.25rem; }
  :global(.es-focus-ic) { width: 1rem; height: 1rem; object-fit: contain; }
</style>
