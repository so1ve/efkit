<script lang="ts">
  import {
    BookOpen,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Lock,
  } from "@lucide/svelte";
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import type { SlotCapabilityReport } from "#lib/domains/combat/api.gen";
  import { formatBuildRegionBadge } from "#lib/i18n/combat-core";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref } from "#lib/routes";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import type { CombatSquadSlotDragPayload } from "../context";

  let {
    slotIndex,
    operatorId,
    capabilityReport,
    slot0CdReduceSec = 0,
    isMainControl,
    isMainPinned,
    showUnownedBadge = false,
    canDragSlot = false,
    onMoveSlot,
    onTogglePinMainControl,
    onFindSubstitute,
    onCollapseMobile,
  }: {
    slotIndex: number;
    operatorId: OperatorId;
    capabilityReport?: SlotCapabilityReport;
    slot0CdReduceSec?: number;
    isMainControl: boolean;
    isMainPinned: boolean;
    showUnownedBadge?: boolean;
    canDragSlot?: boolean;
    onMoveSlot: (delta: -1 | 1) => void;
    onTogglePinMainControl: () => void;
    onFindSubstitute?: () => void;
    onCollapseMobile?: () => void;
  } = $props();

  const operatorMeta = $derived(OPERATOR_META[operatorId]);
  const operatorLabel = $derived(operatorMeta.name);
  const portraitSrc = $derived(getOperatorPicture(operatorMeta.portrait)?.img.src);
</script>

<div
  class={["sch-row", canDragSlot && "is-draggable"]}
  {@attach efDraggable<CombatSquadSlotDragPayload>({
    disabled: !canDragSlot,
    touchActivation: "horizontal",
    payload: () => ({
      channel: "combat-squad-slot",
      fromIndex: slotIndex,
      operatorId,
    }),
    ghost: {
      kind: "pill",
      badge: `0${slotIndex + 1}`,
      label: operatorLabel,
      iconUrl: portraitSrc,
      tone: isMainControl ? "accent" : "dark",
    },
  })}
>
  <div class="sch-left">
    {#if canDragSlot}
      <DragGrip title="拖动与其他站位干员互换" />
    {/if}
    <span class={["ef-badge font-display-num sch-slot", slotIndex === 0 && "ef-badge--dark"]}>
      0{slotIndex + 1}
    </span>

    <div class="sch-move-btns" data-no-drag="true">
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon sch-mv" disabled={slotIndex === 0} aria-label="将 {operatorLabel} 左移站位" onclick={() => onMoveSlot(-1)}>
        <ChevronLeft size={12} />
      </button>
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon sch-mv" disabled={slotIndex === 3} aria-label="将 {operatorLabel} 右移站位" onclick={() => onMoveSlot(1)}>
        <ChevronRight size={12} />
      </button>
    </div>

    {#if slotIndex === 0 && slot0CdReduceSec > 0}
      <span class="ef-badge sch-cd-tag tabular-nums" title="队内首号位冷却缩减加成">
        CD -{Number(slot0CdReduceSec.toFixed(1))}s
      </span>
    {/if}
    {#if capabilityReport?.buildRegionBadge}
      <span class="ef-badge ef-trunc sch-badge">{formatBuildRegionBadge(capabilityReport.buildRegionBadge)}</span>
    {/if}
    {#if showUnownedBadge}
      {#if onFindSubstitute}
        <button
          type="button"
          data-no-drag="true"
          class="ef-badge ef-badge--warn sch-unowned-btn"
          title="干员名册中未标记持有，点击从已有干员中查找最佳平替"
          onclick={onFindSubstitute}
        >
          未持有 / 找平替
        </button>
      {:else}
        <span class="ef-badge ef-badge--warn sch-unowned" title="干员名册中未标记为已持有，当前按 0+1 基准计算">
          未持有
        </span>
      {/if}
    {/if}
  </div>

  <div class="sch-right" data-no-drag="true">
    <a
      href={operatorAtlasHref(operatorId)}
      class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon sch-atlas"
      title="查看 {operatorLabel} 技能与天赋详情"
      aria-label="查看 {operatorLabel} 技能与天赋详情"
    >
      <BookOpen size={12} />
    </a>

    <button
      type="button"
      class={[
        "sch-mc-pill",
        isMainControl && (isMainPinned ? "ef-state--locked is-pinned" : "is-auto-main"),
      ]}
      aria-pressed={isMainPinned}
      title={isMainPinned ? "已锁定驻场主控，点击解锁恢复自动选择" : isMainControl ? "自动选为主控，点击锁定为驻场主控" : "点击锁定为驻场主控"}
      onclick={onTogglePinMainControl}
    >
      {#if isMainControl && isMainPinned}
        <Lock size={10} />
      {:else if isMainControl}
        <span class="sch-mc-dot" aria-hidden="true"></span>
      {/if}
      <span>{isMainControl ? (isMainPinned ? "锁主控" : "主控") : "设为主控"}</span>
    </button>

    {#if onCollapseMobile}
      <button type="button" class="ef-btn ef-btn--xs sch-mob-col" aria-label="收起干员配装卡片" onclick={onCollapseMobile}>
        <ChevronUp size={12} />收起
      </button>
    {/if}
  </div>
</div>

<style>
  .sch-row { display: flex; min-height: 1.5rem; align-items: center; justify-content: space-between; gap: 0.35rem; }
  .sch-row.is-draggable { cursor: grab; user-select: none; -webkit-user-select: none; }
  .sch-row.is-draggable:active { cursor: grabbing; }
  .sch-left, .sch-right { display: flex; align-items: center; gap: 0.25rem; min-width: 0; }
  .sch-slot { user-select: none; font-size: 0.6875rem; font-weight: 700; padding: 0.1rem 0.35rem; }
  .sch-move-btns { display: inline-flex; opacity: 0.72; }
  .sch-move-btns:hover { opacity: 1; }
  .sch-mv { width: 1.25rem; height: 1.35rem; }
  .sch-atlas { width: 1.35rem; height: 1.35rem; }
  .sch-cd-tag {
    flex-shrink: 0;
    border-color: color-mix(in srgb, var(--accent) 36%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 42%, var(--surface-subtle));
    color: var(--ink);
  }
  .sch-badge { display: inline-block; max-width: 100%; }
  .sch-unowned { font-weight: 600; }
  .sch-unowned-btn {
    cursor: pointer;
    flex-shrink: 0;
    font-weight: 600;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .sch-unowned-btn:hover {
    border-color: var(--warn);
    background: color-mix(in srgb, var(--warn) 18%, var(--surface));
  }
  .sch-mc-pill {
    display: inline-flex; height: 1.45rem; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-width: 1px; border-radius: var(--radius-xs);
    padding: 0 0.4rem; font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); white-space: nowrap;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .sch-mc-pill:not(.ef-state--locked):not(.is-auto-main) {
    border-style: solid;
    border-color: transparent;
    background: transparent;
  }
  .sch-mc-pill:hover:not(.ef-state--locked):not(.is-auto-main) {
    border-color: var(--border);
    background: var(--surface-subtle);
    color: var(--ink);
  }
  .sch-mc-pill.is-auto-main {
    border-style: solid;
    border-color: var(--border-strong);
    background: var(--surface-subtle);
    font-weight: 700;
    color: var(--ink);
  }
  .sch-mc-pill.is-auto-main:hover {
    border-color: color-mix(in srgb, var(--accent) 60%, var(--border-strong));
    background: var(--surface-raised);
  }
  .sch-mc-pill.is-pinned { font-weight: 700; color: var(--ink); }
  .sch-mc-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--auto);
    flex-shrink: 0;
  }
  .sch-mob-col { background: var(--surface-subtle); }
  @media (min-width: 640px) { .sch-mob-col { display: none; } }
</style>
