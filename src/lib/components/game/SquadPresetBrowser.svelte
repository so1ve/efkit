<script lang="ts">
  import { Check, Plus, Sparkles, UserCheck } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    getCombatPresets,
    SQUAD_PRESET_GROUP_BY_KEY,
    SQUAD_PRESET_GROUPS,
    type CombatSquadPreset,
    type SquadPresetGroup,
  } from "#lib/domains/combat/presets";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import type { ProfileRosterMap } from "#lib/domains/roster/profile";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import SquadLineupStrip from "./SquadLineupStrip.svelte";

  type BrowserTab = "presets" | "saved" | "box";
  type PresetFilterKey =
    | "all"
    | "owned_4"
    | "owned_3"
    | "featured"
    | "wheelchair"
    | "budget"
    | SquadPresetGroup;

  let {
    open = $bindable(false),
    mode,
    initialTab = "presets",
    activePresetId = "",
    roster,
    queuedOperatorIds,
    anchorEl = null,
    onSelectPreset,
    savedCount = 0,
    savedTab,
    boxTab,
  }: {
    open: boolean;
    mode: "combat" | "planner";
    initialTab?: BrowserTab;
    activePresetId?: string;
    roster?: Partial<ProfileRosterMap>;
    queuedOperatorIds?: ReadonlySet<OperatorId>;
    anchorEl?: HTMLElement | null;
    onSelectPreset: (preset: CombatSquadPreset) => void;
    savedCount?: number;
    savedTab?: Snippet<[{ close: () => void }]>;
    boxTab?: Snippet<[{ close: () => void }]>;
  } = $props();

  let activeTab = $state<BrowserTab>("presets");
  let filter = $state<PresetFilterKey>("all");
  let query = $state("");
  let prevOpen = false;

  const hasSavedTab = $derived(mode === "combat" && Boolean(savedTab));
  const hasBoxTab = $derived(mode === "combat" && Boolean(boxTab));
  const hasExtraTabs = $derived(hasSavedTab || hasBoxTab);
  const tabOptions = $derived.by(() => {
    const opts: Array<{ value: BrowserTab; label: string }> = [
      { value: "presets", label: `配队预设 (${presets.length})` },
    ];
    if (hasSavedTab) {
      opts.push({ value: "saved", label: `我的编队 (${savedCount}/15)` });
    }
    if (hasBoxTab) {
      opts.push({ value: "box", label: "用我的干员组队" });
    }
    return opts;
  });

  $effect(() => {
    if (open && !prevOpen) {
      if (initialTab === "saved" && hasSavedTab) activeTab = "saved";
      else if (initialTab === "box" && hasBoxTab) activeTab = "box";
      else activeTab = "presets";
    }
    prevOpen = open;
  });

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const presets = $derived(getCombatPresets());

  const presetOwnedCounts = $derived.by(() => {
    const map = new Map<string, number>();
    if (!hasPersonalData || !roster) return map;
    for (const p of presets) {
      map.set(
        p.id,
        p.members.reduce((n, m) => n + (roster[m.operatorId]?.owned ? 1 : 0), 0),
      );
    }
    return map;
  });

  const fullOwnedPresetCount = $derived.by(() => {
    let n = 0;
    for (const count of presetOwnedCounts.values()) {
      if (count === 4) n += 1;
    }
    return n;
  });

  const subOwnedPresetCount = $derived.by(() => {
    let n = 0;
    for (const count of presetOwnedCounts.values()) {
      if (count === 3) n += 1;
    }
    return n;
  });

  const filterChips = $derived.by((): readonly FilterChipOption<PresetFilterKey>[] => {
    const base: FilterChipOption<PresetFilterKey>[] = [
      { key: "all", label: "全部", count: presets.length },
    ];
    if (hasPersonalData) {
      base.push(
        { key: "owned_4", label: "我能直接组", count: fullOwnedPresetCount },
        { key: "owned_3", label: "差 1 人可替补", count: subOwnedPresetCount },
      );
    }
    base.push(
      { key: "featured", label: "精选常用" },
      { key: "wheelchair", label: "省心轮椅" },
      { key: "budget", label: "低配过渡" },
      ...SQUAD_PRESET_GROUPS.map((g) => ({
        key: g.key as PresetFilterKey,
        label: g.label,
        color: g.color,
      })),
    );
    return base;
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = presets.filter((p) => {
      if (filter === "owned_4") {
        if ((presetOwnedCounts.get(p.id) ?? 0) !== 4) return false;
      } else if (filter === "owned_3") {
        if ((presetOwnedCounts.get(p.id) ?? 0) !== 3) return false;
      } else if (filter === "featured") {
        if (!p.featured) return false;
      } else if (filter === "wheelchair") {
        if (p.origin !== "wheelchair") return false;
      } else if (filter === "budget") {
        if (p.origin !== "budget") return false;
      } else if (filter !== "all" && p.group !== filter) {
        return false;
      }
      if (!q) return true;
      const hay =
        `${p.name} ${p.shortName} ${p.badge} ${p.description} ${p.members.map((m) => m.name).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
    if (!hasPersonalData) return list;
    return [...list].sort((a, b) => {
      const ca = presetOwnedCounts.get(a.id) ?? 0;
      const cb = presetOwnedCounts.get(b.id) ?? 0;
      const rank = (c: number) => (c === 4 ? 2 : c === 3 ? 1 : 0);
      return rank(cb) - rank(ca);
    });
  });

  function closePopover() {
    open = false;
  }
</script>

<ResponsivePopover
  bind:open
  title={mode === "combat" ? "配队中心" : "按配队批量导入养成队列"}
  showDesktopHeader={true}
  scrollable={false}
  {anchorEl}
  panelClass="spb-popover"
  bodyClass="spb-body-flush"
>
  {#snippet toolbar()}
    {#if hasExtraTabs}
      <div class="spb-tabs-row">
        <SegmentedControl
          value={activeTab}
          options={tabOptions}
          size="sm"
          ariaLabel="配队中心视图切换"
          onchange={(next) => {
            activeTab = next;
          }}
        />
        {#if !hasPersonalData}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--auto"
            onclick={() => {
              open = false;
              syncHubStore.openHub("skland");
            }}
          >
            <UserCheck size={11} />
            <span>同步 BOX 筛选可组队</span>
          </button>
        {/if}
      </div>
    {/if}

    {#if activeTab === "presets"}
      <SearchInput
        bind:value={query}
        allowClear
        placeholder="搜索队名、干员或体系..."
        ariaLabel="搜索配队预设"
      />
      <FilterChipBar bind:value={filter} options={filterChips} wrap={!viewport.isMobile} />
    {/if}
  {/snippet}

  <div class="spb-content">
    {#if activeTab === "saved" && savedTab}
      {@render savedTab({ close: closePopover })}
    {:else if activeTab === "box" && boxTab}
      {@render boxTab({ close: closePopover })}
    {:else}
      <ScrollArea class="spb-scroll" contentClass="spb-grid">
        {#if filtered.length === 0}
          <div class="ef-empty spb-empty">
            {#if filter === "owned_4" || filter === "owned_3"}
              <span>当前名册暂无匹配的{filter === "owned_4" ? "完整可组" : "差 1 人可替补"}预设</span>
              {#if hasBoxTab}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--primary"
                  onclick={() => (activeTab = "box")}
                >
                  <Sparkles size={11} />
                  <span>用我的干员自动推演配队</span>
                </button>
              {/if}
            {:else}
              <span>未找到匹配配队</span>
            {/if}
          </div>
        {:else}
          {#each filtered as preset (preset.id)}
            {const grp = $derived(SQUAD_PRESET_GROUP_BY_KEY[preset.group])}
            {const active = $derived(mode === "combat" && preset.id === activePresetId)}
            {const ownedCount = $derived(
              hasPersonalData ? (presetOwnedCounts.get(preset.id) ?? 0) : null,
            )}
            {const missingQueueCount = $derived(
              queuedOperatorIds
                ? preset.members.filter((m) => !queuedOperatorIds.has(m.operatorId)).length
                : preset.members.length,
            )}
            <button
              type="button"
              class={["spb-card", active && "is-active"]}
              onclick={() => {
                onSelectPreset(preset);
                if (mode === "combat") open = false;
              }}
            >
              <div class="spb-card-top">
                <span class="spb-card-name ef-trunc">
                  <span class="spb-dot" style:background={grp.color}></span>
                  {preset.name}
                </span>
                <div class="spb-badges">
                  <span class="ef-badge">{preset.badge}</span>
                  {#if ownedCount !== null}
                    <span
                      class={[
                        "ef-badge tabular-nums",
                        ownedCount === 4 && "ef-badge--ok",
                        ownedCount === 3 && "ef-badge--warn",
                      ]}
                    >
                      持 {ownedCount}/4
                    </span>
                  {/if}
                </div>
              </div>
              <SquadLineupStrip
                members={preset.members}
                size="sm"
                showWeapons
                {roster}
                dimUnowned={hasPersonalData}
                plannedOperatorIds={queuedOperatorIds}
              />
              <p class="spb-desc">{preset.description}</p>
              <div class="spb-card-foot">
                {#if mode === "planner"}
                  {#if missingQueueCount === 0}
                    <span class="spb-ok"><Check size={12} />已全在队列</span>
                  {:else}
                    <span class="spb-add"><Plus size={12} />并入缺少的 {missingQueueCount} 名</span>
                  {/if}
                {:else if active}
                  <span class="spb-ok"><Check size={12} />当前配队</span>
                {:else if ownedCount === 3}
                  <span class="spb-warn">载入后可一键找平替</span>
                {:else}
                  <span class="spb-muted">点击载入配队</span>
                {/if}
              </div>
            </button>
          {/each}
        {/if}
      </ScrollArea>
    {/if}
  </div>
</ResponsivePopover>

<style>
  :global(.ef-popover-content.spb-popover) {
    width: min(760px, calc(100vw - 1.5rem));
    max-width: calc(100vw - 1rem);
    max-height: min(640px, var(--bits-popover-content-available-height, 80vh));
    padding: 0;
  }
  :global(.ef-overlay-body.spb-body-flush) {
    padding: 0;
    gap: 0;
  }
  .spb-tabs-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
  }
  .spb-content {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  :global(.spb-scroll) {
    flex: 1;
    min-height: 0;
  }
  :global(.spb-grid) {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.5rem;
    padding: 0.5rem;
    align-content: start;
  }
  @media (min-width: 640px) {
    :global(.spb-grid) {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .spb-empty { grid-column: 1 / -1; }
  .spb-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .spb-card {
    display: flex; flex-direction: column; gap: 0.45rem; padding: 0.625rem;
    border-radius: var(--radius-md); border: 1px solid var(--border); background: var(--surface-raised);
    text-align: left; cursor: pointer;
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .spb-card:hover { border-color: var(--border-strong); background: var(--surface); }
  .spb-card.is-active {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface));
  }
  .spb-card-top { display: flex; align-items: center; justify-content: space-between; gap: 0.375rem; }
  .spb-card-name {
    display: inline-flex; align-items: center; gap: 0.35rem;
    font-size: 0.75rem; font-weight: 700; color: var(--ink);
  }
  .spb-badges { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .spb-desc {
    margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-secondary);
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
  }
  .spb-card-foot { display: flex; justify-content: flex-end; font-size: 0.6875rem; font-weight: 600; }
  .spb-ok { display: inline-flex; align-items: center; gap: 2px; color: var(--ok); }
  .spb-add { display: inline-flex; align-items: center; gap: 2px; color: var(--ink); }
  .spb-warn { color: var(--warn); }
  .spb-muted { color: var(--ink-muted); font-weight: 500; }
</style>
