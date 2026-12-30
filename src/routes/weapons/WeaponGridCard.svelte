<script lang="ts">
  import { ArrowUpRight, Check, ChevronRight, Crosshair, Plus } from "@lucide/svelte";
  import EssenceTermPills from "#lib/components/game/EssenceTermPills.svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import PotentialSelect from "#lib/components/game/PotentialSelect.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import { getAtlasCatalog } from "#lib/domains/atlas";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    decomposeWeaponRanks,
    formatPotentialLabel,
    weaponRanksForPotential,
  } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { isSignatureWeapon, type WeaponMeta } from "#lib/domains/weapons/catalog";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { BREAK_LABELS, rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";

  let {
    weapon,
    equippedBy,
    batchMode = false,
    onOpenDetail,
  }: {
    weapon: WeaponMeta;
    equippedBy: readonly OperatorId[];
    batchMode?: boolean;
    onOpenDetail: (weaponId: string) => void;
  } = $props();

  const progress = $derived(rosterStore.getWeaponProgress(weapon.id));
  const isOwned = $derived(progress.owned);
  const skillCount = $derived(weaponSkillCountFor(weapon.id));
  const rankInfo = $derived(decomposeWeaponRanks(progress.ranks, skillCount));
  const atlasWpn = $derived(getAtlasCatalog().weapons[weapon.id]);
  const essenceWpn = $derived(getEssenceCatalog().weapons[weapon.id]);
  const isGraduated = $derived(essenceStore.graduatedWeaponIds.includes(weapon.id));
  const inEssenceList = $derived(essenceStore.selectedWeaponIds.includes(weapon.id));
  const pic = $derived(getWeaponPicture(weapon.icon));

  const essenceLabel = $derived.by(() => {
    if (isGraduated || rankInfo.essencePreset === "flawless") return "无瑕";
    if (rankInfo.essencePreset === "transitional") return "过渡";
    if (rankInfo.essencePreset === "custom") return "自定";
    return "未配基质";
  });

  function handlePotentialChange(pot: number) {
    const nextRanks = weaponRanksForPotential(pot, progress.ranks, skillCount);
    rosterStore.setWeaponRanks(weapon.id, nextRanks);
  }
</script>

{#if !batchMode}
  <div
    data-tour="weapons-card"
    class={["ef-panel wgc-card", !isOwned && "is-unowned"]}
  >
    <button
      type="button"
      class="wgc-main-btn"
      aria-label="查看并配置武器 {weapon.name}"
      onclick={() => onOpenDetail(weapon.id)}
    >
      <div class="wgc-top">
        <div class="wgc-icon-wrap">
          <ItemIconBox picture={pic} name={weapon.name} rarity={weapon.rarity} size="lg" />
          {#if isOwned}
            <span class="wgc-owned-dot" title="已持有" aria-hidden="true"></span>
            <span class="sr-only">已持有</span>
          {/if}
        </div>

        <div class="wgc-id">
          <div class="wgc-name-row">
            <span class="wgc-name ef-trunc">{weapon.name}</span>
            <span class="wgc-rarity tabular-nums" style:color={rarityColorVar(weapon.rarity)}>
              {weapon.rarity}★
            </span>
            <WeaponSourceBadge source={weapon.obtainSource} compact />
            <ChevronRight size={14} class="wgc-arrow" />
          </div>

          <div class="wgc-meta-row tabular-nums">
            <span class="wgc-nowrap">{WEAPON_TYPE_LABEL[weapon.weaponType] ?? "武器"}</span>
            {#if atlasWpn?.atkAt90}
              <span class="ef-divider-slash">/</span>
              <span class="wgc-nowrap">攻 {atlasWpn.atkAt90}</span>
            {/if}
            {#if weapon.signatureFor.length > 0}
              <span class="ef-divider-slash">/</span>
              <span class="ef-trunc">
                {#if isSignatureWeapon(weapon.obtainSource)}
                  {weapon.signatureFor.map((id) => OPERATOR_META[id].name).join("、")}专武
                {:else}
                  首推 {weapon.signatureFor.map((id) => OPERATOR_META[id].name).join("、")}
                {/if}
              </span>
            {/if}
          </div>

          {#if essenceWpn}
            <div class="wgc-terms">
              <EssenceTermPills terms={essenceWpn.terms} />
            </div>
          {/if}
        </div>
      </div>
    </button>

    <div class="wgc-foot tabular-nums">
      {#if isOwned}
        <span class="ef-badge wgc-lv-pill">
          {BREAK_LABELS[progress.breakStage] ?? `突${progress.breakStage}`} Lv.{progress.level}
        </span>
        {#if progress.count > 1}
          <span class="ef-badge tabular-nums" title="持有 {progress.count} 把">×{progress.count}</span>
        {/if}
        {#if rankInfo.potential > 0}
          <span class="ef-badge ef-badge--accent">{formatPotentialLabel(rankInfo.potential)}</span>
        {/if}
        {#if essenceWpn}
          <span class={["ef-badge", isGraduated ? "ef-badge--ok" : inEssenceList && "ef-badge--accent"]}>
            {isGraduated ? "基质毕业" : inEssenceList ? "联刷中" : essenceLabel}
          </span>
        {/if}
        <span class="wgc-owners">
          {#if equippedBy.length > 0}
            {#each equippedBy.slice(0, 2) as opId (opId)}
              <span class="wgc-owner-pill" title="{OPERATOR_META[opId].name} 正在装备">
                <OperatorAvatar name={opId} size="xs" />
                <span class="ef-trunc">{OPERATOR_META[opId].name}</span>
              </span>
            {/each}
            {#if equippedBy.length > 2}
              <span class="wgc-muted">+{equippedBy.length - 2}</span>
            {/if}
          {:else}
            <span class="wgc-muted">闲置</span>
          {/if}
        </span>
      {:else}
        <span class="wgc-muted">未持有</span>
        {#if essenceWpn && isGraduated}
          <span class="ef-badge ef-badge--ok">基质已备</span>
        {/if}
        <button
          type="button"
          class="ef-btn ef-btn--xs wgc-quick-own"
          onclick={() => rosterStore.setWeaponOwned(weapon.id, true, { graduated: isGraduated })}
        >
          <Plus size={11} /><span>持有</span>
        </button>
      {/if}
    </div>
  </div>
{:else}
  <article
    data-tour="weapons-card"
    class={["ef-panel wgc-batch", !isOwned && "is-unowned"]}
  >
    <div class="wgc-batch-head">
      <button
        type="button"
        class="wgc-batch-id"
        onclick={() => onOpenDetail(weapon.id)}
      >
        <ItemIconBox picture={pic} name={weapon.name} rarity={weapon.rarity} size="md" />
        <div class="wgc-id">
          <div class="wgc-name-row">
            <span class="wgc-name ef-trunc">{weapon.name}</span>
            <span class="wgc-rarity tabular-nums" style:color={rarityColorVar(weapon.rarity)}>
              {weapon.rarity}★
            </span>
            <WeaponSourceBadge source={weapon.obtainSource} compact />
          </div>
          <span class="wgc-meta-row">
            <span class="wgc-nowrap">{WEAPON_TYPE_LABEL[weapon.weaponType] ?? "武器"}</span>
            {#if equippedBy.length > 0}
              <span class="ef-divider-slash">/</span>
              <span class="ef-trunc">
                装备：{equippedBy.map((id) => OPERATOR_META[id].name).join("、")}
              </span>
            {/if}
          </span>
        </div>
      </button>

      <div class="wgc-batch-btns">
        {#if essenceWpn}
          <button
            type="button"
            aria-pressed={isGraduated}
            class={["ef-btn ef-btn--xs", isGraduated && "ef-btn--ok"]}
            onclick={() => essenceStore.toggleGraduated(weapon.id)}
          >
            <Check size={11} /><span>{isGraduated ? "已毕业" : "基质"}</span>
          </button>
          {#if !isGraduated}
            <button
              type="button"
              aria-pressed={inEssenceList}
              class={["ef-btn ef-btn--xs", inEssenceList && "ef-btn--accent"]}
              onclick={() => essenceStore.toggleSelected(weapon.id)}
            >
              <Crosshair size={11} /><span>{inEssenceList ? "联刷中" : "联刷"}</span>
            </button>
          {/if}
        {/if}
        <button
          type="button"
          aria-pressed={isOwned}
          class={["ef-btn ef-btn--xs", isOwned && "ef-btn--dark"]}
          onclick={() => rosterStore.setWeaponOwned(weapon.id, !isOwned, { graduated: isGraduated })}
        >
          {#if isOwned}<Check size={11} /><span>已持有</span>{:else}<Plus size={11} /><span>未持有</span>{/if}
        </button>
      </div>
    </div>

    {#if isOwned}
      <div class="wgc-batch-body">
        <div class="wgc-batch-controls">
          <StageLevelControl
            stageLabels={BREAK_LABELS}
            stage={progress.breakStage}
            level={progress.level}
            showMilestones={false}
            inline
            ariaLabelPrefix="{weapon.name} 当前"
            onchange={(nextBreak, nextLv) =>
              rosterStore.updateWeaponProgress(weapon.id, {
                breakStage: nextBreak,
                level: nextLv,
              })}
          />
          <PotentialSelect
            value={rankInfo.potential}
            ariaLabel="{weapon.name} 潜能"
            surface="subtle"
            compact
            highlighted={rankInfo.potential > 0}
            onchange={handlePotentialChange}
          />
        </div>
        <div class="wgc-batch-foot">
          {#if essenceWpn}
            <EssenceTermPills terms={essenceWpn.terms} />
          {:else}
            <span class="wgc-muted">无基质槽</span>
          {/if}
          <button type="button" class="wgc-deep-link" onclick={() => onOpenDetail(weapon.id)}>
            <span>装备与词条</span>
            <ArrowUpRight size={12} />
          </button>
        </div>
      </div>
    {/if}
  </article>
{/if}

<style>
  .wgc-card {
    display: flex; flex-direction: column; justify-content: space-between; gap: 0.625rem;
    padding: 0.75rem;
    transition: border-color var(--motion-fast) ease, transform var(--motion-fast) ease, box-shadow var(--motion-fast) ease;
  }
  .wgc-card:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-xs);
    transform: translateY(-1px);
  }
  .wgc-card:hover :global(.wgc-arrow) { transform: translateX(2px); color: var(--ink); }
  @media (prefers-reduced-motion: reduce) {
    .wgc-card:hover,
    .wgc-card:hover :global(.wgc-arrow) { transform: none; }
  }
  .wgc-card.is-unowned, .wgc-batch.is-unowned {
    border-color: var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    opacity: 0.76;
  }
  .wgc-card.is-unowned:hover { opacity: 0.98; }

  .wgc-main-btn {
    display: block; width: 100%; padding: 0; border: 0; background: transparent;
    text-align: left; color: inherit; cursor: pointer;
  }
  .wgc-top { display: flex; align-items: flex-start; gap: 0.625rem; min-width: 0; }
  .wgc-icon-wrap { position: relative; flex-shrink: 0; }
  .wgc-owned-dot {
    position: absolute; top: 3px; right: 3px; width: 7px; height: 7px;
    border-radius: 999px; background: var(--ok); box-shadow: 0 0 0 1.5px var(--surface);
  }
  .wgc-id { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 0.25rem; }
  .wgc-name-row { display: flex; align-items: center; gap: 0.3rem; min-width: 0; }
  .wgc-name { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .wgc-rarity { font-size: 0.72rem; font-weight: 700; flex-shrink: 0; }
  :global(.wgc-arrow) {
    margin-left: auto; color: var(--ink-muted); flex-shrink: 0;
    transition: transform var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .wgc-meta-row {
    display: flex; align-items: center; gap: 0.25rem;
    font-size: 0.6875rem; color: var(--ink-muted); min-width: 0;
  }
  .wgc-nowrap { white-space: nowrap; flex-shrink: 0; }
  .wgc-terms { margin-top: 0.1rem; }

  .wgc-foot {
    display: flex; align-items: center; flex-wrap: wrap; gap: 0.3rem;
    padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);
    font-size: 0.6875rem; color: var(--ink-secondary); min-width: 0;
  }
  .wgc-lv-pill { color: var(--ink); font-weight: 700; flex-shrink: 0; }
  .wgc-owners {
    margin-left: auto; display: inline-flex; align-items: center; gap: 0.25rem; min-width: 0;
  }
  .wgc-owner-pill {
    display: inline-flex; align-items: center; gap: 0.2rem; max-width: 5.5rem;
    font-size: 0.65rem; font-weight: 600; color: var(--ink-secondary);
  }
  .wgc-muted { color: var(--ink-muted); font-size: 0.6875rem; }
  .wgc-quick-own { margin-left: auto; }

  .wgc-batch { display: flex; flex-direction: column; gap: 0.625rem; padding: 0.75rem; }
  .wgc-batch-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem 0.5rem; }
  .wgc-batch-id {
    display: flex; align-items: center; gap: 0.55rem; min-width: 10.5rem; flex: 1 1 10.5rem;
    padding: 0; border: 0; background: transparent; text-align: left; cursor: pointer;
  }
  .wgc-batch-id:hover .wgc-name { text-decoration: underline; text-underline-offset: 2px; }
  .wgc-batch-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .wgc-batch-body {
    display: flex; flex-direction: column; gap: 0.45rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .wgc-batch-controls {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem;
  }
  .wgc-batch-foot { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.6875rem; }
  .wgc-deep-link {
    display: inline-flex; align-items: center; gap: 0.15rem; flex-shrink: 0;
    padding: 0; border: 0; background: transparent; cursor: pointer;
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .wgc-deep-link:hover { color: var(--ink); text-decoration: underline; text-underline-offset: 2px; }
</style>
