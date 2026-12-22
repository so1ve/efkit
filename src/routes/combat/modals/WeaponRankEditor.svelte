<script lang="ts">
  import { Minus, Plus } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getCombatCatalog } from "#lib/domains/combat/catalog";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    decomposeWeaponRanks,
    weaponRanksForEssencePreset,
    weaponRanksForPotential,
  } from "#lib/domains/combat/loadout";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";
  import { clampInt } from "#lib/utils/math";

  const WEAPON_POTENTIAL_STEPS = [0, 1, 2, 3, 4, 5] as const;
  const ESSENCE_PRESETS = [
    { key: "flawless", label: "毕业基质", hint: "+5/+5/+3" },
    { key: "transitional", label: "过渡", hint: "+2/+2/+1" },
    { key: "none", label: "无基质", hint: "白板" },
  ] as const;
  const TERM_KIND_LABELS = ["基础", "附加", "特性"] as const;

  let {
    operatorId,
    weaponId,
    weaponRanks,
    showHeader = true,
    onChangeRanks,
  }: {
    operatorId: OperatorId;
    weaponId: string;
    weaponRanks: readonly [number, number, number];
    showHeader?: boolean;
    onChangeRanks: (nextRanks: [number, number, number]) => void;
  } = $props();

  const wpn = $derived(getCombatCatalog().weapons[weaponId]);
  const info = $derived(decomposeWeaponRanks(weaponRanks));
  const skillEntries = $derived(wpn?.skills ?? []);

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
      <span class="ef-badge font-display-num tabular-nums">词条 {info.ranks.join(" / ")}</span>
    </div>
  {/if}

  <div class="wre-sec">
    <div class="wre-row-lbl">
      <span>武器潜能</span>
      <label class="wre-num-in">
        <span>输入</span>
        <input
          type="number"
          min="0"
          max="5"
          aria-label="{OPERATOR_META[operatorId].name} 武器潜能数值"
          value={info.potential}
          onchange={(e) => {
            const nextPot = clampInt((e.currentTarget as HTMLInputElement).value, 0, 5, 0);
            onChangeRanks(weaponRanksForPotential(nextPot, info.ranks));
          }}
        />
        <span>潜</span>
      </label>
    </div>
    <div class="wre-pot-grid">
      {#each WEAPON_POTENTIAL_STEPS as pot (pot)}
        <button
          type="button"
          class={["wre-pot-btn tabular-nums", info.potential === pot && "is-active"]}
          onclick={() => onChangeRanks(weaponRanksForPotential(pot, info.ranks))}
        >
          {pot === 5 ? "满潜" : `${pot}潜`}
        </button>
      {/each}
    </div>
  </div>

  <div class="wre-sec wre-sec--sep">
    <div class="wre-row-lbl">
      <span>基质与词条</span>
      <div class="wre-presets">
        {#each ESSENCE_PRESETS as preset (preset.key)}
          <button
            type="button"
            title="{preset.label} ({preset.hint})"
            class={["wre-preset-btn", info.essencePreset === preset.key && "is-active"]}
            onclick={() => onChangeRanks(weaponRanksForEssencePreset(preset.key, info.potential))}
          >
            {preset.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="wre-terms">
      {#each [0, 1, 2] as idx (idx)}
        {const sk = $derived(skillEntries[idx])}
        {#if sk || idx < Math.max(2, skillEntries.length)}
          {const curLv = $derived(info.ranks[idx] ?? 4)}
          {const skLabel = $derived(sk ? sk.name : `词条 ${idx + 1}`)}
          {const kindTag = $derived(
            idx + 1 === skillEntries.length ? "特性" : (TERM_KIND_LABELS[idx] ?? "属性"),
          )}
          <div class="wre-term-row">
            <div class="wre-term-name">
              <span class="wre-term-tag">{kindTag}</span>
              <span class="ef-trunc">{skLabel}</span>
            </div>
            <div class="wre-stepper tabular-nums">
              <button
                type="button"
                disabled={curLv <= 1}
                aria-label="{skLabel} 降一级"
                onclick={() => setTermLv(idx, curLv - 1)}
              >
                <Minus size={11} />
              </button>
              <span>Lv.{curLv}</span>
              <button
                type="button"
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
    width: 1.25rem; height: 1.25rem; flex-shrink: 0; border-radius: 2px;
    background: var(--surface-subtle); object-fit: contain;
  }
  .wre-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .wre-rarity { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .wre-sec { display: flex; flex-direction: column; gap: 0.375rem; }
  .wre-sec--sep { margin-top: 0.5rem; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle); }
  .wre-row-lbl {
    display: flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .wre-num-in {
    display: inline-flex; align-items: center; gap: 0.25rem;
    font-size: 0.656rem; font-weight: 500; color: var(--ink-muted);
  }
  .wre-num-in input {
    height: 1.25rem; width: 2rem; border-radius: 3px; border: 1px solid var(--border);
    background: var(--surface-subtle); text-align: center; font-size: 0.6875rem; font-weight: 700; color: var(--ink);
  }
  .wre-pot-grid { display: grid; grid-template-columns: repeat(6, 1fr); gap: 0.25rem; }
  .wre-pot-btn {
    height: 1.85rem; border-radius: 4px; border: 1px solid var(--border);
    background: var(--surface-subtle); font-size: 0.72rem; font-weight: 500; color: var(--ink-secondary);
  }
  .wre-pot-btn:hover { border-color: var(--border-strong); color: var(--ink); }
  .wre-pot-btn.is-active { border-color: var(--ink); background: var(--ink); font-weight: 700; color: var(--surface); }
  @media (min-width: 640px) { .wre-pot-btn { height: 1.625rem; font-size: 0.6875rem; } }
  .wre-presets { display: inline-flex; gap: 0.25rem; }
  .wre-preset-btn {
    height: 1.65rem; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: var(--surface-subtle); padding: 0 0.45rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted);
  }
  .wre-preset-btn.is-active { border-color: var(--ink); font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .wre-preset-btn { height: 1.375rem; padding: 0 0.375rem; font-size: 0.656rem; } }
  .wre-terms { display: flex; flex-direction: column; gap: 0.25rem; }
  .wre-term-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    min-height: 1.9rem; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 50%, transparent);
    padding: 0 0.45rem; font-size: 0.72rem;
  }
  .wre-term-name { display: flex; min-width: 0; align-items: center; gap: 0.25rem; font-weight: 500; color: var(--ink); }
  .wre-term-tag {
    flex-shrink: 0; border-radius: 2px; background: var(--surface);
    padding: 1px 4px; font-size: 0.6rem; font-weight: 500; color: var(--ink-muted);
  }
  .wre-stepper { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.2rem; }
  .wre-stepper button {
    display: inline-flex; width: 1.55rem; height: 1.55rem; align-items: center; justify-content: center;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface); color: var(--ink-secondary);
  }
  .wre-stepper button:disabled { opacity: 0.3; }
  .wre-stepper span { width: 2rem; text-align: center; font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .wre-stepper button { width: 1.25rem; height: 1.25rem; } }
</style>
