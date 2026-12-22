<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import {
    getEssenceCatalog,
    shortPrimName,
    termName,
    type EssenceWeapon,
  } from "#lib/domains/essence/catalog";
  import type { EssenceRouteStop } from "#lib/domains/essence/route";
  import { getItemPicture } from "#lib/utils/assets/items";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import EssenceTermPills from "./EssenceTermPills.svelte";

  let {
    weapon,
    stop,
    graduated,
    inEssenceList,
    compact = false,
    onToggleGraduated,
    onToggleInEssenceList,
  }: {
    weapon: EssenceWeapon;
    stop: EssenceRouteStop | null;
    graduated: boolean;
    inEssenceList: boolean;
    compact?: boolean;
    onToggleGraduated: () => void;
    onToggleInEssenceList: () => void;
  } = $props();

  const jointCount = $derived(stop?.plan.matchedTargets.length ?? 0);
  const essencePicture = $derived(getItemPicture(getEssenceCatalog().essenceIcon));
</script>

<div class={["web-bar", compact && "is-compact"]}>
  <div class="web-info">
    <span class="web-label">
      <EnhancedImg picture={essencePicture} alt="基质" class="web-icon" />
      {#if !compact}<span>专武基质</span>{/if}
    </span>
    <EssenceTermPills terms={weapon.terms} />
    {#if graduated && !compact}
      <span class="web-ok">已刷齐毕业基质</span>
    {:else if !graduated && stop}
      {#if compact}
        <span class="web-muted">
          ({stop.spot.shortName} {stop.plan.primThree.map(shortPrimName).join("/")}+锁{termName(stop.plan.lockTermId)})
        </span>
      {:else}
        <span class="ef-divider-slash">/</span>
        <span class="web-rec">
          刷 <strong>「{stop.spot.shortName}」</strong> 预刻写
          <strong>{stop.plan.primThree.map(shortPrimName).join("/")}</strong>
          + 锁
          <span class="web-lock">{termName(stop.plan.lockTermId)}</span>
        </span>
        {#if jointCount > 1}
          <span class="ef-badge ef-badge--ok tabular-nums">
            队列联刷 {jointCount} 把 {(stop.plan.hitProbPerDrop * 100).toFixed(1)}%
          </span>
        {/if}
      {/if}
    {/if}
  </div>

  <div class="web-actions">
    <button
      type="button"
      class={["ef-btn ef-btn--xs", graduated && "is-grad"]}
      title={graduated ? "点击恢复为待刷基质" : "标记该武器已刷出完美三词条基质（全局同步）"}
      onclick={onToggleGraduated}
    >
      <Check size={11} />
      <span>{graduated ? "珠子已毕业" : "珠子毕业"}</span>
    </button>
    <button
      type="button"
      class={["ef-btn ef-btn--xs", inEssenceList && "is-listed"]}
      title={inEssenceList ? "已在「基质联刷」清单中，点击移出" : "并入「基质联刷」清单"}
      onclick={onToggleInEssenceList}
    >
      {#if inEssenceList}
        <Check size={11} />
        <span>{compact ? "联刷中" : "已在联刷"}</span>
      {:else}
        <Plus size={11} />
        <span>{compact ? "刷珠子" : "并入联刷"}</span>
      {/if}
    </button>
  </div>
</div>

<style>
  .web-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
    padding: 0.375rem 0.625rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    font-size: 0.6875rem;
  }
  .web-bar.is-compact { padding: 0.32rem 0.5rem; }
  .web-info { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; min-width: 0; }
  .web-label { display: inline-flex; align-items: center; gap: 0.25rem; font-weight: 600; color: var(--ink-secondary); }
  :global(.web-icon) { width: 0.875rem; height: 0.875rem; object-fit: contain; }
  .web-ok { font-weight: 500; color: var(--ok); }
  .web-muted { color: var(--ink-muted); font-size: 0.65rem; }
  .web-rec { color: var(--ink-secondary); }
  .web-rec strong { color: var(--ink); }
  .web-lock {
    display: inline-block; margin-left: 2px; padding: 1px 4px; border-radius: 3px;
    background: var(--accent-bright); color: var(--accent-ink); font-size: 0.625rem; font-weight: 700;
  }
  .web-actions { display: flex; flex-shrink: 0; align-items: center; gap: 0.25rem; }
  .is-grad {
    border-color: color-mix(in srgb, var(--ok) 45%, transparent);
    background: var(--ok-bg); color: var(--ok);
  }
  .is-listed {
    border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600;
  }
</style>
