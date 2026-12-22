<script lang="ts">
  import { Lock, Sparkles, X } from "@lucide/svelte";
  import {
    ACTIVE_T4_SUITS,
    COMBAT_CATALOG,
    EQUIP_BY_ID,
    EQUIPS_BY_PART,
    resolveEquipIcon,
    resolveSuitIcon,
  } from "#lib/combat";
  import type { CombatEquipPieceDragPayload } from "#lib/dnd";
  import { efDraggable, efDropZone, HorizontalScrollStrip, SearchInput } from "#ui/index";
  import { getEquipStatChips } from "./equip-helpers";
  import EquipThumb from "./EquipThumb.svelte";

  const SLOT_METAS: readonly { equipSlotIndex: 0 | 1 | 2 | 3; part: 0 | 1 | 2; label: string }[] = [
    { equipSlotIndex: 0, part: 0, label: "护甲" },
    { equipSlotIndex: 1, part: 1, label: "护手" },
    { equipSlotIndex: 2, part: 2, label: "配件1" },
    { equipSlotIndex: 3, part: 2, label: "配件2" },
  ];

  let {
    operatorSlotIndex,
    operatorName,
    effectiveEquipIds,
    equipLocked,
    isAutoScope = true,
    activeSuitId = null,
    forge,
    mainLabel,
    subLabel,
    onSelectEquip,
    onToggleLock,
    onDropPiece,
  }: {
    operatorSlotIndex: number;
    operatorName: string;
    effectiveEquipIds: readonly [string, string, string, string];
    equipLocked: readonly [boolean, boolean, boolean, boolean];
    isAutoScope?: boolean;
    activeSuitId?: string | null;
    forge: number;
    mainLabel: string;
    subLabel: string;
    onSelectEquip: (equipSlotIndex: 0 | 1 | 2 | 3, nextEquipId: string) => void;
    onToggleLock: (equipSlotIndex: 0 | 1 | 2 | 3) => void;
    onDropPiece: (payload: CombatEquipPieceDragPayload, explicitEquipSlot: 0 | 1 | 2 | 3) => void;
  } = $props();

  let pickingSlot = $state<0 | 1 | 2 | 3 | null>(null);
  let filterKey = $state("ALL");
  let query = $state("");
  let overSlot = $state<number | null>(null);

  const activeMeta = $derived(pickingSlot != null ? SLOT_METAS[pickingSlot] : undefined);

  const filterSuits = $derived.by(() => {
    const list = [...ACTIVE_T4_SUITS];
    if (activeSuitId) {
      list.sort((a, b) => Number(b.id === activeSuitId) - Number(a.id === activeSuitId));
    }
    return list;
  });

  const pickerCandidates = $derived.by(() => {
    if (!activeMeta) return [];
    const curId = effectiveEquipIds[activeMeta.equipSlotIndex];
    const q = query.trim().toLowerCase();
    return EQUIPS_BY_PART[activeMeta.part]
      .map((eq) => {
        const chips = getEquipStatChips(eq, forge, mainLabel, subLabel);
        const suitName = eq.suitId && COMBAT_CATALOG.suits[eq.suitId] ? COMBAT_CATALOG.suits[eq.suitId].name : "";
        const hasCharge = chips.some((c) => c.tone === "charge");
        return { eq, chips, suitName, hasCharge };
      })
      .filter(({ eq, chips, suitName, hasCharge }) => {
        if (filterKey === "CHARGE" && !hasCharge) return false;
        if (filterKey !== "ALL" && filterKey !== "CHARGE" && eq.suitId !== filterKey) return false;
        if (q) {
          const statSearch = chips.map((c) => `${c.label}${c.value}`).join(" ").toLowerCase();
          if (!eq.name.toLowerCase().includes(q) && !suitName.toLowerCase().includes(q) && !statSearch.includes(q)) {
            return false;
          }
        }
        return true;
      })
      .sort((a, b) => {
        const aCur = Number(a.eq.id === curId);
        const bCur = Number(b.eq.id === curId);
        if (aCur !== bCur) return bCur - aCur;
        const aSuit = Number(Boolean(activeSuitId && a.eq.suitId === activeSuitId));
        const bSuit = Number(Boolean(activeSuitId && b.eq.suitId === activeSuitId));
        return bSuit - aSuit;
      });
  });
</script>

<div class="elg-root">
  <div class="elg-grid">
    {#each SLOT_METAS as meta (meta.label)}
      {const eqId = $derived(effectiveEquipIds[meta.equipSlotIndex])}
      {const eq = $derived(EQUIP_BY_ID.get(eqId))}
      {const suitName = $derived(eq?.suitId && COMBAT_CATALOG.suits[eq.suitId] ? COMBAT_CATALOG.suits[eq.suitId].name : null)}
      {const inActiveSuit = $derived(Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId))}
      {const chips = $derived(getEquipStatChips(eq, forge, mainLabel, subLabel))}
      {const isLocked = $derived(equipLocked[meta.equipSlotIndex])}
      {const isPicking = $derived(pickingSlot === meta.equipSlotIndex)}
      <div
        data-testid="fine-tune-equip-slot-{meta.equipSlotIndex}"
        class={[
          "elg-card",
          overSlot === meta.equipSlotIndex && "is-over",
          isPicking && "is-picking",
          !isAutoScope && "is-manual",
          isAutoScope && isLocked && "is-locked",
          isAutoScope && !isLocked && "is-auto",
        ]}
        {@attach efDropZone({
          accept: (p): p is CombatEquipPieceDragPayload =>
            p.channel === "combat-equip-piece" &&
            p.part === meta.part &&
            !(p.fromSlotIndex === operatorSlotIndex && p.fromEquipSlot === meta.equipSlotIndex),
          onStateChange: ({ isOver }) => {
            overSlot = isOver ? meta.equipSlotIndex : (overSlot === meta.equipSlotIndex ? null : overSlot);
          },
          onDrop: (p) => onDropPiece(p, meta.equipSlotIndex),
        })}
      >
        <button
          type="button"
          class={["elg-card-body", isAutoScope && "has-lock-pad"]}
          aria-expanded={isPicking}
          aria-label="更换 {operatorName} {meta.label} ({eq?.name ?? "未装备"})"
          {@attach efDraggable({
            disabled: !eq,
            payload: () => ({
              channel: "combat-equip-piece",
              equipId: eqId,
              equipName: eq?.name ?? eqId,
              part: meta.part,
              fromSlotIndex: operatorSlotIndex,
              fromEquipSlot: meta.equipSlotIndex,
            }),
            ghost: { kind: "pill", badge: meta.label, label: eq?.name ?? meta.label, iconUrl: resolveEquipIcon(eq, meta.part) },
          })}
          onclick={() => (pickingSlot = isPicking ? null : meta.equipSlotIndex)}
        >
          <EquipThumb equipOrId={eq} part={meta.part} size="lg" {inActiveSuit} />
          <div class="elg-meta">
            <div class="elg-top">
              <span class="elg-part">{meta.label}</span>
              {#if suitName}
                <span class={["ef-trunc elg-suit-tag", inActiveSuit && "is-active"]}>{suitName}</span>
              {/if}
            </div>
            <div class="ef-trunc elg-name" title={eq?.name}>{eq?.name ?? "点击选择装备"}</div>
            <div class="elg-chips">
              {#each chips as chip, cIdx (`${chip.label}-${cIdx}`)}
                <span class={["eq-chip font-display-num tabular-nums", chip.tone === "charge" && "eq-chip--charge", chip.tone === "special" && "eq-chip--special"]}>
                  {chip.label}{chip.value}
                </span>
              {/each}
            </div>
          </div>
        </button>

        {#if isAutoScope}
          <button
            type="button"
            aria-pressed={isLocked}
            class={["elg-lock-btn", isLocked ? "is-locked" : "is-auto"]}
            title={isLocked ? `${meta.label}已手动锁定（点击恢复自动推荐）` : `${meta.label}自动推荐中（点击固定当前散件）`}
            onclick={() => onToggleLock(meta.equipSlotIndex)}
          >
            {#if isLocked}<Lock size={10} /><span>已锁</span>{:else}<Sparkles size={10} /><span>自动</span>{/if}
          </button>
        {/if}
      </div>
    {/each}
  </div>

  {#if activeMeta}
    <div class="elg-picker">
      <div class="elg-picker-top">
        <strong>更换{activeMeta.label}</strong>
        <SearchInput bind:value={query} allowClear size="sm" surface="raised" placeholder="搜索{activeMeta.label}或词条 (如 充能 / 智识)..." class="elg-search" />
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="收起选装列表" onclick={() => (pickingSlot = null)}>
          <X size={13} />
        </button>
      </div>

      <HorizontalScrollStrip ariaLabel="套装与充能筛选">
        <div class="elg-filters">
          <button type="button" class={["elg-f-chip", filterKey === "ALL" && "is-all"]} onclick={() => (filterKey = "ALL")}>全部</button>
          <button type="button" class={["elg-f-chip", filterKey === "CHARGE" && "is-charge"]} onclick={() => (filterKey = filterKey === "CHARGE" ? "ALL" : "CHARGE")}>充能散件</button>
          {#each filterSuits as suit (suit.id)}
            <button
              type="button"
              class={["elg-f-chip", filterKey === suit.id && "is-suit"]}
              onclick={() => (filterKey = filterKey === suit.id ? "ALL" : suit.id)}
            >
              <img src={resolveSuitIcon(suit.id)} alt="" loading="lazy" draggable="false" />
              <span>{suit.name}</span>
            </button>
          {/each}
        </div>
      </HorizontalScrollStrip>

      <div class="elg-cand-list">
        {#if pickerCandidates.length === 0}
          <div class="elg-empty">无匹配散件</div>
        {:else}
          {#each pickerCandidates as { eq, chips, suitName } (eq.id)}
            {const isCurrent = $derived(effectiveEquipIds[activeMeta.equipSlotIndex] === eq.id)}
            {const inSuit = $derived(Boolean(activeSuitId && eq.suitId === activeSuitId))}
            <button
              type="button"
              class={["elg-cand", isCurrent && "is-cur"]}
              {@attach efDraggable({
                payload: { channel: "combat-equip-piece", equipId: eq.id, equipName: eq.name, part: activeMeta.part },
                ghost: { kind: "pill", badge: activeMeta.label, label: eq.name, iconUrl: resolveEquipIcon(eq, activeMeta.part) },
              })}
              onclick={() => {
                onSelectEquip(activeMeta.equipSlotIndex, eq.id);
                pickingSlot = null;
              }}
            >
              <div class="elg-cand-left">
                <EquipThumb equipOrId={eq} part={activeMeta.part} size="md" inActiveSuit={inSuit} />
                <div class="elg-cand-meta">
                  <div class="elg-cand-name">
                    <span class="ef-trunc">{eq.name}</span>
                    {#if isCurrent}<span class="elg-cur-tag">已穿</span>{/if}
                  </div>
                  {#if suitName}<span class="elg-cand-suit">{suitName} 套装部件</span>{/if}
                </div>
              </div>
              <div class="elg-cand-chips">
                {#each chips as chip, cIdx (`${eq.id}-${cIdx}`)}
                  <span class={["eq-chip font-display-num tabular-nums", chip.tone === "charge" && "eq-chip--charge", chip.tone === "special" && "eq-chip--special"]}>
                    {chip.label}{chip.value}
                  </span>
                {/each}
              </div>
            </button>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .elg-root { display: flex; flex-direction: column; gap: 0.5rem; }
  .elg-grid { display: grid; grid-template-columns: 1fr; gap: 0.375rem; }
  @media (min-width: 640px) { .elg-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .elg-card {
    position: relative; display: flex; align-items: flex-start; gap: 0.5rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0.375rem; transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .elg-card.is-auto { border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); }
  .elg-card.is-locked { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 38%, transparent); }
  .elg-card.is-picking { border-color: var(--ink); background: var(--surface-subtle); }
  .elg-card.is-over { border-color: var(--accent); background: var(--accent-bg); box-shadow: 0 0 0 1px var(--accent-bright); }
  .elg-card-body {
    display: flex; min-width: 0; flex: 1; align-items: flex-start; gap: 0.5rem;
    border: 0; background: transparent; padding: 0; text-align: left;
  }
  .elg-card-body.has-lock-pad { padding-right: 2.75rem; }
  .elg-meta { min-width: 0; flex: 1; }
  .elg-top { display: flex; align-items: center; gap: 0.25rem; font-size: 0.625rem; line-height: 1; }
  .elg-part { font-weight: 600; color: var(--ink-muted); flex-shrink: 0; }
  .elg-suit-tag { border-radius: 2px; background: color-mix(in srgb, var(--surface) 70%, transparent); padding: 1px 4px; font-weight: 600; color: var(--ink-muted); }
  .elg-suit-tag.is-active { background: var(--surface); color: var(--ink); }
  .elg-name { margin-top: 2px; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .elg-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; margin-top: 0.25rem; }
  .eq-chip {
    display: inline-flex; align-items: center; gap: 2px; border-radius: 2px;
    border: 1px solid var(--border-subtle); background: var(--surface);
    padding: 1px 4px; font-size: 0.625rem; line-height: 1.15; color: var(--ink-secondary);
  }
  .eq-chip--special { border-color: color-mix(in srgb, var(--accent) 55%, transparent); background: var(--accent-bg); font-weight: 600; color: var(--ink); }
  .eq-chip--charge { border-color: color-mix(in srgb, #4b83bd 40%, transparent); background: color-mix(in srgb, #4b83bd 14%, transparent); font-weight: 600; color: var(--ink); }
  .elg-lock-btn {
    position: absolute; top: 0.375rem; right: 0.375rem;
    display: inline-flex; height: 1.35rem; align-items: center; gap: 2px;
    border-radius: 4px; padding: 0 0.3rem; font-size: 0.6rem; font-weight: 700;
  }
  .elg-lock-btn.is-locked { border: 1px solid var(--accent); background: var(--accent-bg); color: var(--ink); }
  .elg-lock-btn.is-auto { border: 1px dashed var(--auto-border); background: var(--surface); color: var(--auto); }
  .elg-picker {
    display: flex; flex-direction: column; gap: 0.375rem;
    border-radius: 6px; border: 1px solid var(--border-strong);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); padding: 0.5rem;
  }
  .elg-picker-top { display: flex; align-items: center; gap: 0.375rem; font-size: 0.75rem; color: var(--ink); }
  .elg-picker-top strong { flex-shrink: 0; }
  :global(.elg-search) { min-width: 0; flex: 1; }
  .elg-filters { display: flex; align-items: center; gap: 0.25rem; padding-bottom: 2px; }
  .elg-f-chip {
    display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    padding: 0.2rem 0.4rem; font-size: 0.656rem; font-weight: 600; color: var(--ink-secondary); white-space: nowrap;
  }
  .elg-f-chip img { width: 14px; height: 14px; object-fit: contain; }
  .elg-f-chip.is-all { border-color: var(--ink); background: var(--ink); color: var(--surface); }
  .elg-f-chip.is-charge { border-color: #4b83bd; background: color-mix(in srgb, #4b83bd 18%, transparent); color: var(--ink); }
  .elg-f-chip.is-suit { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .elg-cand-list { display: flex; flex-direction: column; gap: 0.25rem; max-height: 13rem; overflow-y: auto; }
  .elg-empty { padding: 1rem 0; text-align: center; font-size: 0.75rem; color: var(--ink-muted); }
  .elg-cand {
    display: flex; flex-direction: column; align-items: flex-start; gap: 0.375rem;
    width: 100%; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: var(--surface); padding: 0.45rem 0.5rem; text-align: left;
  }
  .elg-cand:hover { border-color: var(--border-strong); }
  .elg-cand.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 60%, transparent); }
  @media (min-width: 640px) { .elg-cand { flex-direction: row; align-items: center; justify-content: space-between; } }
  .elg-cand-left { display: flex; min-width: 0; align-items: center; gap: 0.5rem; }
  .elg-cand-meta { min-width: 0; }
  .elg-cand-name { display: flex; align-items: center; gap: 0.25rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .elg-cur-tag { flex-shrink: 0; border-radius: 2px; background: var(--ink); padding: 1px 4px; font-size: 0.5625rem; color: var(--surface); }
  .elg-cand-suit { font-size: 0.625rem; color: var(--ink-muted); }
  .elg-cand-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; padding-left: 2.5rem; }
  @media (min-width: 640px) { .elg-cand-chips { flex-shrink: 0; justify-content: flex-end; padding-left: 0; } }
</style>
