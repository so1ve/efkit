<script lang="ts">
  import { Sparkles } from "@lucide/svelte";
  import type { FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import {
    getActiveT4Suits,
    getCombatCatalog,
    getCombatOperator,
    getEquipsByPart,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import type { GearOverrideSource } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import EquipPieceSlotButton from "./EquipPieceSlotButton.svelte";
  import EquipThumb from "./EquipThumb.svelte";
  import { detectActiveSuitId, getEquipStatChips } from "./equip-helpers";

  const SLOT_METAS: readonly { equipSlotIndex: 0 | 1 | 2 | 3; part: 0 | 1 | 2; label: string }[] = [
    { equipSlotIndex: 0, part: 0, label: "护甲" },
    { equipSlotIndex: 1, part: 1, label: "护手" },
    { equipSlotIndex: 2, part: 2, label: "配件1" },
    { equipSlotIndex: 3, part: 2, label: "配件2" },
  ];

  let {
    operatorId,
    equipIds,
    equipSources,
    isAutoScope = false,
    activeSuitId,
    forge,
    onSelectPiece,
    onToggleLock,
  }: {
    operatorId: OperatorId;
    equipIds: readonly [string, string, string, string];
    equipSources?: readonly GearOverrideSource[];
    isAutoScope?: boolean;
    activeSuitId?: string | null;
    forge: number;
    onSelectPiece: (equipSlotIndex: 0 | 1 | 2 | 3, equipId: string | null) => void;
    onToggleLock?: (equipSlotIndex: 0 | 1 | 2 | 3) => void;
  } = $props();

  let pickingSlot = $state<0 | 1 | 2 | 3 | null>(null);
  let pickerAnchorEl = $state<HTMLElement | null>(null);
  let pickerOpen = $state(false);
  let filterKey = $state("ALL");
  let query = $state("");

  const operatorLabel = $derived(OPERATOR_META[operatorId].name);
  const op = $derived(isCombatCatalogLoaded() ? getCombatOperator(operatorId) : undefined);
  const effectiveSuitId = $derived(
    activeSuitId !== undefined ? activeSuitId : detectActiveSuitId(equipIds),
  );
  const mainLabel = $derived(op ? ATTR_KEY_LABELS[op.mainAttr] : "主能力");
  const subLabel = $derived(op ? ATTR_KEY_LABELS[op.subAttr] : "副能力");
  const activeMeta = $derived(pickingSlot != null ? SLOT_METAS[pickingSlot] : undefined);
  const activeSlotLocked = $derived(
    isAutoScope && pickingSlot != null
      ? equipSources?.[pickingSlot] === "locked"
      : false,
  );

  const filterChips = $derived.by((): FilterChipOption<string>[] => {
    if (!isCombatCatalogLoaded()) return [{ key: "ALL", label: "全部" }];
    const suits = [...getActiveT4Suits()];
    if (effectiveSuitId) {
      suits.sort(
        (a, b) => Number(b.id === effectiveSuitId) - Number(a.id === effectiveSuitId),
      );
    }
    return [
      { key: "ALL", label: "全部" },
      { key: "CHARGE", label: "充能散件", color: "var(--auto)" },
      ...suits.map((s) => ({ key: s.id, label: s.name })),
    ];
  });

  const candidates = $derived.by(() => {
    if (!activeMeta || !isCombatCatalogLoaded()) return [];
    const curId = equipIds[activeMeta.equipSlotIndex];
    const q = query.trim().toLowerCase();
    const suitsMap = getCombatCatalog().suits;
    return getEquipsByPart(activeMeta.part)
      .map((eq) => {
        const chips = getEquipStatChips(eq, forge, mainLabel, subLabel);
        const suitName = eq.suitId && suitsMap[eq.suitId] ? suitsMap[eq.suitId].name : "";
        return { eq, chips, suitName, hasCharge: chips.some((c) => c.tone === "charge") };
      })
      .filter(({ eq, chips, suitName, hasCharge }) => {
        if (filterKey === "CHARGE" && !hasCharge) return false;
        if (filterKey !== "ALL" && filterKey !== "CHARGE" && eq.suitId !== filterKey) return false;
        if (!q) return true;
        const stats = chips.map((c) => `${c.label}${c.value}`).join(" ").toLowerCase();
        return (
          eq.name.toLowerCase().includes(q) ||
          suitName.toLowerCase().includes(q) ||
          stats.includes(q)
        );
      })
      .sort((a, b) => {
        const curDiff = Number(b.eq.id === curId) - Number(a.eq.id === curId);
        if (curDiff !== 0) return curDiff;
        return (
          Number(Boolean(effectiveSuitId && b.eq.suitId === effectiveSuitId)) -
          Number(Boolean(effectiveSuitId && a.eq.suitId === effectiveSuitId))
        );
      });
  });

  function openSlotPicker(idx: 0 | 1 | 2 | 3, el: HTMLElement | null) {
    if (pickerOpen && pickingSlot === idx) {
      pickerOpen = false;
      pickingSlot = null;
      return;
    }
    pickingSlot = idx;
    pickerAnchorEl = el;
    filterKey = "ALL";
    query = "";
    pickerOpen = true;
  }
</script>

<div class="ef-grid-2 elg-grid">
  {#each SLOT_METAS as meta (meta.equipSlotIndex)}
    <EquipPieceSlotButton
      {operatorId}
      equipSlotIndex={meta.equipSlotIndex}
      part={meta.part}
      partLabel={meta.label}
      equipId={equipIds[meta.equipSlotIndex]}
      source={equipSources?.[meta.equipSlotIndex] ?? "locked"}
      {isAutoScope}
      activeSuitId={effectiveSuitId}
      {forge}
      {mainLabel}
      {subLabel}
      isPicking={pickerOpen && pickingSlot === meta.equipSlotIndex}
      onPick={(el) => openSlotPicker(meta.equipSlotIndex, el)}
      onToggleLock={onToggleLock ? () => onToggleLock(meta.equipSlotIndex) : undefined}
    />
  {/each}
</div>

<SearchablePicker
  bind:open={pickerOpen}
  bind:query
  bind:filter={filterKey}
  title={activeMeta ? `更换 ${operatorLabel} ${activeMeta.label}` : "选择金装"}
  placeholder={activeMeta ? `搜索${activeMeta.label}或词条 (如 充能 / 智识)...` : "搜索金装..."}
  emptyText="无匹配散件"
  items={candidates}
  getKey={(c) => c.eq.id}
  getLabel={(c) => c.eq.name}
  {filterChips}
  selectedKey={activeMeta ? equipIds[activeMeta.equipSlotIndex] : ""}
  showDesktopHeader={true}
  anchorEl={pickerAnchorEl}
  panelClass="elg-popover"
  onSelect={(picked) => {
    if (pickingSlot != null) onSelectPiece(pickingSlot, picked.eq.id);
    pickerOpen = false;
    pickingSlot = null;
  }}
  onClose={() => (pickingSlot = null)}
>
  {#snippet item({ item: cand, active })}
    {const inSuit = $derived(Boolean(effectiveSuitId && cand.eq.suitId === effectiveSuitId))}
    <div class={["elg-cand", active && "is-cur"]}>
      <div class="elg-cand-left">
        <EquipThumb equipOrId={cand.eq} part={activeMeta?.part ?? 0} size="md" inActiveSuit={inSuit} />
        <div class="elg-cand-meta">
          <div class="elg-cand-name">
            <span class="ef-trunc">{cand.eq.name}</span>
            {#if active}<span class="elg-cur-tag">已穿</span>{/if}
          </div>
          {#if cand.suitName}<span class="elg-cand-suit">{cand.suitName} 套装部件</span>{/if}
        </div>
      </div>
      <div class="elg-cand-chips">
        {#each cand.chips as chip, cIdx (`${cand.eq.id}-${cIdx}`)}
          <span
            class={[
              "elg-chip font-display-num tabular-nums",
              chip.tone === "charge" && "is-charge",
              chip.tone === "special" && "is-special",
            ]}
          >
            {chip.label}{chip.value}
          </span>
        {/each}
      </div>
    </div>
  {/snippet}

  {#snippet footer()}
    {#if activeSlotLocked && pickingSlot != null}
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--auto elg-unlock-btn"
        onclick={() => {
          if (pickingSlot != null) onSelectPiece(pickingSlot, null);
          pickerOpen = false;
          pickingSlot = null;
        }}
      >
        <Sparkles size={12} /><span>恢复此部位自动推荐</span>
      </button>
    {/if}
  {/snippet}
</SearchablePicker>

<style>
  .elg-grid { gap: 0.375rem; }
  :global(.elg-popover) { --sp-width: 26rem; --sp-max-height: 460px; }
  .elg-cand {
    display: flex; flex-direction: column; align-items: flex-start; gap: 0.35rem;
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
  .elg-chip {
    display: inline-flex; align-items: center; border-radius: 2px; border: 1px solid var(--border-subtle);
    background: var(--surface-subtle); padding: 1px 4px; font-size: 0.625rem; line-height: 1.15; color: var(--ink-secondary);
  }
  .elg-chip.is-special { border-color: color-mix(in srgb, var(--accent) 55%, transparent); background: var(--accent-bg); font-weight: 600; color: var(--ink); }
  .elg-chip.is-charge { border-color: color-mix(in srgb, var(--auto) 40%, transparent); background: var(--auto-bg); font-weight: 600; color: var(--ink); }
  .elg-unlock-btn { width: 100%; justify-content: center; }
</style>
