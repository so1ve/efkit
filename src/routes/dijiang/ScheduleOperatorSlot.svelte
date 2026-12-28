<script lang="ts">
  import { Check, Lock, Unlock } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import { getShipCatalogOperator } from "#lib/domains/dijiang/catalog";
  import type { Category, RoomKey } from "#lib/domains/dijiang/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { operatorRoomTag, operatorTagSummary } from "#lib/i18n/dijiang";
  import { operatorAtlasHref } from "#lib/routes";
  import {
    efDraggable,
    efDropZone,
    isDragPayloadChannel,
  } from "#lib/utils/dnd.svelte";
  import { EMPTY_CELL, rarityColorVar } from "#lib/utils/format";
  import { useDijiangUi, type DijiangOperatorDragPayload } from "./context";

  let {
    roomKey,
    roomLabel,
    category,
    shift,
    operatorId,
    locked,
    changed,
  }: {
    roomKey: RoomKey;
    roomLabel: string;
    category: Category | "center";
    shift: "A" | "B";
    operatorId: OperatorId;
    locked: boolean;
    changed: boolean;
  } = $props();

  const ui = useDijiangUi();

  let open = $state(false);
  let query = $state("");
  let isOver = $state(false);

  const opName = $derived(OPERATOR_META[operatorId].name);
  const slotKey = $derived(`${roomKey}-${shift}-${operatorId}`);
  const op = $derived(getShipCatalogOperator(operatorId));
  const tag = $derived(
    op ? operatorRoomTag(op, roomKey, category === "center" ? undefined : category) : EMPTY_CELL,
  );

  const filteredCandidates = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return ui.candidates;
    return ui.candidates.filter((c) =>
      `${c.name} ${c.enName} ${operatorTagSummary(c).join(" ")}`.toLowerCase().includes(q),
    );
  });
</script>

<div
  data-testid="dijiang-slot-{slotKey}"
  class={["sb-slot", locked && "is-locked", changed && "is-changed", isOver && "ef-drop-active"]}
  {@attach efDropZone({
    accept: (p): p is DijiangOperatorDragPayload =>
      isDragPayloadChannel<DijiangOperatorDragPayload>(p, "dijiang-operator") &&
      p.operatorId !== operatorId,
    onStateChange: (s) => (isOver = s.isOver),
    onDrop: (p) => ui.swapOperator(roomKey, shift, operatorId, p.operatorId),
  })}
>
  {#if changed}<span class="sb-chip-flag">换入</span>{/if}
  <span
    class="sb-grip-wrap"
    {@attach efDraggable({
      payload: () => ({ channel: "dijiang-operator", operatorId, fromRoomKey: roomKey, fromShift: shift }),
      ghost: { kind: "pill", badge: `${roomLabel}${shift}`, label: opName },
    })}
  >
    <DragGrip title="拖动与其他班次干员互换" />
  </span>

  <SearchablePicker
    bind:open
    bind:query
    title="替换干员 {opName}"
    placeholder="搜索替换干员..."
    emptyText="无匹配干员"
    items={filteredCandidates}
    getKey={(c) => c.id}
    getLabel={(c) => c.name}
    selectedKey={operatorId}
    panelClass="sb-pop"
    onClose={() => (query = "")}
    onSelect={(cand) => {
      open = false;
      query = "";
      if (cand.id !== operatorId) ui.swapOperator(roomKey, shift, operatorId, cand.id);
    }}
  >
    {#snippet trigger({ props })}
      <button {...props} type="button" class="sb-pick-btn">
        <div class="sb-av">
          <OperatorAvatar name={operatorId} size="md" />
          <span class="sb-av-r" style:background={rarityColorVar(op?.rarity ?? 4)}></span>
        </div>
        <div class="sb-op-meta">
          <div class="ef-trunc sb-op-name">{opName}</div>
          <div class="ef-trunc sb-op-tag">{tag}</div>
        </div>
      </button>
    {/snippet}

    {#snippet item({ item: cand, active })}
      {const loc = $derived(ui.assignedLocation.get(cand.id))}
      <div class={["ef-menu-item", active && "is-selected"]}>
        <span class="sb-cand">
          <OperatorAvatar name={cand.id} size="sm" />
          <span class="ef-trunc">{cand.name}</span>
        </span>
        {#if active}
          <Check size={13} color="var(--accent)" />
        {:else if loc}
          <span class="sb-loc">{loc}</span>
        {/if}
      </div>
    {/snippet}

    {#snippet footer()}
      <a href={operatorAtlasHref(operatorId)} class="ef-btn ef-btn--xs sb-inspect-btn" onclick={() => (open = false)}>
        <span>查看「{opName}」图鉴详情</span>
      </a>
    {/snippet}
  </SearchablePicker>

  <button
    type="button"
    class={["sb-lock-btn", locked && "is-locked"]}
    aria-pressed={locked}
    aria-label={locked ? "取消锁定" : "锁定干员"}
    onclick={() => ui.toggleOperatorLock(roomKey, shift, operatorId)}
  >
    {#if locked}<Lock size={12} />{:else}<Unlock size={12} />{/if}
  </button>
</div>

<style>
  .sb-slot {
    position: relative; display: flex; align-items: center; gap: 0.25rem;
    height: 3.35rem; padding: 0 2.1rem 0 0.3rem; border-radius: 6px;
    border: 1px solid transparent; background: color-mix(in srgb, var(--surface-subtle) 80%, transparent);
  }
  .sb-slot:hover { border-color: var(--border); background: var(--surface-subtle); }
  .sb-slot.is-locked { border-color: color-mix(in srgb, var(--accent) 70%, transparent); background: color-mix(in srgb, var(--accent-bg) 50%, transparent); }
  .sb-slot.is-changed { border-color: var(--accent); background: var(--accent-bg); }
  .sb-chip-flag {
    position: absolute; top: -7px; right: 6px; padding: 0 4px; border-radius: 3px;
    background: var(--accent-bright); color: var(--accent-ink); font-size: 10px; line-height: 15px; font-weight: 700;
  }
  .sb-grip-wrap { display: inline-flex; flex-shrink: 0; }
  .sb-pick-btn { display: flex; align-items: center; gap: 0.45rem; flex: 1; min-width: 0; border: 0; padding: 0; background: transparent; text-align: left; }
  .sb-av { position: relative; border-radius: 4px; overflow: hidden; flex-shrink: 0; }
  .sb-av-r { position: absolute; inset-inline: 0; bottom: 0; height: 2.5px; }
  .sb-op-meta { flex: 1; min-width: 0; }
  .sb-op-name { font-size: 0.8rem; font-weight: 600; color: var(--ink); line-height: 1.2; }
  .sb-op-tag { font-size: 0.65rem; color: var(--ink-muted); margin-top: 2px; }
  .sb-lock-btn {
    position: absolute; right: 0.35rem; top: 50%; transform: translateY(-50%);
    display: inline-flex; align-items: center; justify-content: center;
    width: 1.45rem; height: 1.45rem; border: 0; border-radius: 4px;
    background: color-mix(in srgb, var(--surface) 88%, transparent); color: var(--ink-muted);
  }
  .sb-lock-btn.is-locked { color: var(--accent); }
  :global(.sb-pop) { --sp-width: 264px; --sp-max-height: 360px; }
  .sb-inspect-btn { width: 100%; justify-content: center; }
  .sb-cand { display: inline-flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .sb-loc { font-size: 0.625rem; color: var(--ink-muted); flex-shrink: 0; }
</style>
