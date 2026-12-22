<script lang="ts">
  import { Crosshair, Swords } from "@lucide/svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/operators/atlas";
  import {
    combatPresetHref,
    essenceFocusHref,
    operatorAtlasHref,
  } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";

  let {
    entry,
  }: {
    entry: OperatorAtlasEntry;
  } = $props();

  const essenceGradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(essenceStore.selectedWeaponIds));
</script>

<section class="ef-panel ars-card">
  <div class="ars-head">
    <h2>推荐武器与基质</h2>
    <span class="ars-muted">词条可直接加入或跳转基质联刷</span>
  </div>
  <div class="ars-wpn-grid">
    {#each entry.recommendedWeapons as w (w.weaponId)}
      {const graduated = $derived(essenceGradSet.has(w.weaponId))}
      {const inList = $derived(essenceSelectedSet.has(w.weaponId))}
      <div class="ars-wpn-card">
        <div class="ars-wpn-top">
          <div class="ars-wpn-box" style:border-bottom-color={rarityColorVar(w.combatWeapon.rarity)}>
            <EnhancedImg
              picture={getWeaponPicture(w.combatWeapon.icon)}
              alt={w.combatWeapon.name}
              class="ars-wpn-img"
            />
          </div>
          <div class="ars-wpn-meta">
            <div class="ars-wpn-name-row">
              <strong class="ef-trunc">{w.combatWeapon.name}</strong>
              <span class="ars-wpn-r tabular-nums" style:color={rarityColorVar(w.combatWeapon.rarity)}>
                {w.combatWeapon.rarity}★
              </span>
              {#if w.isSignature}
                <span class="ef-badge ef-badge--solid-accent">专武</span>
              {:else if w.isPrimaryRecommended}
                <span class="ef-badge">首推</span>
              {/if}
              {#if w.essenceWeapon}
                <a
                  href={essenceFocusHref(w.weaponId)}
                  class="ef-btn ef-btn--xs ars-go-btn"
                  onclick={() => essenceStore.ensureSelected(w.weaponId)}
                >
                  <Crosshair size={11} /><span>去联刷</span>
                </a>
              {/if}
            </div>
            <div class="ars-muted tabular-nums">Lv.90 基础攻击 {w.atkAt90}</div>
          </div>
        </div>

        {#if w.skillDescsAtBase.length > 0}
          {const sk = $derived(w.skillDescsAtBase[w.skillDescsAtBase.length - 1])}
          <p class="ars-wpn-desc"><strong>{sk.name}：</strong>{sk.desc}</p>
        {/if}

        {#if w.essenceWeapon}
          <WeaponEssenceBar
            weapon={w.essenceWeapon}
            stop={w.bestStop}
            {graduated}
            inEssenceList={inList}
            compact
            onToggleGraduated={() => essenceStore.toggleGraduated(w.weaponId)}
            onToggleInEssenceList={() => essenceStore.toggleSelected(w.weaponId)}
          />
        {/if}
      </div>
    {/each}
  </div>
</section>

{#if entry.matchingPresets.length > 0}
  <section class="ef-panel ars-card">
    <div class="ars-head">
      <h2>推荐配队 ({entry.matchingPresets.length})</h2>
      <span class="ars-muted">点击队友头像可直接切换查看</span>
    </div>
    <div class="ars-preset-grid">
      {#each entry.matchingPresets as preset (preset.id)}
        <div class="ars-preset-card">
          <div class="ars-preset-top">
            <strong class="ef-trunc">{preset.name}</strong>
            <span class="ef-badge">{preset.badge}</span>
          </div>
          <SquadLineupStrip
            members={preset.members}
            size="sm"
            showWeapons
            roster={rosterStore.roster}
            plannedOperatorIds={plannerStore.plannedOperatorIds}
            getMemberHref={(m) => operatorAtlasHref(m.operatorId)}
          />
          <p class="ars-preset-desc">{preset.description}</p>
          <a href={combatPresetHref(preset.id)} class="ef-btn ef-btn--sm">
            <Swords size={12} /><span>载入排轴</span>
          </a>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .ars-card { padding: 0.875rem; }
  .ars-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; margin-bottom: 0.625rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle); }
  .ars-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ars-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .ars-wpn-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1024px) { .ars-wpn-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .ars-wpn-card { display: flex; flex-direction: column; justify-content: space-between; gap: 0.5rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 42%, transparent); }
  .ars-wpn-top { display: flex; align-items: flex-start; gap: 0.625rem; }
  .ars-wpn-box { display: flex; align-items: center; justify-content: center; width: 2.75rem; height: 2.75rem; padding: 3px; flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); border-bottom-width: 2px; background: var(--surface); }
  :global(.ars-wpn-img) { width: 100%; height: 100%; object-fit: contain; }
  .ars-wpn-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .ars-wpn-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; }
  .ars-wpn-r { font-weight: 700; font-size: 0.6875rem; }
  .ars-go-btn { margin-left: auto; }
  .ars-wpn-desc { margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-secondary); }
  .ars-preset-grid { display: grid; grid-template-columns: 1fr; gap: 0.625rem; }
  @media (min-width: 768px) { .ars-preset-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ars-preset-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .ars-preset-card { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .ars-preset-top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.75rem; color: var(--ink); }
  .ars-preset-desc { margin: 0; font-size: 0.6875rem; line-height: 1.5; color: var(--ink-secondary); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
</style>
