<script lang="ts">
  import { ChevronDown, Lock, SlidersHorizontal, Sparkles } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import {
    getActiveT4Suits,
    getCombatCatalog,
    resolveSuitIcon,
    type CombatEquipSuit,
  } from "#lib/domains/combat/catalog";
  import type { GearOverrideSource } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import EquipMiniStrip from "./EquipMiniStrip.svelte";

  type SuitPickerItem =
    | { kind: "auto" }
    | { kind: "suit"; suit: CombatEquipSuit };

  let {
    operatorId,
    currentSuitId,
    lockedSuitId = null,
    equipIds,
    equipSources,
    isAutoScope = false,
    forge,
    mainLabel,
    subLabel,
    onSelectSuit,
    onOpenPieceGrid,
  }: {
    operatorId: OperatorId;
    currentSuitId: string;
    lockedSuitId?: string | null;
    equipIds: readonly [string, string, string, string];
    equipSources?: readonly GearOverrideSource[];
    isAutoScope?: boolean;
    forge: number;
    mainLabel: string;
    subLabel: string;
    onSelectSuit: (suitId: string | null) => void;
    onOpenPieceGrid?: () => void;
  } = $props();

  let open = $state(false);
  let query = $state("");
  const operatorLabel = $derived(OPERATOR_META[operatorId].name);

  const activeSuit = $derived(
    currentSuitId !== "__custom__"
      ? getCombatCatalog().suits[currentSuitId]
      : undefined,
  );
  const hasAnyOverride = $derived(
    Boolean(lockedSuitId) || Boolean(equipSources?.some((s) => s === "locked")),
  );

  const items = $derived.by((): SuitPickerItem[] => {
    const q = query.trim().toLowerCase();
    const out: SuitPickerItem[] = [];
    if (!q && (isAutoScope || hasAnyOverride)) {
      out.push({ kind: "auto" });
    }
    for (const suit of getActiveT4Suits()) {
      if (q && !suit.name.toLowerCase().includes(q) && !suit.desc.toLowerCase().includes(q)) {
        continue;
      }
      out.push({ kind: "suit", suit });
    }
    return out;
  });

  const selectedKey = $derived(
    !hasAnyOverride && isAutoScope ? "__auto__" : (lockedSuitId ?? currentSuitId),
  );
</script>

<div class="slp-wrap">
  <SearchablePicker
    bind:open
    bind:query
    title="{operatorLabel} 选择 3 件套"
    placeholder="搜索 3 件套名称或效果..."
    emptyText="未找到匹配套装"
    {items}
    getKey={(entry) => (entry.kind === "auto" ? "__auto__" : entry.suit.id)}
    getLabel={(entry) => (entry.kind === "auto" ? "自动推荐" : entry.suit.name)}
    {selectedKey}
    panelClass="slp-popover"
    onSelect={(entry) => {
      onSelectSuit(entry.kind === "auto" ? null : entry.suit.id);
      open = false;
      query = "";
    }}
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        aria-label="{operatorLabel} 装备套装"
        class="slp-trigger"
      >
        <span class="slp-inner">
          <EquipMiniStrip
            {equipIds}
            {equipSources}
            {isAutoScope}
            activeSuitId={activeSuit?.id}
            {forge}
            {mainLabel}
            {subLabel}
            size="xs"
          />
          <span class="ef-trunc slp-name">
            {activeSuit ? `${activeSuit.name} 3件` : "散件混搭"}
          </span>
        </span>
        <span class={["slp-chev", open && "is-open"]}><ChevronDown size={14} /></span>
      </button>
    {/snippet}

    {#snippet item({ item: entry })}
      {#if entry.kind === "auto"}
        <div class={["slp-row slp-row--auto", !hasAnyOverride && "is-auto-on"]}>
          <span class="slp-auto-lbl"><Sparkles size={13} />自动推荐 3 件套与散件</span>
          {#if !hasAnyOverride}
            <span class="slp-auto-tag">自动</span>
          {/if}
        </div>
      {:else}
        {const isCurrent = $derived(entry.suit.id === currentSuitId)}
        {const isSuitLocked = $derived(lockedSuitId === entry.suit.id)}
        {const pic = $derived(getEquipPicture(resolveSuitIcon(entry.suit.id)))}
        <div
          class={["slp-row", isCurrent && "is-cur"]}
          {@attach efDraggable({
            payload: {
              channel: "combat-suit",
              suitId: entry.suit.id,
              suitName: `${entry.suit.name} 3件套`,
            },
            ghost: { kind: "pill", badge: "3件套", label: entry.suit.name },
          })}
        >
          <EnhancedImg picture={pic} alt={entry.suit.name} class="slp-icon" />
          <div class="slp-meta">
            <div class="slp-row-top">
              <strong>{entry.suit.name} 3件套</strong>
              {#if isSuitLocked}
                <span class="slp-badge-lock"><Lock size={10} />已锁套装</span>
              {:else if isCurrent}
                <span class="slp-badge-cur">当前</span>
              {/if}
            </div>
            <p>{entry.suit.desc}</p>
          </div>
        </div>
      {/if}
    {/snippet}

    {#snippet footer()}
      {#if onOpenPieceGrid}
        <button
          type="button"
          class="ef-btn ef-btn--xs slp-grid-btn"
          onclick={() => {
            open = false;
            onOpenPieceGrid();
          }}
        >
          <SlidersHorizontal size={12} />
          <span>逐件自选 4 件金装</span>
        </button>
      {/if}
    {/snippet}
  </SearchablePicker>
</div>

<style>
  .slp-wrap { height: 100%; min-width: 0; flex: 1; }
  .slp-trigger {
    display: flex; height: 100%; min-height: 1.75rem; width: 100%;
    align-items: center; justify-content: space-between; gap: 0.25rem;
    border: 0; background: transparent; padding: 0 0.375rem; text-align: left;
    font-size: 0.75rem; color: var(--ink);
  }
  .slp-inner { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .slp-name { font-weight: 600; }
  .slp-chev { display: inline-flex; flex-shrink: 0; color: var(--ink-muted); transition: transform 0.14s ease; }
  .slp-chev.is-open { transform: rotate(180deg); }
  :global(.slp-popover) { --sp-width: 21rem; --sp-max-height: 24rem; }
  .slp-row {
    display: flex; width: 100%; align-items: flex-start; gap: 0.5rem;
    border-radius: 4px; border: 1px solid transparent; padding: 0.45rem 0.5rem;
    text-align: left; color: var(--ink); cursor: grab;
  }
  .slp-row:hover { background: var(--surface-subtle); }
  .slp-row.is-cur { border-color: var(--accent); background: var(--accent-bg); }
  .slp-row--auto { align-items: center; justify-content: space-between; cursor: pointer; font-size: 0.75rem; }
  .slp-row--auto.is-auto-on { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 700; }
  .slp-auto-lbl { display: inline-flex; align-items: center; gap: 0.375rem; color: var(--auto); }
  .slp-auto-tag { border-radius: 3px; background: var(--auto); padding: 1px 4px; font-size: 0.6rem; font-weight: 700; color: #fff; }
  :global(.slp-icon) {
    width: 1.85rem; height: 1.85rem; flex-shrink: 0; margin-top: 2px;
    border-radius: 3px; border: 1px solid var(--border); background: var(--surface-subtle);
    object-fit: contain; padding: 2px;
  }
  .slp-meta { min-width: 0; flex: 1; }
  .slp-row-top { display: flex; align-items: center; justify-content: space-between; gap: 0.25rem; font-size: 0.75rem; }
  .slp-meta p {
    margin: 2px 0 0; font-size: 0.656rem; line-height: 1.35; color: var(--ink-muted);
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
  }
  .slp-badge-lock {
    display: inline-flex; align-items: center; gap: 2px; border-radius: 3px;
    background: var(--accent-bright); padding: 1px 4px; font-size: 0.6rem; font-weight: 700; color: var(--accent-ink);
  }
  .slp-badge-cur { border-radius: 3px; background: var(--ink); padding: 1px 4px; font-size: 0.6rem; font-weight: 700; color: var(--surface); }
  .slp-grid-btn { width: 100%; justify-content: center; }
</style>
