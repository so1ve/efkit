<script lang="ts">
  import { Check, Plus, X } from "@lucide/svelte";
  import {
    COMBAT_SQUAD_PRESETS,
    SQUAD_PRESET_GROUP_BY_KEY,
    SQUAD_PRESET_GROUPS,
    type CombatSquadPreset,
    type SquadPresetGroup,
  } from "#lib/combat";
  import type { OperatorProfileEntry } from "#lib/profile";
  import ResponsivePopover from "./ResponsivePopover.svelte";
  import SearchInput from "./SearchInput.svelte";
  import SquadLineupStrip from "./SquadLineupStrip.svelte";

  type PresetFilterKey = "all" | "featured" | "wheelchair" | "budget" | SquadPresetGroup;

  let {
    open = $bindable(false),
    mode,
    activePresetId = "",
    roster,
    queuedNames,
    anchorEl = null,
    onSelectPreset,
  }: {
    open: boolean;
    mode: "combat" | "planner";
    activePresetId?: string;
    roster?: Record<string, OperatorProfileEntry>;
    queuedNames?: ReadonlySet<string>;
    anchorEl?: HTMLElement | null;
    onSelectPreset: (preset: CombatSquadPreset) => void;
  } = $props();

  let filter = $state<PresetFilterKey>("all");
  let query = $state("");

  const filterChips: readonly { key: PresetFilterKey; label: string; color?: string }[] = [
    { key: "all", label: `全部 (${COMBAT_SQUAD_PRESETS.length})` },
    { key: "featured", label: "精选常用" },
    { key: "wheelchair", label: "省心轮椅" },
    { key: "budget", label: "低配过渡" },
    ...SQUAD_PRESET_GROUPS.map((g) => ({ key: g.key as PresetFilterKey, label: g.label, color: g.color })),
  ];

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return COMBAT_SQUAD_PRESETS.filter((p) => {
      if (filter === "featured" && !p.featured) return false;
      else if (filter === "wheelchair" && p.origin !== "wheelchair") return false;
      else if (filter === "budget" && p.origin !== "budget") return false;
      else if (!["all", "featured", "wheelchair", "budget"].includes(filter) && p.group !== filter) return false;
      if (!q) return true;
      const hay = `${p.name} ${p.shortName} ${p.badge} ${p.description} ${p.members.map((m) => m.name).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  });

  const hasAnyOwned = $derived(
    roster ? Object.values(roster).some((e) => e?.owned) : false
  );
</script>

<ResponsivePopover
  bind:open
  title={mode === "combat" ? `配队库 (${COMBAT_SQUAD_PRESETS.length})` : "按配队批量导入养成队列"}
  {anchorEl}
  scrollable={false}
  panelClass="spb-popover"
>
  <div class="spb-head">
    <SearchInput bind:value={query} allowClear placeholder="搜索队名、干员或体系..." class="spb-search" />
    <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭配队库" onclick={() => (open = false)}>
      <X size={14} />
    </button>
  </div>
  <div class="spb-chips no-scrollbar">
    {#each filterChips as chip (chip.key)}
      <button
        type="button"
        class={["spb-chip", filter === chip.key && "is-active"]}
        onclick={() => (filter = chip.key)}
      >
        {#if chip.color}
          <span class="spb-dot" style:background={chip.color}></span>
        {/if}
        <span>{chip.label}</span>
      </button>
    {/each}
  </div>
  <div class="spb-grid">
    {#if filtered.length === 0}
      <div class="ef-empty spb-empty">未找到匹配配队</div>
    {:else}
      {#each filtered as preset (preset.id)}
        {const grp = $derived(SQUAD_PRESET_GROUP_BY_KEY[preset.group])}
        {const active = $derived(mode === "combat" && activePresetId === preset.id)}
        {const ownedCount = $derived(hasAnyOwned && roster ? preset.members.filter((m) => roster[m.name]?.owned).length : null)}
        {const missingQueueCount = $derived(queuedNames ? preset.members.filter((m) => !queuedNames.has(m.name)).length : preset.members.length)}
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
                <span class={["ef-badge tabular-nums", ownedCount === preset.members.length && "ef-badge--ok"]}>
                  持{ownedCount}/{preset.members.length}
                </span>
              {/if}
            </div>
          </div>
          <SquadLineupStrip members={preset.members} size="sm" showWeapons {roster} plannedOperatorNames={queuedNames} />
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
            {:else}
              <span class="spb-muted">点击载入配队</span>
            {/if}
          </div>
        </button>
      {/each}
    {/if}
  </div>
</ResponsivePopover>

<style>
  :global(.spb-popover) {
    width: min(760px, calc(100vw - 1.5rem));
    max-height: min(640px, 80vh);
    padding: 0.75rem;
    gap: 0.625rem;
  }
  .spb-head { display: flex; align-items: center; gap: 0.5rem; flex-shrink: 0; }
  :global(.spb-search) { flex: 1; }
  .spb-chips { display: flex; align-items: center; gap: 0.35rem; overflow-x: auto; flex-shrink: 0; padding-bottom: 2px; }
  .spb-chip {
    display: inline-flex; align-items: center; gap: 0.25rem; flex-shrink: 0;
    height: 1.625rem; padding: 0 0.5rem; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle);
    color: var(--ink-secondary); font-size: 0.6875rem; font-weight: 600; white-space: nowrap;
  }
  .spb-chip.is-active { background: var(--ink); border-color: var(--ink); color: var(--surface); }
  .spb-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .spb-grid {
    flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain;
    display: grid; grid-template-columns: 1fr; gap: 0.5rem; align-content: start;
  }
  @media (min-width: 640px) { .spb-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .spb-empty { grid-column: 1 / -1; }
  .spb-card {
    display: flex; flex-direction: column; gap: 0.45rem; padding: 0.625rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-raised);
    text-align: left; transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .spb-card:hover { border-color: var(--border-strong); background: var(--surface); }
  .spb-card.is-active { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface)); }
  .spb-card-top { display: flex; align-items: center; justify-content: space-between; gap: 0.375rem; }
  .spb-card-name { display: inline-flex; align-items: center; gap: 0.35rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .spb-badges { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .spb-desc {
    margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-secondary);
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
  }
  .spb-card-foot { display: flex; justify-content: flex-end; font-size: 0.6875rem; font-weight: 600; }
  .spb-ok { display: inline-flex; align-items: center; gap: 2px; color: var(--ok); }
  .spb-add { display: inline-flex; align-items: center; gap: 2px; color: var(--ink); }
  .spb-muted { color: var(--ink-muted); font-weight: 500; }
</style>
