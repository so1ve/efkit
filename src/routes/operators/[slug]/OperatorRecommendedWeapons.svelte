<script lang="ts">
  import { Check, Crosshair } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/atlas";
  import {
    defaultWeaponForOperator,
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { essenceFocusHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";

  let {
    operatorId,
    weapons,
  }: {
    operatorId?: OperatorId;
    weapons: OperatorAtlasEntry["recommendedWeapons"];
  } = $props();

  const essenceGradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(essenceStore.selectedWeaponIds));
  const rosterEntry = $derived(operatorId ? rosterStore.roster[operatorId] : undefined);
  const equippedWeaponId = $derived(
    operatorId && rosterEntry?.owned
      ? rosterEntry.weaponId || defaultWeaponForOperator(operatorId)
      : "",
  );

  function equipForOperator(weaponId: string, weaponName: string, graduated: boolean) {
    if (!operatorId) return;
    if (!rosterEntry?.owned) {
      rosterStore.updateEntry(operatorId, { owned: true });
    }
    rosterStore.equipWeapon(operatorId, weaponId, { graduated });
    toast.success(`已为「${OPERATOR_META[operatorId].name}」装备「${weaponName}」`);
  }
</script>

<section>
  <h2 class="ef-sec-title">{t.weapons}</h2>
  <div class="ef-grid-2--lg orw-weapons">
    {#each weapons as w (w.weaponId)}
      {const graduated = $derived(essenceGradSet.has(w.weaponId))}
      {const inList = $derived(essenceSelectedSet.has(w.weaponId))}
      {const isEquipped = $derived(Boolean(operatorId && equippedWeaponId === w.weaponId))}
      <div class={["ef-panel orw-card", w.isSignature && "signature"]}>
        <div class="orw-top">
          <div class="orw-box" style:border-bottom-color={rarityColorVar(w.weapon.rarity)}>
            <EnhancedImg
              picture={getWeaponPicture(w.weapon.icon)}
              alt={w.weapon.name}
              class="orw-img"
            />
          </div>
          <div class="orw-meta">
            <div class="orw-name-row">
              <strong>{w.weapon.name}</strong>
              <span class="orw-r tabular-nums" style:color={rarityColorVar(w.weapon.rarity)}>
                {w.weapon.rarity}★
              </span>
              {#if w.isSignature}
                <span class="ef-badge ef-badge--accent">专武</span>
              {:else if w.isPrimaryRecommended}
                <span class="ef-badge">首推</span>
              {/if}
              <div class="orw-acts">
                {#if operatorId}
                  {#if isEquipped}
                    <span class="ef-badge ef-badge--ok"><Check size={10} />当前装备</span>
                  {:else}
                    <button
                      type="button"
                      class="ef-btn ef-btn--xs"
                      onclick={() => equipForOperator(w.weaponId, w.weapon.name, graduated)}
                    >
                      装备
                    </button>
                  {/if}
                {/if}
                {#if w.essenceWeapon}
                  <a
                    href={essenceFocusHref(w.weaponId)}
                    class="ef-btn ef-btn--xs"
                    onclick={() => essenceStore.ensureSelected(w.weaponId)}
                  >
                    <Crosshair size={11} /><span>去联刷</span>
                  </a>
                {/if}
              </div>
            </div>
            <div class="ef-sec-meta tabular-nums">Lv.90 基础攻击 {w.atkAt90}</div>
          </div>
        </div>

        {#if w.skillDescsAtBase.length > 0}
          {const sk = $derived(w.skillDescsAtBase[w.skillDescsAtBase.length - 1])}
          <p class="orw-desc"><strong>{sk.name}：</strong>{sk.desc}</p>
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

<style>
  h2 { margin-bottom: 0.625rem; font-size: 0.9375rem; }
  .orw-weapons { align-items: stretch; }
  .orw-card { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; min-width: 0; }
  .signature { border-color: color-mix(in srgb, var(--accent) 52%, var(--border)); }
  .orw-top { display: flex; align-items: flex-start; gap: 0.625rem; }
  .orw-box { display: flex; align-items: center; justify-content: center; width: 2.75rem; height: 2.75rem; padding: 3px; flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); border-bottom-width: 2px; background: var(--surface); }
  :global(.orw-img) { width: 100%; height: 100%; object-fit: contain; }
  .orw-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .orw-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.8125rem; }
  .orw-r { font-weight: 700; font-size: 0.6875rem; }
  .orw-acts { margin-left: auto; display: inline-flex; align-items: center; gap: 0.3rem; }
  .orw-desc { flex: 1; margin: 0; font-size: 0.75rem; line-height: 1.6; color: var(--ink-secondary); }
</style>
