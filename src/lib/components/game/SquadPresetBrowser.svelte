<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import {
    getCombatPresets,
    SQUAD_PRESET_GROUP_BY_KEY,
    SQUAD_PRESET_GROUPS,
    type CombatSquadPreset,
    type SquadPresetGroup,
  } from "#lib/domains/combat/presets";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import type { ProfileRosterMap } from "#lib/domains/roster/profile";
  import type { FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import SquadLineupStrip from "./SquadLineupStrip.svelte";

  type PresetFilterKey = "all" | "featured" | "wheelchair" | "budget" | SquadPresetGroup;

  let {
    open = $bindable(false),
    mode,
    activePresetId = "",
    roster,
    queuedOperatorIds,
    anchorEl = null,
    onSelectPreset,
  }: {
    open: boolean;
    mode: "combat" | "planner";
    activePresetId?: string;
    roster?: Partial<ProfileRosterMap>;
    queuedOperatorIds?: ReadonlySet<OperatorId>;
    anchorEl?: HTMLElement | null;
    onSelectPreset: (preset: CombatSquadPreset) => void;
  } = $props();

  let filter = $state<PresetFilterKey>("all");
  let query = $state("");

  const presets = $derived(getCombatPresets());

  const filterChips = $derived<readonly FilterChipOption<PresetFilterKey>[]>([
    { key: "all", label: "全部", count: presets.length },
    { key: "featured", label: "精选常用" },
    { key: "wheelchair", label: "省心轮椅" },
    { key: "budget", label: "低配过渡" },
    ...SQUAD_PRESET_GROUPS.map((g) => ({
      key: g.key as PresetFilterKey,
      label: g.label,
      color: g.color,
    })),
  ]);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return presets.filter((p) => {
      if (filter === "featured" && !p.featured) return false;
      else if (filter === "wheelchair" && p.origin !== "wheelchair") return false;
      else if (filter === "budget" && p.origin !== "budget") return false;
      else if (!["all", "featured", "wheelchair", "budget"].includes(filter) && p.group !== filter) {
        return false;
      }
      if (!q) return true;
      const hay = `${p.name} ${p.shortName} ${p.badge} ${p.description} ${p.members.map((m) => m.name).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  });

  const hasAnyOwned = $derived(
    roster ? Object.values(roster).some((e) => e?.owned) : false,
  );
</script>

<SearchablePicker
  bind:open
  bind:query
  bind:filter
  title={mode === "combat" ? `配队库 (${presets.length})` : "按配队批量导入养成队列"}
  placeholder="搜索队名、干员或体系..."
  emptyText="未找到匹配配队"
  items={filtered}
  getKey={(p) => p.id}
  getLabel={(p) => p.name}
  {filterChips}
  selectedKey={mode === "combat" ? activePresetId : ""}
  showDesktopHeader={true}
  gridColumns={2}
  {anchorEl}
  panelClass="spb-popover"
  onSelect={(preset) => {
    onSelectPreset(preset);
    if (mode === "combat") open = false;
  }}
>
  {#snippet item({ item: preset, active })}
    {const grp = $derived(SQUAD_PRESET_GROUP_BY_KEY[preset.group])}
    {const ownedCount = $derived(
      hasAnyOwned && roster
        ? preset.members.filter((m) => roster[m.operatorId]?.owned).length
        : null,
    )}
    {const missingQueueCount = $derived(
      queuedOperatorIds
        ? preset.members.filter((m) => !queuedOperatorIds.has(m.operatorId)).length
        : preset.members.length,
    )}
    <div class={["spb-card", active && "is-active"]}>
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
                ownedCount === preset.members.length && "ef-badge--ok",
              ]}
            >
              持{ownedCount}/{preset.members.length}
            </span>
          {/if}
        </div>
      </div>
      <SquadLineupStrip
        members={preset.members}
        size="sm"
        showWeapons
        {roster}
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
        {:else}
          <span class="spb-muted">点击载入配队</span>
        {/if}
      </div>
    </div>
  {/snippet}
</SearchablePicker>

<style>
  :global(.spb-popover) {
    width: min(760px, calc(100vw - 1.5rem));
    max-height: min(640px, 80vh);
  }
  .spb-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .spb-card {
    display: flex; flex-direction: column; gap: 0.45rem; padding: 0.625rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-raised);
    text-align: left; transition: border-color 0.14s ease, background-color 0.14s ease;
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
  .spb-muted { color: var(--ink-muted); font-weight: 500; }
</style>
