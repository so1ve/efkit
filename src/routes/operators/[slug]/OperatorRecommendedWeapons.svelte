<script lang="ts">
  import { Check, Crosshair } from "@lucide/svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/atlas";
  import {
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { essenceFocusHref, weaponHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { BREAK_LABELS, rarityColorVar } from "#lib/utils/format";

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
    operatorId && rosterEntry?.owned ? (rosterEntry.weaponId ?? "") : "",
  );

  function equipForOperator(weaponId: string, weaponName: string, graduated: boolean) {
    if (!operatorId) return;
    const txId = rosterStore.equipWeapon(operatorId, weaponId, { graduated });
    toastWithUndo(
      `已为「${OPERATOR_META[operatorId].name}」装备「${weaponName}」`,
      txId,
      "success",
    );
  }
</script>

<section>
  <h2 class="ef-sec-title">{t.weapons}</h2>
  <div class="ef-grid-2--lg orw-weapons">
    {#each weapons as w (w.weaponId)}
      {const graduated = $derived(essenceGradSet.has(w.weaponId))}
      {const inList = $derived(essenceSelectedSet.has(w.weaponId))}
      {const isEquipped = $derived(Boolean(operatorId && equippedWeaponId === w.weaponId))}
      {const wProg = $derived(rosterStore.getWeaponProgress(w.weaponId))}
      <div class={["ef-panel orw-card", w.isSignature && "signature"]}>
        <div class="orw-top">
          <ItemIconBox
            picture={getWeaponPicture(w.weapon.icon)}
            name={w.weapon.name}
            rarity={w.weapon.rarity}
            size="lg"
            surface="raised"
          />
          <div class="orw-meta">
            <div class="orw-name-row">
              <a href={weaponHref(w.weaponId)} class="orw-name-link">
                <strong>{w.weapon.name}</strong>
              </a>
              <span class="orw-r tabular-nums" style:color={rarityColorVar(w.weapon.rarity)}>
                {w.weapon.rarity}★
              </span>
              <WeaponSourceBadge source={w.weapon.obtainSource} compact />
              {#if w.isPrimaryRecommended && !w.isSignature}
                <span class="ef-badge">首推</span>
              {/if}
              {#if wProg.owned}
                <span class="ef-badge tabular-nums">
                  {BREAK_LABELS[wProg.breakStage] ?? `突${wProg.breakStage}`} Lv.{wProg.level}
                </span>
              {:else}
                <span class="orw-unowned">未持有</span>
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
  h2 { margin-bottom: 0.625rem; }
  .orw-weapons { align-items: stretch; }
  .orw-card { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; min-width: 0; }
  .signature { border-color: color-mix(in srgb, var(--accent) 52%, var(--border)); }
  .orw-top { display: flex; align-items: flex-start; gap: 0.625rem; }
  .orw-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .orw-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.8125rem; }
  .orw-name-link { color: inherit; text-decoration: none; }
  .orw-name-link:hover { text-decoration: underline; text-underline-offset: 2px; }
  .orw-unowned { font-size: 0.65rem; color: var(--ink-muted); }
  .orw-r { font-weight: 700; font-size: 0.6875rem; }
  .orw-acts { margin-left: auto; display: inline-flex; align-items: center; gap: 0.3rem; }
  .orw-desc { flex: 1; margin: 0; font-size: 0.75rem; line-height: 1.6; color: var(--ink-secondary); }
</style>
