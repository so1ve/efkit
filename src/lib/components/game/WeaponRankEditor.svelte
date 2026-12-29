<script lang="ts">
  import { Minus, Plus } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    getCombatCatalog,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import {
    decomposeWeaponRanks,
    formatPotentialLabel,
    weaponRanksForEssencePreset,
    weaponRanksForPotential,
    type WeaponEssencePreset,
  } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";
  import { clampInt } from "#lib/utils/math";

  type ConcreteEssencePreset = Exclude<WeaponEssencePreset, "custom">;

  const WEAPON_POTENTIAL_OPTIONS = ([0, 1, 2, 3, 4, 5] as const).map((pot) => ({
    value: pot,
    label: formatPotentialLabel(pot),
  }));
  const ESSENCE_PRESET_OPTIONS: readonly {
    value: ConcreteEssencePreset;
    label: string;
    title: string;
  }[] = [
    { value: "flawless", label: "毕业基质", title: "毕业基质 (+5/+5/+3)" },
    { value: "transitional", label: "过渡", title: "过渡 (+2/+2/+1)" },
    { value: "none", label: "无基质", title: "无基质 (白板)" },
  ];
  const TERM_KIND_LABELS = ["基础", "附加", "技能"] as const;

  let {
    weaponId,
    weaponRanks,
    showHeader = true,
    onChangeRanks,
  }: {
    weaponId: string;
    weaponRanks: readonly [number, number, number];
    showHeader?: boolean;
    onChangeRanks: (nextRanks: [number, number, number]) => void;
  } = $props();

  const wpn = $derived(
    isCombatCatalogLoaded() ? getCombatCatalog().weapons[weaponId] : undefined,
  );
  const skillEntries = $derived(wpn?.skills ?? []);
  const skillCount = $derived(
    skillEntries.length > 0 ? skillEntries.length : weaponSkillCountFor(weaponId),
  );
  const info = $derived(decomposeWeaponRanks(weaponRanks, skillCount));
  const activeEssencePreset = $derived<ConcreteEssencePreset | null>(
    info.essencePreset === "custom" ? null : info.essencePreset,
  );

  function setTermLv(idx: number, nextLv: number) {
    const next: [number, number, number] = [...info.ranks];
    next[idx] = clampInt(nextLv, 1, 9, 4);
    onChangeRanks(next);
  }
</script>

<div class="wre-root">
  {#if showHeader}
    <div class="wre-head">
      <div class="wre-head-id">
        {#if wpn}
          <EnhancedImg picture={getWeaponPicture(wpn.icon)} alt={wpn.name} class="wre-icon" />
        {/if}
        <span class="ef-trunc wre-name">{wpn ? wpn.name : "当前武器"}</span>
        {#if wpn}
          <span class="wre-rarity tabular-nums" style:color={rarityColorVar(wpn.rarity)}>
            {wpn.rarity}★
          </span>
        {/if}
      </div>
      <span class="ef-badge font-display-num tabular-nums">
        词条 {info.ranks.slice(0, skillCount).join(" / ")}
      </span>
    </div>
  {/if}

  <div class="wre-sec">
    <div class="wre-row-lbl">
      <span>武器潜能</span>
    </div>
    <SegmentedControl
      value={info.potential}
      options={WEAPON_POTENTIAL_OPTIONS}
      size="xs"
      fullWidth
      ariaLabel="武器潜能"
      onchange={(pot) =>
        onChangeRanks(weaponRanksForPotential(pot, info.ranks, skillCount))}
    />
  </div>

  <div class="wre-sec wre-sec--sep">
    <div class="wre-row-lbl">
      <span>基质与词条</span>
      <SegmentedControl
        value={activeEssencePreset}
        options={ESSENCE_PRESET_OPTIONS}
        size="xs"
        ariaLabel="基质预设"
        onchange={(preset) =>
          onChangeRanks(
            weaponRanksForEssencePreset(preset, info.potential, skillCount),
          )}
      />
    </div>

    <div class="wre-terms">
      {#each [0, 1, 2] as idx (idx)}
        {#if idx < skillCount}
          {const sk = $derived(skillEntries[idx])}
          {const curLv = $derived(info.ranks[idx] ?? 4)}
          {const skLabel = $derived(sk ? sk.name : `词条 ${idx + 1}`)}
          {const kindTag = $derived(
            idx + 1 === skillCount ? "技能" : (TERM_KIND_LABELS[idx] ?? "属性"),
          )}
          <div class="wre-term-row">
            <div class="wre-term-name">
              <span class="wre-term-tag">{kindTag}</span>
              <span class="ef-trunc">{skLabel}</span>
            </div>
            <div class="wre-stepper tabular-nums">
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--icon"
                disabled={curLv <= 1}
                aria-label="{skLabel} 降一级"
                onclick={() => setTermLv(idx, curLv - 1)}
              >
                <Minus size={11} />
              </button>
              <span>Lv.{curLv}</span>
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--icon"
                disabled={curLv >= 9}
                aria-label="{skLabel} 升一级"
                onclick={() => setTermLv(idx, curLv + 1)}
              >
                <Plus size={11} />
              </button>
            </div>
          </div>
        {/if}
      {/each}
    </div>
  </div>
</div>

<style>
  .wre-root { display: flex; flex-direction: column; }
  .wre-head {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    margin-bottom: 0.5rem; padding-bottom: 0.375rem; border-bottom: 1px solid var(--border-subtle);
  }
  .wre-head-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  :global(.wre-icon) {
    width: 1.25rem; height: 1.25rem; flex-shrink: 0; border-radius: var(--radius-xs);
    background: var(--surface-subtle); object-fit: contain;
  }
  .wre-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .wre-rarity { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .wre-sec { display: flex; flex-direction: column; gap: 0.375rem; }
  .wre-sec--sep { margin-top: 0.5rem; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle); }
  .wre-row-lbl {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .wre-terms { display: flex; flex-direction: column; gap: 0.25rem; }
  .wre-term-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    min-height: 1.9rem; border-radius: var(--radius-sm); border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 50%, transparent);
    padding: 0.15rem 0.45rem; font-size: 0.72rem;
  }
  .wre-term-name { display: flex; min-width: 0; align-items: center; gap: 0.25rem; font-weight: 500; color: var(--ink); }
  .wre-term-tag {
    flex-shrink: 0; border-radius: var(--radius-xs); background: var(--surface);
    padding: 1px 4px; font-size: 0.6rem; font-weight: 500; color: var(--ink-muted);
  }
  .wre-stepper { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.2rem; }
  .wre-stepper span { width: 2rem; text-align: center; font-weight: 700; color: var(--ink); }
</style>
