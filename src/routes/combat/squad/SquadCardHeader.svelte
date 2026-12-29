<script lang="ts">
  import {
    BookOpen,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Lock,
    Unlock,
  } from "@lucide/svelte";
  import type { SlotRoleReport } from "#lib/domains/combat/api.gen";
  import { ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref } from "#lib/routes";

  let {
    slotIndex,
    operatorId,
    roleReport,
    slot0CdReduceSec = 0,
    isMainControl,
    isMainPinned,
    showUnownedBadge = false,
    onMoveSlot,
    onTogglePinMainControl,
    onCollapseMobile,
  }: {
    slotIndex: number;
    operatorId: OperatorId;
    roleReport?: SlotRoleReport;
    slot0CdReduceSec?: number;
    isMainControl: boolean;
    isMainPinned: boolean;
    showUnownedBadge?: boolean;
    onMoveSlot: (delta: -1 | 1) => void;
    onTogglePinMainControl: () => void;
    onCollapseMobile?: () => void;
  } = $props();

  const operatorLabel = $derived(OPERATOR_META[operatorId].name);
</script>

<div class="sch-row">
  <div class="sch-left">
    <span class={["ef-badge font-display-num sch-slot", slotIndex === 0 && "ef-badge--dark"]}>
      0{slotIndex + 1}
    </span>

    <div class="sch-move-btns">
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon" disabled={slotIndex === 0} aria-label="将 {operatorLabel} 左移站位" onclick={() => onMoveSlot(-1)}>
        <ChevronLeft size={12} />
      </button>
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon" disabled={slotIndex === 3} aria-label="将 {operatorLabel} 右移站位" onclick={() => onMoveSlot(1)}>
        <ChevronRight size={12} />
      </button>
    </div>

    {#if slotIndex === 0 && slot0CdReduceSec > 0}
      <span class="ef-badge sch-cd-tag tabular-nums" title="队内首号位冷却缩减加成">
        CD -{Number(slot0CdReduceSec.toFixed(1))}s
      </span>
    {/if}
    {#if roleReport?.badge}
      <span class="ef-badge ef-badge--auto ef-trunc sch-badge">{ROLE_BADGE_LABELS[roleReport.badge]}</span>
    {/if}
    {#if showUnownedBadge}
      <span class="ef-badge sch-unowned" title="干员名册中未标记为已持有，当前按 0+1 基准计算">
        未持有
      </span>
    {/if}
  </div>

  <div class="sch-right">
    <a
      href={operatorAtlasHref(operatorId)}
      class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon"
      title="查看 {operatorLabel} 技能与天赋详情"
      aria-label="查看 {operatorLabel} 技能与天赋详情"
    >
      <BookOpen size={12} />
    </a>

    <button
      type="button"
      class={[
        "sch-mc-pill",
        isMainControl && (isMainPinned ? "ef-state--locked is-pinned" : "ef-state--auto is-auto"),
      ]}
      aria-pressed={isMainPinned}
      title={isMainPinned ? "已锁定驻场主控，点击解锁恢复自动选择" : isMainControl ? "自动选为主控，点击锁定为驻场主控" : "点击锁定为驻场主控"}
      onclick={onTogglePinMainControl}
    >
      {#if isMainControl && isMainPinned}<Lock size={10} />{:else if isMainControl}<Unlock size={10} />{/if}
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
  .sch-left, .sch-right { display: flex; align-items: center; gap: 0.2rem; min-width: 0; }
  .sch-slot { user-select: none; font-size: 0.6875rem; font-weight: 700; }
  .sch-move-btns { display: inline-flex; opacity: 0.78; }
  .sch-cd-tag {
    flex-shrink: 0;
    border-color: color-mix(in srgb, var(--cat-op) 35%, transparent);
    background: color-mix(in srgb, var(--cat-op) 14%, transparent);
    color: var(--ink);
  }
  .sch-badge { display: inline-block; max-width: 100%; }
  .sch-unowned { color: var(--ink-muted); font-weight: 500; }
  .sch-mc-pill {
    display: inline-flex; height: 1.5rem; flex-shrink: 0; align-items: center; gap: 2px;
    border-width: 1px; border-radius: var(--radius-xs); padding: 0 0.35rem;
    font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); white-space: nowrap;
  }
  .sch-mc-pill:not(.ef-state--locked):not(.ef-state--auto) {
    border-style: solid; border-color: transparent; background: transparent;
  }
  .sch-mc-pill:not(.ef-state--locked):not(.ef-state--auto):hover {
    background: var(--surface-subtle); color: var(--ink);
  }
  .sch-mc-pill.is-pinned { font-weight: 700; color: var(--ink); }
  .sch-mc-pill.is-auto { font-weight: 700; color: var(--auto); }
  .sch-mob-col { background: var(--surface-subtle); }
  @media (min-width: 640px) { .sch-mob-col { display: none; } }
</style>
