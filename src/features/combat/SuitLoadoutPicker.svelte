<script lang="ts">
  import { ChevronDown, Lock, Sparkles } from "@lucide/svelte";
  import { ACTIVE_T4_SUITS, COMBAT_CATALOG, resolveSuitIcon } from "#lib/combat";
  import { efDraggable, ResponsivePopover, SearchInput } from "#ui/index";
  import EquipMiniStrip from "./EquipMiniStrip.svelte";

  let {
    operatorName,
    currentSuitId,
    lockedSuitId = null,
    equipIds,
    equipLocked,
    isAutoScope = false,
    forge,
    mainLabel,
    subLabel,
    onSelectSuit,
    onUnlockSuit,
  }: {
    operatorName: string;
    currentSuitId: string;
    lockedSuitId?: string | null;
    equipIds: readonly [string, string, string, string];
    equipLocked?: readonly [boolean, boolean, boolean, boolean];
    isAutoScope?: boolean;
    forge: number;
    mainLabel: string;
    subLabel: string;
    onSelectSuit: (suitId: string) => void;
    onUnlockSuit?: () => void;
  } = $props();

  let open = $state(false);
  let query = $state("");

  const activeSuit = $derived(
    currentSuitId !== "__custom__" ? COMBAT_CATALOG.suits[currentSuitId] : undefined
  );
  const filteredSuits = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return ACTIVE_T4_SUITS;
    return ACTIVE_T4_SUITS.filter(
      (s) => s.name.toLowerCase().includes(q) || s.desc.toLowerCase().includes(q)
    );
  });
</script>

<div class="slp-wrap">
  <ResponsivePopover
    bind:open
    title="{operatorName} 选择 3 件套"
    scrollable={false}
    panelClass="slp-panel"
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        aria-haspopup="listbox"
        aria-label="{operatorName} 装备套装"
        class="slp-trigger"
      >
        <span class="slp-inner">
          <EquipMiniStrip
            {equipIds}
            {equipLocked}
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

    <SearchInput bind:value={query} allowClear placeholder="搜索 3 件套名称或效果..." class="slp-search" />

    <div class="slp-list">
      {#if isAutoScope && onUnlockSuit}
        <button
          type="button"
          class={["slp-row slp-row--auto", !lockedSuitId && !(equipLocked?.some(Boolean)) && "is-auto-on"]}
          onclick={() => {
            onUnlockSuit();
            open = false;
            query = "";
          }}
        >
          <span class="slp-auto-lbl"><Sparkles size={13} />自动匹配 3 件套与第 4 件散件</span>
          {#if !lockedSuitId && !(equipLocked?.some(Boolean))}
            <span class="slp-auto-tag">自动</span>
          {/if}
        </button>
      {/if}

      {#each filteredSuits as suit (suit.id)}
        {const isCurrent = $derived(suit.id === currentSuitId)}
        {const isSuitLocked = $derived(lockedSuitId === suit.id)}
        {const iconUrl = $derived(resolveSuitIcon(suit.id))}
        <button
          type="button"
          class={["slp-row", isCurrent && "is-cur"]}
          {@attach efDraggable({
            payload: { channel: "combat-suit", suitId: suit.id, suitName: `${suit.name} 3件套` },
            ghost: { kind: "pill", badge: "3件套", label: suit.name, iconUrl },
          })}
          onclick={() => {
            onSelectSuit(suit.id);
            open = false;
            query = "";
          }}
        >
          <img src={iconUrl} alt={suit.name} loading="lazy" draggable="false" class="slp-icon" />
          <div class="slp-meta">
            <div class="slp-row-top">
              <strong>{suit.name} 3件套</strong>
              {#if isSuitLocked}
                <span class="slp-badge-lock"><Lock size={10} />已锁套装</span>
              {:else if isCurrent}
                <span class="slp-badge-cur">当前</span>
              {/if}
            </div>
            <p>{suit.desc}</p>
          </div>
        </button>
      {/each}
    </div>
  </ResponsivePopover>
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
  :global(.slp-panel) { width: 20rem; max-height: 22rem; padding: 0.5rem; gap: 0.375rem; }
  :global(.slp-search) { flex-shrink: 0; }
  .slp-list { display: flex; flex-direction: column; gap: 0.25rem; min-height: 0; flex: 1; overflow-y: auto; }
  .slp-row {
    display: flex; width: 100%; align-items: flex-start; gap: 0.5rem;
    border-radius: 4px; border: 1px solid transparent; background: transparent;
    padding: 0.45rem 0.5rem; text-align: left; color: var(--ink); cursor: grab;
  }
  .slp-row:hover { background: var(--surface-subtle); }
  .slp-row.is-cur { border-color: var(--accent); background: var(--accent-bg); }
  .slp-row--auto { align-items: center; justify-content: space-between; cursor: pointer; font-size: 0.75rem; }
  .slp-row--auto.is-auto-on { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 700; }
  .slp-auto-lbl { display: inline-flex; align-items: center; gap: 0.375rem; color: var(--auto); }
  .slp-auto-tag { border-radius: 3px; background: var(--auto); padding: 1px 4px; font-size: 0.6rem; font-weight: 700; color: #fff; }
  .slp-icon {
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
</style>
