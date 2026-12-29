<script lang="ts">
  import { ChevronDown, Lock, Sparkles } from "@lucide/svelte";
  import {
    getEssenceCatalog,
    isEssenceCatalogLoaded,
    shortPrimName,
    termName,
  } from "#lib/domains/essence/catalog";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    getPlannerCatalog,
    getPlannerOperator,
    weaponsForOperator,
    type CatalogWeapon,
  } from "#lib/domains/planner/catalog";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";

  type WeaponPickerEntry =
    | { kind: "auto" }
    | { kind: "weapon"; weapon: CatalogWeapon };

  let {
    operatorId,
    weaponId,
    fullWidth = false,
    surface = "raised",
    compactTrigger = false,
    borderless = false,
    allowAuto = false,
    isAuto = false,
    isLocked = false,
    onchange,
    onSelectAuto,
  }: {
    operatorId: OperatorId;
    weaponId: string;
    fullWidth?: boolean;
    surface?: "raised" | "subtle";
    compactTrigger?: boolean;
    borderless?: boolean;
    allowAuto?: boolean;
    isAuto?: boolean;
    isLocked?: boolean;
    onchange: (nextWeaponId: string) => void;
    onSelectAuto?: () => void;
  } = $props();

  let open = $state(false);
  let query = $state("");

  const operatorLabel = $derived(OPERATOR_META[operatorId].name);
  const op = $derived(getPlannerOperator(operatorId));
  const recIds = $derived(new Set(op?.recommendedWeapons ?? []));
  const signatureId = $derived(op?.recommendedWeapons?.[0] ?? "");
  const options = $derived(weaponsForOperator(operatorId));
  const selected = $derived<CatalogWeapon | undefined>(
    getPlannerCatalog().weapons[weaponId] ?? options[0],
  );
  const essenceWeapons = $derived(
    isEssenceCatalogLoaded() ? getEssenceCatalog().weapons : null,
  );

  const items = $derived.by((): WeaponPickerEntry[] => {
    const q = query.trim().toLowerCase();
    const out: WeaponPickerEntry[] = [];
    if (!q && allowAuto && onSelectAuto) {
      out.push({ kind: "auto" });
    }
    for (const w of options) {
      if (q) {
        const ew = essenceWeapons?.[w.id];
        const termStr = ew
          ? `${ew.terms.map(termName).join(" ")} ${ew.specialtySkill}`
          : "";
        if (!`${w.name} ${termStr}`.toLowerCase().includes(q)) continue;
      }
      out.push({ kind: "weapon", weapon: w });
    }
    return out;
  });

  const selectedKey = $derived(
    selected?.id ?? (allowAuto && isAuto ? "__auto__" : ""),
  );
</script>

<div class={fullWidth ? "wp-wrap wp-wrap--full" : "wp-wrap"}>
  <SearchablePicker
    bind:open
    bind:query
    title="{operatorLabel} 选择武器"
    placeholder="搜索{WEAPON_TYPE_LABEL[op?.weaponType ?? 1] ?? '武器'}或词条..."
    emptyText="未找到匹配武器"
    {items}
    getKey={(entry) => (entry.kind === "auto" ? "__auto__" : entry.weapon.id)}
    getLabel={(entry) => (entry.kind === "auto" ? "自动推荐武器" : entry.weapon.name)}
    {selectedKey}
    panelClass="wp-popover"
    onSelect={(entry) => {
      if (entry.kind === "auto") {
        onSelectAuto?.();
      } else {
        onchange(entry.weapon.id);
      }
      open = false;
      query = "";
    }}
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        class={[
          `wp-trigger wp-trigger--${surface}`,
          fullWidth && "is-full",
          compactTrigger && "is-compact",
          borderless && "is-borderless",
        ]}
      >
        <span class="wp-trigger-inner">
          {#if selected}
            <EnhancedImg
              picture={getWeaponPicture(selected.icon)}
              alt={selected.name}
              class="wp-trigger-icon"
            />
          {/if}
          <span class="wp-name ef-trunc">
            {selected ? selected.name : "选择武器"}
          </span>
          {#if selected}
            <span class="wp-rarity tabular-nums" style:color={rarityColorVar(selected.rarity)}>
              {selected.rarity}★
            </span>
          {/if}
          {#if !compactTrigger && selected && selected.id === signatureId}
            <span class="ef-badge ef-badge--accent">首推</span>
          {:else if !compactTrigger && selected && recIds.has(selected.id)}
            <span class="ef-badge">适配</span>
          {/if}
        </span>
        <span class={["wp-chev", open && "is-open"]}><ChevronDown size={14} /></span>
      </button>
    {/snippet}

    {#snippet item({ item: entry, active })}
      {#if entry.kind === "auto"}
        <div class={["wp-auto-row", isAuto && "is-auto-on"]}>
          <span class="wp-auto-lbl"><Sparkles size={13} />自动推荐武器</span>
          {#if isAuto}
            <span class="wp-auto-tag">自动</span>
          {/if}
        </div>
      {:else}
        {const w = $derived(entry.weapon)}
        {const isSig = $derived(w.id === signatureId)}
        {const isRec = $derived(recIds.has(w.id))}
        {const ew = $derived(essenceWeapons?.[w.id])}
        {const statLine = $derived(
          ew ? `${shortPrimName(ew.terms[0])} / ${shortPrimName(ew.terms[1])} / ${ew.specialtySkill}` : "",
        )}
        <div class={["wp-item", active && "is-active"]}>
          <EnhancedImg picture={getWeaponPicture(w.icon)} alt={w.name} class="wp-item-icon" />
          <div class="wp-item-meta">
            <div class="wp-item-top">
              <span class="ef-trunc wp-item-name">{w.name}</span>
              {#if active && allowAuto && isLocked}
                <span class="wp-badge-lock"><Lock size={9} />已锁</span>
              {:else if active && allowAuto && isAuto}
                <span class="wp-badge-cur">当前</span>
              {/if}
              {#if isSig}
                <span class="ef-badge ef-badge--solid-accent">首推</span>
              {:else if isRec}
                <span class="ef-badge">推荐</span>
              {/if}
            </div>
            {#if statLine}
              <div class="wp-item-sub ef-trunc">{statLine}</div>
            {/if}
          </div>
          <span class="wp-item-rarity tabular-nums" style:color={rarityColorVar(w.rarity)}>
            {w.rarity}★
          </span>
        </div>
      {/if}
    {/snippet}
  </SearchablePicker>
</div>

<style>
  .wp-wrap { display: inline-flex; min-width: 0; }
  .wp-wrap--full { flex: 1; display: flex; }
  .wp-trigger {
    display: inline-flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    min-height: 1.75rem; max-width: 100%; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised);
    color: var(--ink); font-size: 0.75rem;
  }
  .wp-trigger--subtle { background: var(--surface-subtle); }
  .wp-trigger.is-full { width: 100%; }
  .wp-trigger.is-compact { gap: 0.25rem; padding: 0 0.375rem; }
  .wp-trigger.is-borderless { border: 0; background: transparent; }
  .wp-trigger:hover:not(.is-borderless) { border-color: var(--border-strong); }
  .wp-trigger-inner { display: flex; align-items: center; gap: 0.375rem; min-width: 0; overflow: hidden; }
  :global(.wp-trigger-icon) { width: 1.125rem; height: 1.125rem; flex-shrink: 0; object-fit: contain; }
  .wp-name { font-weight: 600; }
  .wp-rarity { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .wp-chev { display: inline-flex; flex-shrink: 0; color: var(--ink-muted); transition: transform 0.14s ease; }
  .wp-chev.is-open { transform: rotate(180deg); }
  :global(.wp-popover) { --sp-width: 20rem; --sp-max-height: 360px; }
  .wp-auto-row {
    display: flex; width: 100%; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.45rem 0.5rem; border-radius: 4px; border: 1px solid transparent;
    font-size: 0.75rem; cursor: pointer;
  }
  .wp-auto-row:hover { background: var(--surface-subtle); }
  .wp-auto-row.is-auto-on {
    border-color: var(--auto-border); background: var(--auto-bg); font-weight: 700;
  }
  .wp-auto-lbl { display: inline-flex; align-items: center; gap: 0.375rem; color: var(--auto); }
  .wp-auto-tag {
    border-radius: 3px; background: var(--auto); padding: 1px 4px;
    font-size: 0.6rem; font-weight: 700; color: #fff;
  }
  .wp-item {
    display: flex; align-items: center; gap: 0.5rem; width: 100%;
    padding: 0.4rem 0.5rem; border-radius: 4px; color: var(--ink); font-size: 0.75rem;
  }
  .wp-item:hover { background: var(--surface-subtle); }
  .wp-item.is-active { background: var(--accent-bg); font-weight: 600; }
  :global(.wp-item-icon) {
    width: 1.75rem; height: 1.75rem; flex-shrink: 0; border-radius: 3px;
    background: var(--surface-subtle); object-fit: contain;
  }
  .wp-item-meta { flex: 1; min-width: 0; }
  .wp-item-top { display: flex; align-items: center; gap: 0.25rem; }
  .wp-item-name { font-weight: 600; }
  .wp-badge-lock {
    display: inline-flex; flex-shrink: 0; align-items: center; gap: 2px; border-radius: 3px;
    background: var(--accent-bright); padding: 1px 4px; font-size: 0.6rem; font-weight: 700;
    color: var(--accent-ink);
  }
  .wp-badge-cur {
    flex-shrink: 0; border-radius: 3px; background: var(--ink); padding: 1px 4px;
    font-size: 0.6rem; font-weight: 700; color: var(--surface);
  }
  .wp-item-sub { margin-top: 2px; font-size: 0.65rem; font-weight: 400; color: var(--ink-muted); }
  .wp-item-rarity { width: 1.5rem; flex-shrink: 0; text-align: right; font-size: 0.6875rem; font-weight: 600; }
</style>
