<script lang="ts">
  import { ChevronDown, Minus, Plus } from "@lucide/svelte";
  import {
    COMBAT_CATALOG,
    decomposeWeaponRanks,
    formatWeaponPotentialLabel,
    weaponRanksForEssencePreset,
    weaponRanksForPotential,
  } from "#lib/combat";
  import { cleanWeaponName, rarityColorVar, ResponsivePopover } from "#ui/index";

  const WEAPON_POTENTIAL_STEPS = [0, 1, 2, 3, 4, 5] as const;
  const ESSENCE_PRESETS = [
    { key: "flawless", label: "毕业基质", hint: "+5/+5/+3" },
    { key: "transitional", label: "过渡", hint: "+2/+2/+1" },
    { key: "none", label: "无基质", hint: "白板" },
  ] as const;
  const TERM_KIND_LABELS = ["基础", "附加", "特性"] as const;

  let {
    operatorName,
    weaponId,
    weaponRanks,
    align = "right",
    onChangeRanks,
  }: {
    operatorName: string;
    weaponId: string;
    weaponRanks: readonly [number, number, number];
    align?: "left" | "right";
    onChangeRanks: (nextRanks: [number, number, number]) => void;
  } = $props();

  let open = $state(false);

  const wpn = $derived(COMBAT_CATALOG.weapons[weaponId]);
  const info = $derived(decomposeWeaponRanks(weaponRanks));
  const potShort = $derived(formatWeaponPotentialLabel(info.potential));
  const hasNonDefaultEssence = $derived(info.essencePreset !== "flawless");
  const triggerText = $derived(
    info.essencePreset === "flawless"
      ? potShort
      : info.essencePreset === "none"
        ? `${potShort} 白板`
        : `${potShort} ${info.ranks.join("/")}`
  );
  const skillEntries = $derived(wpn?.skills ?? []);

  function setTermLv(idx: number, nextLv: number) {
    const clamped = Math.max(1, Math.min(9, nextLv));
    const next: [number, number, number] = [...info.ranks];
    next[idx] = clamped;
    onChangeRanks(next);
  }
</script>

<div class="wpc-wrap">
  <ResponsivePopover
    bind:open
    title="{operatorName} 武器潜能与基质"
    align={align === "right" ? "end" : "start"}
    panelClass="wpc-panel"
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        aria-label="{operatorName} 武器潜能与基质"
        title="武器潜能：{potShort} / 词条等级 {info.ranks.join("/")}（点击调整潜能 0-5 与基质词条）"
        class={[
          "wpc-trigger tabular-nums",
          open && "is-open",
          !open && (info.potential > 0 || hasNonDefaultEssence) && "is-set",
        ]}
      >
        <span>{triggerText}</span>
        <span class={["wpc-chev", open && "is-open"]}><ChevronDown size={12} /></span>
      </button>
    {/snippet}

    <div class="wpc-head">
      <div class="wpc-head-id">
        {#if wpn?.icon}
          <img src={wpn.icon} alt={wpn.name} loading="lazy" draggable="false" class="wpc-icon" />
        {/if}
        <span class="ef-trunc wpc-name">{wpn ? cleanWeaponName(wpn.name) : "当前武器"}</span>
        {#if wpn}
          <span class="wpc-rarity tabular-nums" style:color={rarityColorVar(wpn.rarity)}>{wpn.rarity}★</span>
        {/if}
      </div>
      <span class="ef-badge font-display-num tabular-nums">词条 {info.ranks.join(" / ")}</span>
    </div>

    <div class="wpc-sec">
      <div class="wpc-row-lbl">
        <span>武器潜能</span>
        <label class="wpc-num-in">
          <span>输入</span>
          <input
            type="number"
            min="0"
            max="5"
            aria-label="{operatorName} 武器潜能数值"
            value={info.potential}
            onchange={(e) => {
              const nextPot = Math.max(
                0,
                Math.min(5, Math.round(Number((e.currentTarget as HTMLInputElement).value) || 0))
              );
              onChangeRanks(weaponRanksForPotential(nextPot, info.ranks));
            }}
          />
          <span>潜</span>
        </label>
      </div>
      <div class="wpc-pot-grid">
        {#each WEAPON_POTENTIAL_STEPS as pot (pot)}
          <button
            type="button"
            class={["wpc-pot-btn tabular-nums", info.potential === pot && "is-active"]}
            onclick={() => onChangeRanks(weaponRanksForPotential(pot, info.ranks))}
          >
            {pot === 5 ? "满潜" : `${pot}潜`}
          </button>
        {/each}
      </div>
    </div>

    <div class="wpc-sec wpc-sec--sep">
      <div class="wpc-row-lbl">
        <span>基质与词条</span>
        <div class="wpc-presets">
          {#each ESSENCE_PRESETS as preset (preset.key)}
            <button
              type="button"
              title="{preset.label} ({preset.hint})"
              class={["wpc-preset-btn", info.essencePreset === preset.key && "is-active"]}
              onclick={() => onChangeRanks(weaponRanksForEssencePreset(preset.key, info.potential))}
            >
              {preset.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="wpc-terms">
        {#each [0, 1, 2] as idx (idx)}
          {const sk = $derived(skillEntries[idx])}
          {#if sk || idx < Math.max(2, skillEntries.length)}
            {const curLv = $derived(info.ranks[idx] ?? 4)}
            {const skLabel = $derived(sk ? cleanWeaponName(sk.name) : `词条 ${idx + 1}`)}
            {const kindTag = $derived(idx + 1 === skillEntries.length ? "特性" : (TERM_KIND_LABELS[idx] ?? "属性"))}
            <div class="wpc-term-row">
              <div class="wpc-term-name">
                <span class="wpc-term-tag">{kindTag}</span>
                <span class="ef-trunc">{skLabel}</span>
              </div>
              <div class="wpc-stepper tabular-nums">
                <button
                  type="button"
                  disabled={curLv <= 1}
                  aria-label="{skLabel} 降一级"
                  onclick={() => setTermLv(idx, curLv - 1)}
                ><Minus size={11} /></button>
                <span>Lv.{curLv}</span>
                <button
                  type="button"
                  disabled={curLv >= 9}
                  aria-label="{skLabel} 升一级"
                  onclick={() => setTermLv(idx, curLv + 1)}
                ><Plus size={11} /></button>
              </div>
            </div>
          {/if}
        {/each}
      </div>
    </div>
  </ResponsivePopover>
</div>

<style>
  .wpc-wrap { display: inline-flex; height: 100%; min-height: 1.75rem; flex-shrink: 0; }
  .wpc-trigger {
    display: inline-flex;
    height: 100%;
    align-items: center;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0 0.375rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink);
    white-space: nowrap;
  }
  .wpc-trigger:hover { border-color: var(--border-strong); }
  .wpc-trigger.is-set { border-color: var(--border-strong); background: var(--surface); }
  .wpc-trigger.is-open { border-color: var(--ink); background: var(--surface); box-shadow: var(--shadow-xs); }
  .wpc-chev { display: inline-flex; color: var(--ink-muted); transition: transform 0.14s ease; }
  .wpc-chev.is-open { transform: rotate(180deg); }
  :global(.wpc-panel) { width: 18rem; padding: 0.625rem; }
  .wpc-head {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    margin-bottom: 0.5rem; padding-bottom: 0.375rem; border-bottom: 1px solid var(--border-subtle);
  }
  .wpc-head-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .wpc-icon { width: 1.25rem; height: 1.25rem; flex-shrink: 0; border-radius: 2px; background: var(--surface-subtle); object-fit: contain; }
  .wpc-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .wpc-rarity { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .wpc-sec { display: flex; flex-direction: column; gap: 0.375rem; }
  .wpc-sec--sep { margin-top: 0.625rem; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle); }
  .wpc-row-lbl { display: flex; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .wpc-num-in { display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); }
  .wpc-num-in input {
    height: 1.25rem; width: 2rem; border-radius: 3px; border: 1px solid var(--border);
    background: var(--surface-subtle); text-align: center; font-size: 0.6875rem; font-weight: 700; color: var(--ink);
  }
  .wpc-pot-grid { display: grid; grid-template-columns: repeat(6, 1fr); gap: 0.25rem; }
  .wpc-pot-btn {
    height: 1.85rem; border-radius: 4px; border: 1px solid var(--border);
    background: var(--surface-subtle); font-size: 0.72rem; font-weight: 500; color: var(--ink-secondary);
  }
  .wpc-pot-btn:hover { border-color: var(--border-strong); color: var(--ink); }
  .wpc-pot-btn.is-active { border-color: var(--ink); background: var(--ink); font-weight: 700; color: var(--surface); }
  @media (min-width: 640px) { .wpc-pot-btn { height: 1.625rem; font-size: 0.6875rem; } }
  .wpc-presets { display: inline-flex; gap: 0.25rem; }
  .wpc-preset-btn {
    height: 1.65rem; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: var(--surface-subtle); padding: 0 0.45rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted);
  }
  .wpc-preset-btn.is-active { border-color: var(--ink); font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .wpc-preset-btn { height: 1.375rem; padding: 0 0.375rem; font-size: 0.656rem; } }
  .wpc-terms { display: flex; flex-direction: column; gap: 0.25rem; }
  .wpc-term-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    min-height: 2rem; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 50%, transparent);
    padding: 0 0.45rem; font-size: 0.72rem;
  }
  .wpc-term-name { display: flex; min-width: 0; align-items: center; gap: 0.25rem; font-weight: 500; color: var(--ink); }
  .wpc-term-tag { flex-shrink: 0; border-radius: 2px; background: var(--surface); padding: 1px 4px; font-size: 0.6rem; font-weight: 500; color: var(--ink-muted); }
  .wpc-stepper { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.2rem; }
  .wpc-stepper button {
    display: inline-flex; width: 1.6rem; height: 1.6rem; align-items: center; justify-content: center;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface); color: var(--ink-secondary);
  }
  .wpc-stepper button:disabled { opacity: 0.3; }
  .wpc-stepper span { width: 2rem; text-align: center; font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .wpc-stepper button { width: 1.25rem; height: 1.25rem; } }
</style>
