<script lang="ts">
  import { Minus, Plus } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import {
    getCombatCatalog,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import { clampWeaponRanks } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";
  import { clampInt } from "#lib/utils/math";

  type RankPresetKey = "none" | "transitional" | "grad0" | "maxed";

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
  const ranks = $derived(clampWeaponRanks(weaponRanks, [9, 9, 4]));

  const presets = $derived<
    readonly { key: RankPresetKey; label: string; title: string; ranks: [number, number, number] }[]
  >(
    skillCount === 2
      ? [
          { key: "none", label: "白板", title: "词条 1/1", ranks: [1, 1, 1] },
          { key: "transitional", label: "过渡", title: "词条 6/2", ranks: [6, 2, 1] },
          { key: "grad0", label: "毕业0潜", title: "词条 9/4", ranks: [9, 4, 1] },
          { key: "maxed", label: "满级", title: "词条 9/9", ranks: [9, 9, 1] },
        ]
      : [
          { key: "none", label: "白板", title: "词条 1/1/1", ranks: [1, 1, 1] },
          { key: "transitional", label: "过渡", title: "词条 6/6/2", ranks: [6, 6, 2] },
          { key: "grad0", label: "毕业0潜", title: "词条 9/9/4", ranks: [9, 9, 4] },
          { key: "maxed", label: "满级", title: "词条 9/9/9", ranks: [9, 9, 9] },
        ],
  );

  function matchesPreset(target: readonly [number, number, number]): boolean {
    for (let i = 0; i < skillCount; i++) {
      if (ranks[i] !== target[i]) return false;
    }
    return true;
  }

  function setTermLv(idx: number, nextLv: number) {
    const next: [number, number, number] = [...ranks];
    next[idx] = clampInt(nextLv, 1, 9, 4);
    if (skillCount === 2) next[2] = 1;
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
        {ranks.slice(0, skillCount).join("/")}
      </span>
    </div>
  {/if}

  <div class="wre-sec">
    <div class="wre-presets" role="group" aria-label="词条等级快捷填充">
      {#each presets as preset (preset.key)}
        {const active = $derived(matchesPreset(preset.ranks))}
        <button
          type="button"
          aria-pressed={active}
          title={preset.title}
          class={["ef-btn ef-btn--xs wre-preset-btn", active && "ef-btn--dark"]}
          onclick={() => onChangeRanks([...preset.ranks])}
        >
          {preset.label}
        </button>
      {/each}
    </div>

    <div class="wre-terms">
      {#each [0, 1, 2] as idx (idx)}
        {#if idx < skillCount}
          {const sk = $derived(skillEntries[idx])}
          {const curLv = $derived(ranks[idx] ?? 4)}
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
    margin-bottom: 0.45rem; padding-bottom: 0.35rem; border-bottom: 1px solid var(--border-subtle);
  }
  .wre-head-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  :global(.wre-icon) {
    width: 1.25rem; height: 1.25rem; flex-shrink: 0; border-radius: var(--radius-xs);
    background: var(--surface-subtle); object-fit: contain;
  }
  .wre-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .wre-rarity { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .wre-sec { display: flex; flex-direction: column; gap: 0.4rem; }
  .wre-presets { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; }
  .wre-preset-btn { padding: 0 0.25rem; }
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
