<script lang="ts">
  import type { Snippet } from "svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import { ELEMENT_COLORS, ELEMENT_LABELS } from "#lib/domains/combat/catalog";
  import type { CombatElement } from "#lib/domains/combat/types";
  import {
    ALL_OPERATOR_IDS,
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";

  export interface OperatorPickerOption {
    readonly id: OperatorId;
    readonly slug: string;
    readonly name: string;
    readonly enName: string;
    readonly rarity: number;
    readonly element: CombatElement;
    readonly weaponType: number;
  }

  type ElemFilter = "ALL" | CombatElement;

  const ELEMENT_CHIPS: readonly FilterChipOption<ElemFilter>[] = [
    { key: "ALL", label: "全部" },
    { key: "Physical", label: "物理", color: ELEMENT_COLORS.Physical },
    { key: "Fire", label: "灼热", color: ELEMENT_COLORS.Fire },
    { key: "Pulse", label: "电磁", color: ELEMENT_COLORS.Pulse },
    { key: "Cryst", label: "寒冷", color: ELEMENT_COLORS.Cryst },
    { key: "Natural", label: "自然", color: ELEMENT_COLORS.Natural },
  ];

  const ALL_OPERATORS: readonly OperatorPickerOption[] = [...ALL_OPERATOR_IDS]
    .map((id) => {
      const m = OPERATOR_META[id];
      return {
        id,
        slug: m.slug,
        name: m.name,
        enName: m.enName,
        rarity: m.rarity,
        element: m.element as CombatElement,
        weaponType: m.weaponType,
      };
    })
    .sort(compareOperatorsFeaturedFirst);

  let {
    open = $bindable(false),
    selectedId = "",
    selectedIds,
    title = "选择干员",
    placeholder = "搜索干员名称、属性或武器...",
    emptyText = "未找到匹配干员",
    align = "start",
    showDesktopHeader = false,
    closeOnSelect = true,
    draggableChannel,
    trigger,
    trailing,
    footer,
    onSelect,
  }: {
    open?: boolean;
    selectedId?: OperatorId | "";
    selectedIds?: ReadonlySet<OperatorId>;
    title?: string;
    placeholder?: string;
    emptyText?: string;
    align?: "start" | "center" | "end";
    showDesktopHeader?: boolean;
    closeOnSelect?: boolean;
    draggableChannel?: "combat-operator";
    trigger: Snippet<[{ props: Record<string, unknown> }]>;
    trailing?: Snippet<[{ op: OperatorPickerOption; active: boolean }]>;
    footer?: Snippet;
    onSelect: (operatorId: OperatorId) => void;
  } = $props();

  let query = $state("");
  let elemFilter = $state<ElemFilter>("ALL");

  const filteredOps = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return ALL_OPERATORS.filter((o) => {
      if (elemFilter !== "ALL" && o.element !== elemFilter) return false;
      if (!q) return true;
      return (
        o.name.toLowerCase().includes(q) ||
        o.enName.toLowerCase().includes(q) ||
        o.slug.toLowerCase().includes(q) ||
        ELEMENT_LABELS[o.element].includes(q) ||
        (WEAPON_TYPE_LABEL[o.weaponType] ?? "").toLowerCase().includes(q)
      );
    });
  });

  function handleSelect(op: OperatorPickerOption) {
    onSelect(op.id);
    if (closeOnSelect) {
      open = false;
      query = "";
    }
  }
</script>

<SearchablePicker
  bind:open
  bind:query
  bind:filter={elemFilter}
  {title}
  {placeholder}
  {emptyText}
  items={filteredOps}
  getKey={(o) => o.id}
  getLabel={(o) => o.name}
  filterChips={ELEMENT_CHIPS}
  selectedKey={selectedId}
  {align}
  {showDesktopHeader}
  panelClass="ef-op-picker-popover"
  onClose={() => {
    query = "";
  }}
  onSelect={handleSelect}
  {trigger}
  {footer}
>
  {#snippet item({ item: o, active })}
    {const isSelected = $derived(active || Boolean(selectedIds?.has(o.id)))}
    <div
      class={["ef-op-row", isSelected && "is-cur", draggableChannel && "is-drag"]}
      {@attach efDraggable({
        disabled: !draggableChannel,
        payload: { channel: "combat-operator", operatorId: o.id },
        ghost: { kind: "pill", badge: ELEMENT_LABELS[o.element], label: o.name },
      })}
    >
      <OperatorAvatar name={o.id} size="sm" />
      <span class="ef-trunc ef-op-name">{o.name}</span>
      <span class="ef-op-elem" style:color={ELEMENT_COLORS[o.element]}>
        {ELEMENT_LABELS[o.element]}
      </span>
      <span class="ef-op-rar tabular-nums" style:color={rarityColorVar(o.rarity)}>
        {o.rarity}★
      </span>
      {#if trailing}
        {@render trailing({ op: o, active: isSelected })}
      {/if}
    </div>
  {/snippet}
</SearchablePicker>

<style>
  :global(.ef-op-picker-popover) {
    --sp-width: 23rem;
    --sp-max-height: 24rem;
  }
  .ef-op-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    width: 100%;
    border-radius: 4px;
    padding: 0.35rem 0.45rem;
    font-size: 0.75rem;
    color: var(--ink);
  }
  .ef-op-row.is-drag {
    cursor: grab;
  }
  .ef-op-row:hover {
    background: var(--surface-subtle);
  }
  .ef-op-row.is-cur {
    background: var(--accent-bg);
    font-weight: 700;
  }
  .ef-op-name {
    flex: 1;
    font-weight: 600;
  }
  .ef-op-elem {
    font-size: 0.6875rem;
    font-weight: 600;
    flex-shrink: 0;
  }
  .ef-op-rar {
    font-size: 0.6875rem;
    font-weight: 600;
    flex-shrink: 0;
  }
</style>
