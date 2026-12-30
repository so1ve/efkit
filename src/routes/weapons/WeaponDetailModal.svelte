<script lang="ts">
  import { Check, ExternalLink, Minus, Plus, RotateCcw, Sparkles, X } from "@lucide/svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponRankEditor from "#lib/components/game/WeaponRankEditor.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import { getAtlasCatalog } from "#lib/domains/atlas";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { getBestSpotForSingleWeapon } from "#lib/domains/essence/route";
  import {
    ALL_OPERATOR_IDS,
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { getWeaponMeta, isSignatureWeapon } from "#lib/domains/weapons/catalog";
  import { operatorAtlasHref, operatorBuildHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { BREAK_LABELS, ELITE_LABELS, rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";

  let {
    weaponId,
    onClose,
  }: {
    weaponId: string | null;
    onClose: () => void;
  } = $props();

  const weapon = $derived(weaponId ? getWeaponMeta(weaponId) ?? null : null);
  const progress = $derived(weapon ? rosterStore.getWeaponProgress(weapon.id) : null);
  const isOwned = $derived(Boolean(progress?.owned));
  const atlasWpn = $derived(weapon ? getAtlasCatalog().weapons[weapon.id] : undefined);
  const essenceWpn = $derived(weapon ? getEssenceCatalog().weapons[weapon.id] : undefined);
  const bestStop = $derived(essenceWpn ? getBestSpotForSingleWeapon(essenceWpn.id) : null);
  const isGraduated = $derived(
    weapon ? essenceStore.graduatedWeaponIds.includes(weapon.id) : false,
  );
  const inEssenceList = $derived(
    weapon ? essenceStore.selectedWeaponIds.includes(weapon.id) : false,
  );
  const equippedSet = $derived(
    new Set(weapon ? (rosterStore.equippedByWeapon.get(weapon.id) ?? []) : []),
  );

  const compatibleOperators = $derived.by(() => {
    if (!weapon) return { owned: [] as OperatorId[], unownedRecommended: [] as OperatorId[] };
    const sigSet = new Set(weapon.signatureFor);
    const recSet = new Set(weapon.recommendedFor);
    const owned: OperatorId[] = [];
    const unownedRecommended: OperatorId[] = [];

    for (const opId of ALL_OPERATOR_IDS) {
      const meta = OPERATOR_META[opId];
      if (meta.weaponType !== weapon.weaponType) continue;
      const entry = rosterStore.roster[opId];
      if (entry?.owned) {
        owned.push(opId);
      } else if (sigSet.has(opId) || recSet.has(opId)) {
        unownedRecommended.push(opId);
      }
    }

    owned.sort((a, b) => {
      const aEq = equippedSet.has(a) ? 1 : 0;
      const bEq = equippedSet.has(b) ? 1 : 0;
      if (aEq !== bEq) return bEq - aEq;
      const aSig = sigSet.has(a) ? 1 : 0;
      const bSig = sigSet.has(b) ? 1 : 0;
      if (aSig !== bSig) return bSig - aSig;
      const aRec = recSet.has(a) ? 1 : 0;
      const bRec = recSet.has(b) ? 1 : 0;
      if (aRec !== bRec) return bRec - aRec;
      return OPERATOR_META[b].rarity - OPERATOR_META[a].rarity;
    });

    return { owned, unownedRecommended };
  });

  function handleRanksChange(ranks: [number, number, number]) {
    if (!weapon) return;
    rosterStore.setWeaponRanks(weapon.id, ranks);
  }

  function handleMaxWeapon() {
    if (!weapon) return;
    const txId = rosterStore.updateWeaponProgress(weapon.id, {
      owned: true,
      breakStage: 4,
      level: 90,
    });
    toastWithUndo(`已将「${weapon.name}」设为突4 Lv.90`, txId, "success");
  }

  function handleToggleEquip(opId: OperatorId) {
    if (!weapon) return;
    if (equippedSet.has(opId)) {
      rosterStore.unequipWeapon(opId);
    } else {
      rosterStore.equipWeapon(opId, weapon.id, { graduated: isGraduated });
    }
  }
</script>

{#if weapon && progress}
  <ResponsiveModal open={true} title={weapon.name} maxWidth="40rem" {onClose}>
    {#snippet titleExtra()}
      <ItemIconBox
        picture={getWeaponPicture(weapon.icon)}
        name={weapon.name}
        rarity={weapon.rarity}
        size="sm"
      />
      <span class="wdm-rarity tabular-nums" style:color={rarityColorVar(weapon.rarity)}>
        {weapon.rarity}★
      </span>
      <WeaponSourceBadge source={weapon.obtainSource} />
      <span class="ef-badge">{WEAPON_TYPE_LABEL[weapon.weaponType] ?? "武器"}</span>
      {#if atlasWpn?.atkAt90}
        <span class="ef-badge tabular-nums">Lv.90 攻 {atlasWpn.atkAt90}</span>
      {/if}
    {/snippet}

    {#snippet headerActions()}
      <button
        type="button"
        aria-pressed={isOwned}
        class={["ef-btn ef-btn--xs", isOwned && "ef-btn--dark"]}
        onclick={() => rosterStore.setWeaponOwned(weapon.id, !isOwned, { graduated: isGraduated })}
      >
        {#if isOwned}<Check size={11} /><span>已持有</span>{:else}<Plus size={11} /><span>未持有</span>{/if}
      </button>
    {/snippet}

    <div class="wdm-body">
      <section class="wdm-sec">
        <div class="wdm-sec-head">
          <h3 class="ef-sec-title">武器练度与基质</h3>
          {#if isOwned}
            <div class="wdm-head-acts">
              <button type="button" class="ef-btn ef-btn--xs" onclick={handleMaxWeapon}>
                <Sparkles size={11} color="var(--accent)" /><span>满级满破</span>
              </button>
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--ghost"
                onclick={() => rosterStore.setWeaponOwned(weapon.id, false)}
              >
                <RotateCcw size={11} /><span>取消持有</span>
              </button>
            </div>
          {/if}
        </div>

        {#if !isOwned}
          <div class="ef-empty wdm-unowned-box">
            <span>尚未持有 <strong>{weapon.name}</strong>，标记持有后可维护突破等级、潜能与基质，并直接分配给干员。</span>
            <button
              type="button"
              class="ef-btn ef-btn--sm ef-btn--primary"
              onclick={() => rosterStore.setWeaponOwned(weapon.id, true, { graduated: isGraduated })}
            >
              <Plus size={13} /><span>标记为已持有</span>
            </button>
          </div>
        {:else}
          <div class="wdm-prog-row">
            <div class="wdm-prog-main">
              <StageLevelControl
                title="突破与等级"
                stageLabels={BREAK_LABELS}
                stage={progress.breakStage}
                level={progress.level}
                ariaLabelPrefix="{weapon.name} 当前"
                onchange={(nextBreak, nextLv) =>
                  rosterStore.updateWeaponProgress(weapon.id, {
                    breakStage: nextBreak,
                    level: nextLv,
                  })}
              />
            </div>
            <div class="wdm-count-box">
              <span class="wdm-count-lbl">持有数量</span>
              <div class="wdm-count-ctrl tabular-nums">
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--icon"
                  disabled={progress.count <= 1}
                  aria-label="减少 {weapon.name} 持有数量"
                  onclick={() => rosterStore.setWeaponCount(weapon.id, progress.count - 1)}
                >
                  <Minus size={11} />
                </button>
                <span>×{progress.count}</span>
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--icon"
                  disabled={progress.count >= 99}
                  aria-label="增加 {weapon.name} 持有数量"
                  onclick={() => rosterStore.setWeaponCount(weapon.id, progress.count + 1)}
                >
                  <Plus size={11} />
                </button>
              </div>
            </div>
          </div>

          <WeaponRankEditor
            weaponId={weapon.id}
            weaponRanks={progress.ranks}
            showHeader={false}
            onChangeRanks={handleRanksChange}
          />
        {/if}

        {#if essenceWpn}
          <WeaponEssenceBar
            weapon={essenceWpn}
            stop={bestStop}
            graduated={isGraduated}
            {inEssenceList}
            onToggleGraduated={() => essenceStore.toggleGraduated(weapon.id)}
            onToggleInEssenceList={() => essenceStore.toggleSelected(weapon.id)}
          />
        {/if}
      </section>

      <section class="wdm-sec wdm-sep">
        <div class="wdm-sec-head">
          <h3 class="ef-sec-title">装备干员</h3>
          <span class="wdm-hint">已持有适配干员 {compatibleOperators.owned.length} 名</span>
        </div>

        {#if compatibleOperators.owned.length === 0}
          <div class="wdm-muted-box">名册中暂无已持有的「{WEAPON_TYPE_LABEL[weapon.weaponType] ?? "该类型"}」干员。</div>
        {:else}
          <div class="wdm-op-grid">
            {#each compatibleOperators.owned as opId (opId)}
              {const opMeta = $derived(OPERATOR_META[opId])}
              {const opEntry = $derived(rosterStore.roster[opId])}
              {const isEquipped = $derived(equippedSet.has(opId))}
              {const isSig = $derived(weapon.signatureFor.includes(opId))}
              {const isRec = $derived(weapon.recommendedFor.includes(opId))}
              <div class={["ef-subcard wdm-op-row", isEquipped && "is-cur"]}>
                <a href={operatorBuildHref(opId)} class="wdm-op-link" title="前往 {opMeta.name} 练度配置">
                  <OperatorAvatar name={opId} size="sm" />
                  <div class="wdm-op-meta">
                    <div class="wdm-op-top">
                      <strong class="ef-trunc">{opMeta.name}</strong>
                      {#if isSig && isSignatureWeapon(weapon.obtainSource)}
                        <span class="ef-badge ef-badge--accent">专武</span>
                      {:else if isSig}
                        <span class="ef-badge ef-badge--accent">首推</span>
                      {:else if isRec}
                        <span class="ef-badge">推荐</span>
                      {/if}
                    </div>
                    <span class="wdm-op-sub tabular-nums">
                      {ELITE_LABELS[opEntry.elite] ?? `E${opEntry.elite}`} Lv.{opEntry.level}
                    </span>
                  </div>
                </a>
                <button
                  type="button"
                  aria-pressed={isEquipped}
                  class={["ef-btn ef-btn--xs", isEquipped && "ef-btn--accent"]}
                  onclick={() => handleToggleEquip(opId)}
                >
                  {#if isEquipped}
                    <X size={11} /><span>卸下</span>
                  {:else}
                    <Check size={11} /><span>装备</span>
                  {/if}
                </button>
              </div>
            {/each}
          </div>
        {/if}

        {#if compatibleOperators.unownedRecommended.length > 0}
          <div class="wdm-rec-unowned">
            <span class="wdm-hint">未持有适配推荐：</span>
            {#each compatibleOperators.unownedRecommended as opId (opId)}
              <a href={operatorAtlasHref(opId)} class="ef-chip-link">
                <OperatorAvatar name={opId} size="xs" />
                <span>{OPERATOR_META[opId].name}</span>
                <ExternalLink size={10} />
              </a>
            {/each}
          </div>
        {/if}
      </section>

      {#if atlasWpn && atlasWpn.skillsAtBase.length > 0}
        <section class="wdm-sec wdm-sep">
          <div class="wdm-sec-head">
            <h3 class="ef-sec-title">武器技能</h3>
            <span class="wdm-hint">{weapon.enName}</span>
          </div>
          <div class="ef-list">
            {#each atlasWpn.skillsAtBase as sk (sk.name)}
              <div class="wdm-skill-item">
                <strong class="wdm-skill-name">{sk.name}</strong>
                <p class="wdm-skill-desc">{sk.desc}</p>
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>
  </ResponsiveModal>
{/if}

<style>
  .wdm-rarity { font-size: 0.72rem; font-weight: 700; flex-shrink: 0; }
  .wdm-body { display: flex; flex-direction: column; gap: 0.875rem; }
  .wdm-sec { display: flex; flex-direction: column; gap: 0.625rem; }
  .wdm-sep { padding-top: 0.75rem; border-top: 1px solid var(--border-subtle); }
  .wdm-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .wdm-head-acts { display: flex; align-items: center; gap: 0.35rem; }
  .wdm-prog-row {
    display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: 0.625rem;
  }
  .wdm-prog-main { flex: 1 1 16rem; min-width: 0; }
  .wdm-count-box { display: flex; flex-direction: column; gap: 0.3rem; flex-shrink: 0; }
  .wdm-count-lbl { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .wdm-count-ctrl {
    display: inline-flex; align-items: center; gap: 0.25rem; height: 2rem;
    padding: 0 0.35rem; border-radius: var(--radius-sm);
    border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .wdm-count-ctrl span { min-width: 1.75rem; text-align: center; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .wdm-hint { font-size: 0.6875rem; color: var(--ink-muted); }
  .wdm-unowned-box { padding: 1rem; gap: 0.625rem; font-size: 0.75rem; }
  .wdm-muted-box { font-size: 0.75rem; color: var(--ink-muted); }
  .wdm-op-grid {
    display: grid;
    grid-template-columns: repeat(1, minmax(0, 1fr));
    gap: 0.4rem;
  }
  @media (min-width: 640px) {
    .wdm-op-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .wdm-op-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.4rem 0.5rem;
  }
  .wdm-op-link {
    display: flex; align-items: center; gap: 0.45rem; min-width: 0; flex: 1;
    color: inherit; text-decoration: none;
  }
  .wdm-op-link:hover strong { text-decoration: underline; text-underline-offset: 2px; }
  .wdm-op-meta { display: flex; flex-direction: column; gap: 1px; min-width: 0; }
  .wdm-op-top { display: flex; align-items: center; gap: 0.25rem; font-size: 0.75rem; }
  .wdm-op-sub { font-size: 0.65rem; color: var(--ink-muted); }
  .wdm-rec-unowned {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem;
    padding-top: 0.25rem;
  }
  .wdm-skill-item { padding: 0.55rem 0.75rem; display: flex; flex-direction: column; gap: 0.2rem; }
  .wdm-skill-name { font-size: 0.78rem; color: var(--ink); }
  .wdm-skill-desc { margin: 0; font-size: 0.75rem; line-height: 1.55; color: var(--ink-secondary); }
</style>
