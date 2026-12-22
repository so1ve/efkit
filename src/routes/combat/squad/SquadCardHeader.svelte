<script lang="ts">
  import {
    BookOpen,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    GripVertical,
    Lock,
    Sparkles,
  } from "@lucide/svelte";
  import type { SlotRoleReport } from "#lib/domains/combat/api.gen";
  import { ROLE_BADGE_LABELS } from "#lib/i18n/combat-core";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref } from "#lib/routes";
  import { efDraggable } from "#lib/utils/dnd.svelte";

  let {
    slotIndex,
    operatorId,
    roleReport,
    slot0CdReduceSec = 0,
    isMainControl,
    isMainPinned,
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
    onMoveSlot: (delta: -1 | 1) => void;
    onTogglePinMainControl: () => void;
    onCollapseMobile?: () => void;
  } = $props();

  const operatorLabel = $derived(OPERATOR_META[operatorId].name);
</script>

<div class="sch-row">
  <div class="sch-left">
    <span
      class={["sch-slot font-display-num", slotIndex === 0 && "is-first"]}
      title="按住拖动可与其他号位互换干员站位"
      {@attach efDraggable({
        payload: () => ({ channel: "combat-squad-slot", fromSlotIndex: slotIndex, operatorId }),
        ghost: { kind: "pill", badge: `0${slotIndex + 1}`, label: operatorLabel },
      })}
    >
      <GripVertical size={10} />
      <span>0{slotIndex + 1}</span>
    </span>

    <div class="sch-move-btns">
      <button type="button" disabled={slotIndex === 0} aria-label="将 {operatorLabel} 左移站位" onclick={() => onMoveSlot(-1)}>
        <ChevronLeft size={12} />
      </button>
      <button type="button" disabled={slotIndex === 3} aria-label="将 {operatorLabel} 右移站位" onclick={() => onMoveSlot(1)}>
        <ChevronRight size={12} />
      </button>
    </div>

    {#if slotIndex === 0 && slot0CdReduceSec > 0}
      <span class="sch-cd-tag tabular-nums" title="队内首号位冷却缩减加成">
        CD -{Number(slot0CdReduceSec.toFixed(1))}s
      </span>
    {/if}
    {#if roleReport?.badge}
      <span class="ef-trunc sch-role-badge">{ROLE_BADGE_LABELS[roleReport.badge]}</span>
    {/if}
  </div>

  <div class="sch-right">
    <a
      href={operatorAtlasHref(operatorId)}
      class="sch-icon-btn"
      title="查看 {operatorLabel} 技能与天赋详情"
      aria-label="查看 {operatorLabel} 技能与天赋详情"
    >
      <BookOpen size={12} />
    </a>

    <button
      type="button"
      class={["sch-mc-pill", isMainControl && (isMainPinned ? "is-pinned" : "is-auto")]}
      title={isMainPinned ? "已锁定驻场主控，点击恢复自动选择" : isMainControl ? "自动选为主控，点击锁定或拖动转移" : "点击锁定为驻场主控"}
      {@attach efDraggable({
        disabled: !isMainControl,
        payload: () => ({ channel: "combat-main-control", fromOperatorId: operatorId }),
        ghost: { kind: "pill", badge: "主控", label: operatorLabel, tone: "accent" },
      })}
      onclick={onTogglePinMainControl}
    >
      {#if isMainControl && isMainPinned}<Lock size={10} />{:else if isMainControl}<Sparkles size={10} />{/if}
      <span>{isMainControl ? (isMainPinned ? "锁主控" : "主控") : "设为主控"}</span>
    </button>

    {#if onCollapseMobile}
      <button type="button" class="sch-mob-col" aria-label="收起干员配装卡片" onclick={onCollapseMobile}>
        <ChevronUp size={12} />收起
      </button>
    {/if}
  </div>
</div>

<style>
  .sch-row { display: flex; height: 1.4rem; align-items: center; justify-content: space-between; gap: 0.35rem; }
  .sch-left, .sch-right { display: flex; align-items: center; gap: 0.25rem; min-width: 0; }
  .sch-slot {
    display: inline-flex; height: 1.25rem; flex-shrink: 0; align-items: center; gap: 2px;
    border-radius: 3px; background: var(--surface-subtle); padding: 0 0.3rem;
    font-size: 0.6875rem; font-weight: 700; color: var(--ink-secondary); cursor: grab; user-select: none;
  }
  .sch-slot.is-first { background: var(--ink); color: var(--surface); }
  .sch-move-btns { display: inline-flex; opacity: 0.72; }
  .sch-move-btns button {
    display: inline-flex; width: 1.2rem; height: 1.2rem; align-items: center; justify-content: center;
    border: 0; border-radius: 3px; background: transparent; color: var(--ink-muted); padding: 0;
  }
  .sch-move-btns button:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .sch-move-btns button:disabled { opacity: 0.25; }
  .sch-cd-tag {
    display: inline-flex; height: 1.2rem; flex-shrink: 0; align-items: center; border-radius: 3px;
    background: color-mix(in srgb, var(--cat-op) 14%, transparent); padding: 0 0.35rem;
    font-size: 0.625rem; font-weight: 600; color: var(--ink);
  }
  .sch-role-badge {
    display: inline-flex; height: 1.2rem; align-items: center; border-radius: 3px;
    background: var(--auto-bg); padding: 0 0.35rem; font-size: 0.625rem; font-weight: 600; color: var(--auto);
  }
  .sch-icon-btn {
    display: inline-flex; width: 1.25rem; height: 1.25rem; align-items: center; justify-content: center;
    border: 0; border-radius: 3px; background: transparent; color: var(--ink-muted);
  }
  .sch-icon-btn:hover { background: var(--surface-subtle); color: var(--ink); }
  .sch-mc-pill {
    display: inline-flex; height: 1.25rem; flex-shrink: 0; align-items: center; gap: 2px;
    border: 0; border-radius: 3px; background: transparent; padding: 0 0.35rem;
    font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); white-space: nowrap;
  }
  .sch-mc-pill:hover { background: var(--surface-subtle); color: var(--ink); }
  .sch-mc-pill.is-pinned { background: var(--accent-bg); font-weight: 700; color: var(--ink); cursor: grab; }
  .sch-mc-pill.is-auto { background: var(--auto-bg); font-weight: 700; color: var(--auto); cursor: grab; }
  .sch-mob-col {
    display: inline-flex; height: 1.45rem; align-items: center; gap: 2px; border-radius: 3px;
    border: 1px solid var(--border); background: var(--surface-subtle); padding: 0 0.35rem;
    font-size: 0.656rem; color: var(--ink-secondary);
  }
  @media (min-width: 640px) { .sch-mob-col { display: none; } }
</style>
