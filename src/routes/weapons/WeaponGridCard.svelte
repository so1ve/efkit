<script lang="ts">
  import {
    Check,
    Crosshair,
    Minus,
    Plus,
    SlidersHorizontal,
    Swords,
  } from "@lucide/svelte";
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
    inActiveSquad = false,
    onOpenDetail,
  }: {
    weapon: WeaponMeta;
    equippedBy: readonly OperatorId[];
    batchMode?: boolean;
    inActiveSquad?: boolean;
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

<article
  data-tour="weapons-card"
  class={["ef-panel wgc-card", !isOwned && "is-unowned", inActiveSquad && "is-in-squad"]}
>
  <div class="wgc-top">
    <button
      type="button"
      class="wgc-main-btn"
      aria-label="查看并配置武器 {weapon.name}"
      onclick={() => onOpenDetail(weapon.id)}
    >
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
    </button>

    <button
      type="button"
      aria-pressed={isOwned}
      aria-label={isOwned ? `取消持有 ${weapon.name}` : `标记持有 ${weapon.name}`}
      class={["ef-btn ef-btn--xs wgc-own-btn", isOwned && "ef-btn--dark"]}
      onclick={() => rosterStore.setWeaponOwned(weapon.id, !isOwned, { graduated: isGraduated })}
    >
      {#if isOwned}<Check size={11} /><span>已持有</span>{:else}<Plus size={11} /><span>持有</span>{/if}
    </button>
  </div>

  {#if isOwned}
    <div class="wgc-status tabular-nums">
      <span class="ef-badge wgc-lv-pill">
        {BREAK_LABELS[progress.breakStage] ?? `突${progress.breakStage}`} Lv.{progress.level}
      </span>
      {#if progress.count > 1}
        <span class="ef-badge" title="持有 {progress.count} 把">×{progress.count}</span>
      {/if}
      {#if rankInfo.potential > 0}
        <span class="ef-badge ef-badge--accent">{formatPotentialLabel(rankInfo.potential)}</span>
      {/if}
      {#if inActiveSquad}
        <span class="ef-badge ef-badge--auto"><Swords size={9} />排轴中</span>
      {/if}
      {#if essenceWpn}
        <span class={["ef-badge", isGraduated ? "ef-badge--ok" : inEssenceList && "ef-badge--accent"]}>
          {isGraduated ? "基质毕业" : inEssenceList ? "待刷基质" : essenceLabel}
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
    </div>
  {/if}

  {#if batchMode && isOwned}
    <div class="wgc-batch-row">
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

      <div class="wgc-batch-count tabular-nums">
        <span class="wgc-count-lbl">把数</span>
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--icon"
          disabled={progress.count <= 1}
          aria-label="减少 {weapon.name} 持有数量"
          onclick={() => rosterStore.setWeaponCount(weapon.id, progress.count - 1)}
        >
          <Minus size={10} />
        </button>
        <span class="wgc-count-val">×{progress.count}</span>
        <button
          type="button"
          class="ef-btn ef-btn--xs ef-btn--icon"
          disabled={progress.count >= 99}
          aria-label="增加 {weapon.name} 持有数量"
          onclick={() => rosterStore.setWeaponCount(weapon.id, progress.count + 1)}
        >
          <Plus size={10} />
        </button>
      </div>
    </div>
  {/if}

  <div class="wgc-foot">
    <div class="wgc-foot-l">
      {#if essenceWpn}
        <button
          type="button"
          aria-pressed={isGraduated}
          class={["ef-btn ef-btn--xs", isGraduated ? "ef-btn--ok" : "ef-btn--ghost wgc-ghost-act"]}
          onclick={() => essenceStore.toggleGraduated(weapon.id)}
        >
          <Check size={11} /><span>{isGraduated ? "基质毕业" : "标毕业"}</span>
        </button>
        {#if !isGraduated}
          <button
            type="button"
            aria-pressed={inEssenceList}
            class={["ef-btn ef-btn--xs", inEssenceList ? "ef-btn--accent" : "ef-btn--ghost wgc-ghost-act"]}
            onclick={() => essenceStore.toggleSelected(weapon.id)}
          >
            <Crosshair size={11} /><span>{inEssenceList ? "待刷中" : "刷基质"}</span>
          </button>
        {/if}
      {:else}
        <span class="wgc-muted">无基质槽</span>
      {/if}
    </div>

    <button
      type="button"
      class="ef-btn ef-btn--xs ef-btn--ghost wgc-ghost-act"
      onclick={() => onOpenDetail(weapon.id)}
    >
      <SlidersHorizontal size={11} /><span>配置与装备</span>
    </button>
  </div>
</article>

<style>
  .wgc-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.675rem 0.75rem 0.5rem;
    transition: border-color var(--motion-fast) ease, box-shadow var(--motion-fast) ease;
  }
  .wgc-card:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-xs);
  }
  .wgc-card.is-in-squad {
    border-color: color-mix(in srgb, var(--auto) 38%, var(--border));
  }
  .wgc-card.is-unowned {
    border-color: var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    opacity: 0.76;
  }
  .wgc-card.is-unowned:hover { opacity: 0.98; }

  .wgc-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.45rem;
    min-width: 0;
  }
  .wgc-main-btn {
    display: flex;
    align-items: flex-start;
    gap: 0.55rem;
    min-width: 0;
    flex: 1;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }
  .wgc-main-btn:hover .wgc-name {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .wgc-icon-wrap { position: relative; flex-shrink: 0; }
  .wgc-owned-dot {
    position: absolute; top: 3px; right: 3px; width: 7px; height: 7px;
    border-radius: 999px; background: var(--ok); box-shadow: 0 0 0 1.5px var(--surface);
  }
  .wgc-id { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 0.2rem; }
  .wgc-name-row { display: flex; align-items: center; gap: 0.25rem; min-width: 0; }
  .wgc-name { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .wgc-rarity { font-size: 0.72rem; font-weight: 700; flex-shrink: 0; }
  .wgc-meta-row {
    display: flex; align-items: center; gap: 0.2rem;
    font-size: 0.6875rem; color: var(--ink-muted); min-width: 0;
  }
  .wgc-nowrap { white-space: nowrap; flex-shrink: 0; }
  .wgc-terms { margin-top: 0.05rem; }
  .wgc-own-btn { flex-shrink: 0; }

  .wgc-status {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.25rem 0.3rem;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
    min-width: 0;
  }
  .wgc-lv-pill { color: var(--ink); font-weight: 700; flex-shrink: 0; }
  .wgc-owners {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    min-width: 0;
  }
  .wgc-owner-pill {
    display: inline-flex; align-items: center; gap: 0.2rem; max-width: 5.5rem;
    font-size: 0.65rem; font-weight: 600; color: var(--ink-secondary);
  }
  .wgc-muted { color: var(--ink-muted); font-size: 0.6875rem; }

  .wgc-batch-row {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding-top: 0.45rem;
    border-top: 1px solid var(--border-subtle);
  }
  .wgc-batch-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.35rem;
  }
  .wgc-batch-count {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .wgc-count-lbl { color: var(--ink-muted); margin-right: 0.1rem; }
  .wgc-count-val { min-width: 1.5rem; text-align: center; font-weight: 700; color: var(--ink); }

  .wgc-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.35rem;
    margin-top: auto;
    padding-top: 0.4rem;
    border-top: 1px solid var(--border-subtle);
  }
  .wgc-foot-l {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
  }
  .wgc-ghost-act {
    color: var(--ink-secondary);
    padding: 0 0.35rem;
  }
</style>
