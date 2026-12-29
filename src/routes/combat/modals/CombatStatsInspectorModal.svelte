<script module lang="ts">
  export type StatsInspectorTab = "attributes" | "equipment";
</script>

<script lang="ts">
  import { BookOpen, X } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import {
    ELEMENT_COLORS,
    getCombatCatalog,
    getCombatOperator,
  } from "#lib/domains/combat/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import {
    decomposeWeaponRanks,
    formatWeaponPotentialLabel,
  } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import {
    formatPrebattlePotionEffects,
    formatTacticalItemSummary,
  } from "#lib/i18n/combat-consumables";
  import {
    ELEM_LABELS,
    PROFESSION_LABELS,
    ROLE_BADGE_LABELS,
  } from "#lib/i18n/combat-core";
  import { operatorAtlasHref } from "#lib/routes";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { ELITE_LABELS, rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import GearContribBreakdown from "./GearContribBreakdown.svelte";
  import OperatorAttrTable from "./OperatorAttrTable.svelte";

  const ZH_ELITE = ["精零", "精一", "精二", "精三", "精四"] as const;
  const VIEW_TABS: readonly TabItem<StatsInspectorTab>[] = [
    { value: "attributes", label: "干员属性面板" },
    { value: "equipment", label: "装备属性加成" },
  ];

  let {
    open = $bindable(false),
    tab = $bindable<StatsInspectorTab>("attributes"),
    activeSlotIndex,
    onSelectSlot,
    onClose,
  }: {
    open: boolean;
    tab?: StatsInspectorTab;
    activeSlotIndex: number;
    onSelectSlot: (slotIdx: number) => void;
    onClose: () => void;
  } = $props();

  let onlyBoostedAttrs = $state(false);
  let gearSummaryScope = $state<"equips_only" | "all_gear">("all_gear");

  const resolved = $derived(combatStore.resolvedSquad[activeSlotIndex] ?? combatStore.resolvedSquad[0]);
  const equipped = $derived(combatStore.activeConsumablesBySlot[activeSlotIndex] ?? combatStore.activeConsumablesBySlot[0]);
  const op = $derived(getCombatOperator(resolved.operatorId));
  const panel = $derived(
    combatStore.activePanels.find((p) => p?.operatorId === resolved.operatorId) ??
      combatStore.panelsResponse?.panels.find((p) => p?.operatorId === resolved.operatorId) ??
      null,
  );
  const weapon = $derived(getCombatCatalog().weapons[resolved.weaponId]);
  const weaponPotInfo = $derived(
    decomposeWeaponRanks(
      resolved.weaponRanks,
      weapon ? weapon.skills.length : weaponSkillCountFor(resolved.weaponId),
    ),
  );
  const operatorTabs = $derived<readonly TabItem<string>[]>(
    combatStore.resolvedSquad.map((s, idx) => ({
      value: String(idx),
      label: OPERATOR_META[s.operatorId].name,
      badge: `0${idx + 1}`,
    })),
  );
</script>

{#if op}
  <ResponsiveModal bind:open title="{op.name} 属性与装备加成详情" maxWidth="56rem" bodyClass="csi-body" {onClose}>
    {#snippet header()}
      <div class="csi-head">
        <TabsBar
          value={String(activeSlotIndex)}
          items={operatorTabs}
          ariaLabel="切换查看小队干员"
          variant="pill"
          onchange={(v) => onSelectSlot(Number(v))}
        />
        <div class="csi-head-r">
          <TabsBar
            bind:value={tab}
            items={VIEW_TABS}
            ariaLabel="面板视图切换"
            variant="segment"
          />
          <button
            type="button"
            class="ef-btn ef-btn--sm ef-btn--icon"
            aria-label="关闭属性与装备详情"
            onclick={onClose}
          >
            <X size={15} />
          </button>
        </div>
      </div>
    {/snippet}

    <div class="csi-id-strip">
      <div class="csi-id-left">
        <OperatorAvatar name={op.id} size="md" />
        <div class="csi-id-meta">
          <div class="csi-id-line">
            <h2>{op.name}</h2>
            <span style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
            <span class="csi-elem" style:color={ELEMENT_COLORS[op.element]}>{ELEM_LABELS[op.element]}</span>
            <small>
              {PROFESSION_LABELS[op.profession] ? `${PROFESSION_LABELS[op.profession]} / ` : ""}
              {WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}
            </small>
            {#if panel?.stanceBadge}<span class="ef-badge">{ROLE_BADGE_LABELS[panel.stanceBadge]}</span>{/if}
          </div>
          <div class="csi-id-sub tabular-nums">
            <span>{ZH_ELITE[resolved.elite] ?? ELITE_LABELS[resolved.elite]} Lv.{resolved.level}</span>
            <span>/ 干员 {resolved.potential}潜</span>
            {#if weapon}
              <span>/ {weapon.name} Lv.{resolved.weaponLevel} {formatWeaponPotentialLabel(weaponPotInfo.potential)}</span>
            {/if}
            <span>/ 精锻 +{resolved.equipForge}</span>
            <a
              href={operatorAtlasHref(op.id)}
              class="csi-atlas-btn"
              onclick={onClose}
            >
              <BookOpen size={11} />查看技能天赋
            </a>
          </div>
          {#if equipped.tacticalItem || equipped.prebattlePotion}
            <div class="csi-consumables">
              {#each [equipped.tacticalItem, equipped.prebattlePotion] as item (item?.id)}
                {#if item}
                  <span class="ef-badge ef-badge--accent csi-consumable">
                    <EnhancedImg picture={getItemPicture(item.icon)} class="csi-consumable-img" />
                    <strong>{item.name}</strong>
                    <span>{"category" in item ? formatPrebattlePotionEffects(item).join(" / ") : formatTacticalItemSummary(item)}</span>
                  </span>
                {/if}
              {/each}
            </div>
          {/if}
        </div>
      </div>

      {#if tab === "attributes"}
        <SegmentedControl
          value={onlyBoostedAttrs ? "boost" : "all"}
          ariaLabel="属性行筛选"
          options={[{ value: "all", label: "全部属性" }, { value: "boost", label: "仅加成项" }]}
          onchange={(v) => (onlyBoostedAttrs = v === "boost")}
        />
      {:else}
        <SegmentedControl
          value={gearSummaryScope}
          ariaLabel="装备加成汇总口径"
          options={[{ value: "all_gear", label: "含武器全部穿戴" }, { value: "equips_only", label: "仅4件装备+套装" }]}
          onchange={(v) => (gearSummaryScope = v)}
        />
      {/if}
    </div>

    {#if tab === "attributes"}
      {#if panel}
        <OperatorAttrTable {op} {panel} onlyBoosted={onlyBoostedAttrs} />
      {:else}
        <div class="ef-empty">正在计算干员完整属性面板...</div>
      {/if}
    {:else}
      <GearContribBreakdown
        {op}
        {resolved}
        {panel}
        gearScope={combatStore.state.gearScope}
        scope={gearSummaryScope}
      />
    {/if}
  </ResponsiveModal>
{/if}

<style>
  :global(.csi-body) { display: flex; flex-direction: column; gap: 0.75rem; }
  .csi-head { display: flex; flex-wrap: wrap; width: 100%; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .csi-head-r { display: flex; align-items: center; gap: 0.45rem; }
  .csi-id-strip {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-bottom: 0.625rem; border-bottom: 1px solid var(--border-subtle);
  }
  .csi-id-left { display: flex; min-width: 0; align-items: center; gap: 0.625rem; }
  .csi-id-meta { min-width: 0; }
  .csi-id-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .csi-id-line h2 { margin: 0; font-size: 0.9rem; font-weight: 700; }
  .csi-elem { border-radius: 3px; background: var(--surface-subtle); padding: 1px 5px; font-size: 0.6875rem; font-weight: 600; }
  .csi-id-line small { font-size: 0.72rem; color: var(--ink-secondary); }
  .csi-id-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; margin-top: 2px; font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-consumables { display: flex; flex-wrap: wrap; gap: 0.25rem; margin-top: 0.3rem; }
  .csi-consumable { flex-wrap: wrap; white-space: normal; }
  .csi-consumable :global(.csi-consumable-img) { display: block; width: 1rem; height: 1rem; object-fit: contain; }
  .csi-atlas-btn {
    display: inline-flex; align-items: center; gap: 3px; border: 0; background: transparent;
    padding: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink);
  }
  .csi-atlas-btn:hover { text-decoration: underline; }
</style>
