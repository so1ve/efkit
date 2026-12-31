<script lang="ts">
  import {
    ChevronLeft,
    ChevronRight,
    GripVertical,
    Lock,
    RotateCcw,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { ScenarioMode, TierSolutionReport } from "#lib/domains/combat/api.gen";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
  import { deriveCombatPlaybook } from "#lib/i18n/combat-playbook";
  import { combatStore } from "#lib/stores/combat.svelte";
  import {
    computeHorizontalEdge,
    efDraggable,
    efDropZone,
    isDragPayloadChannel,
    reorderArrayByDrop,
  } from "#lib/utils/dnd.svelte";

  interface ComboChipDragPayload {
    channel: "combat-combo-priority";
    operatorId: OperatorId;
    index: number;
  }

  let {
    solution,
    scenario,
  }: {
    solution: TierSolutionReport;
    scenario: ScenarioMode;
  } = $props();

  let dropHover = $state<{ index: number; edge: "before" | "after" } | null>(null);

  const rules = $derived(deriveCombatPlaybook(solution, scenario));
  const comboRule = $derived(rules.find((r) => r.key === "combo"));
  const comboOrder = $derived(comboRule?.comboOrder);

  const squadOrder = $derived<readonly OperatorId[]>(
    combatStore.resolvedSquad.map((s) => s.operatorId),
  );
  const pinnedOrder = $derived(combatStore.state.pinnedComboPriority);
  const recommendedOrder = $derived<readonly OperatorId[]>(
    comboOrder && comboOrder.operatorIds.length === 4 ? comboOrder.operatorIds : squadOrder,
  );
  const displayOrder = $derived<readonly OperatorId[]>(pinnedOrder ?? recommendedOrder);

  function sameOrder(a: readonly OperatorId[], b: readonly OperatorId[]): boolean {
    return a.length === b.length && a.every((id, idx) => id === b[idx]);
  }

  const isPinned = $derived(pinnedOrder !== null);
  const hasConflict = $derived(!isPinned && Boolean(comboOrder?.hasConflict));
  const matchesSquadOrder = $derived(sameOrder(displayOrder, squadOrder));
  const needsAdjust = $derived(
    !isPinned &&
      !hasConflict &&
      Boolean(comboOrder?.constrained) &&
      !sameOrder(recommendedOrder, squadOrder),
  );

  const bottomRules = $derived.by(() =>
    rules.map((item) => {
      if (item.key !== "combo") return item;
      return {
        ...item,
        label: "连携时机",
        summary: item.comboOrder?.tailSummary ?? item.summary,
      };
    }),
  );

  function commitOrder(next: readonly OperatorId[]) {
    combatStore.setPinnedComboPriority(next);
  }

  function swapChip(fromIdx: number, delta: -1 | 1) {
    const toIdx = fromIdx + delta;
    if (toIdx < 0 || toIdx >= displayOrder.length) return;
    const next = [...displayOrder];
    const [moved] = next.splice(fromIdx, 1);
    next.splice(toIdx, 0, moved);
    commitOrder(next);
  }

  function handleDrop(payload: ComboChipDragPayload, anchorIdx: number, edge: "before" | "after") {
    const res = reorderArrayByDrop(displayOrder, payload.index, anchorIdx, edge);
    if (!res) return;
    commitOrder(res.next);
  }
</script>

{#if displayOrder.length === 4 || bottomRules.length > 0}
  <div class="cpb-wrap" aria-label={COMBAT_TRACK_LABELS.playbookAriaLabel}>
    {#if displayOrder.length === 4}
      <div
        class={[
          "cpb-combo-row",
          isPinned && "is-pinned",
          needsAdjust && "is-adjust",
          hasConflict && "is-conflict",
        ]}
        data-testid="combat-combo-priority-bar"
      >
        <div class="cpb-combo-head">
          <span class="cpb-combo-title">游戏内连携顺序</span>
          {#if hasConflict}
            <span class="ef-badge ef-badge--warn">存在冲突</span>
          {:else if isPinned}
            <span class="ef-badge ef-badge--accent">
              <Lock size={10} />
              <span>已固定</span>
            </span>
          {:else if needsAdjust}
            <span class="ef-badge ef-badge--accent">需调整</span>
          {:else}
            <span class="ef-badge">默认即可</span>
          {/if}
        </div>

        <div class="cpb-chips" role="list" aria-label="拖拽或点击按钮调整游戏内连携顺位">
          {#each displayOrder as opId, idx (opId)}
            {const opName = $derived(OPERATOR_META[opId].name)}
            {#if idx > 0}
              <span class="cpb-sep font-display-num" aria-hidden="true">&gt;</span>
            {/if}
            <div
              role="listitem"
              class={[
                "cpb-chip",
                isPinned && "ef-state--locked",
                dropHover?.index === idx && dropHover.edge === "before" && "is-drop-before",
                dropHover?.index === idx && dropHover.edge === "after" && "is-drop-after",
              ]}
              title="拖拽调整「{opName}」的连携触发顺位"
              {@attach efDraggable<ComboChipDragPayload>({
                touchActivation: "horizontal",
                payload: () => ({
                  channel: "combat-combo-priority",
                  operatorId: opId,
                  index: idx,
                }),
                ghost: {
                  kind: "pill",
                  label: opName,
                  badge: `#${idx + 1}`,
                  tone: isPinned ? "accent" : "dark",
                },
              })}
              {@attach efDropZone<ComboChipDragPayload, "before" | "after">({
                accept: (p): p is ComboChipDragPayload =>
                  isDragPayloadChannel<ComboChipDragPayload>(p, "combat-combo-priority"),
                computePosition: (clientX, _clientY, el) => computeHorizontalEdge(el, clientX),
                onStateChange: ({ isOver, position }) => {
                  dropHover = isOver && position ? { index: idx, edge: position } : null;
                },
                onDrop: (payload, edge) => {
                  dropHover = null;
                  handleDrop(payload, idx, edge);
                },
              })}
            >
              <span class="cpb-grip" aria-hidden="true"><GripVertical size={11} /></span>
              <OperatorAvatar name={opId} size="xs" />
              <span class="cpb-op-name">{opName}</span>
              <span class="cpb-chip-arrows" data-no-drag="true">
                <button
                  type="button"
                  class="cpb-arr"
                  disabled={idx === 0}
                  aria-label="提前 {opName} 连携顺位"
                  onclick={() => swapChip(idx, -1)}
                >
                  <ChevronLeft size={10} />
                </button>
                <button
                  type="button"
                  class="cpb-arr"
                  disabled={idx === displayOrder.length - 1}
                  aria-label="延后 {opName} 连携顺位"
                  onclick={() => swapChip(idx, 1)}
                >
                  <ChevronRight size={10} />
                </button>
              </span>
            </div>
          {/each}
        </div>

        <div class="cpb-combo-acts">
          {#if isPinned}
            {#if !matchesSquadOrder}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                title="按当前 01 > 02 > 03 > 04 站位固定连携顺序"
                onclick={() => commitOrder(squadOrder)}
              >
                按编队固定
              </button>
            {/if}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              onclick={() => combatStore.clearPinnedComboPriority()}
            >
              <RotateCcw size={10} />
              <span>恢复自动</span>
            </button>
          {:else}
            {#if needsAdjust}
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--accent"
                title="锁定此推荐连携顺序"
                onclick={() => commitOrder(recommendedOrder)}
              >
                <Lock size={10} />
                <span>固定此顺序</span>
              </button>
            {/if}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              title="锁定为当前 01 > 02 > 03 > 04 站位顺序并按此重算"
              onclick={() => commitOrder(squadOrder)}
            >
              按编队固定
            </button>
          {/if}
        </div>

        {#if hasConflict}
          <p class="cpb-conflict-note">
            同亮先后矛盾，无法用单一游戏设置复现；拖动上方顺位固定后将按实际设置重算。
          </p>
        {/if}
      </div>
    {/if}

    {#if bottomRules.length > 0}
      <dl class="cpb-strip">
        {#each bottomRules as item (item.key)}
          <div class="cpb-item">
            <dt class="ef-badge cpb-tag">{item.label}</dt>
            <dd class="cpb-txt">{item.summary}</dd>
          </div>
        {/each}
      </dl>
    {/if}
  </div>
{/if}

<style>
  .cpb-wrap {
    border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 38%, var(--surface));
  }
  .cpb-combo-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem 0.75rem;
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface) 75%, transparent);
  }
  @media (min-width: 640px) {
    .cpb-combo-row {
      padding: 0.55rem 1rem;
    }
  }
  .cpb-combo-row.is-pinned {
    background: color-mix(in srgb, var(--accent-bg) 28%, var(--surface));
  }
  .cpb-combo-row.is-conflict {
    background: color-mix(in srgb, var(--warn-bg) 32%, var(--surface));
  }
  .cpb-combo-head {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }
  .cpb-combo-title {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--ink);
  }
  .cpb-chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.28rem 0.25rem;
    flex: 1 0 100%;
    order: 3;
    min-width: 0;
  }
  @media (min-width: 960px) {
    .cpb-chips {
      flex: 1 1 auto;
      order: 0;
    }
  }
  .cpb-sep {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--ink-muted);
    user-select: none;
  }
  .cpb-chip {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    height: 1.7rem;
    padding: 0 0.25rem 0 0.2rem;
    border-radius: var(--radius-sm);
    border-width: 1px;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--ink);
    cursor: grab;
    user-select: none;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .cpb-chip:not(.ef-state--locked) {
    border-style: solid;
    border-color: var(--border);
    background: var(--surface-raised);
  }
  .cpb-chip:hover:not(.ef-state--locked) {
    border-color: var(--border-strong);
  }
  .cpb-chip:active {
    cursor: grabbing;
  }
  .cpb-chip.is-drop-before::before,
  .cpb-chip.is-drop-after::after {
    content: "";
    position: absolute;
    top: -2px;
    bottom: -2px;
    width: 2.5px;
    border-radius: 999px;
    background: var(--accent);
  }
  .cpb-chip.is-drop-before::before {
    left: -5px;
  }
  .cpb-chip.is-drop-after::after {
    right: -5px;
  }
  .cpb-grip {
    display: inline-flex;
    color: var(--ink-muted);
    opacity: 0.65;
  }
  .cpb-op-name {
    white-space: nowrap;
  }
  .cpb-chip-arrows {
    display: inline-flex;
    align-items: center;
    margin-left: 1px;
    border-left: 1px solid var(--border-subtle);
    padding-left: 1px;
  }
  .cpb-arr {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1rem;
    height: 1.2rem;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-muted);
    cursor: pointer;
    padding: 0;
  }
  .cpb-arr:hover:not(:disabled) {
    background: var(--surface-subtle);
    color: var(--ink);
  }
  .cpb-arr:disabled {
    opacity: 0.25;
    cursor: not-allowed;
  }
  .cpb-combo-acts {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    flex-shrink: 0;
  }
  .cpb-conflict-note {
    width: 100%;
    margin: 0;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--warn);
  }
  .cpb-strip {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.45rem 1.25rem;
    margin: 0;
    padding: 0.55rem 0.75rem;
  }
  @media (min-width: 640px) {
    .cpb-strip {
      padding: 0.6rem 1rem;
    }
  }
  @media (min-width: 768px) {
    .cpb-strip {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .cpb-item {
    display: flex;
    min-width: 0;
    align-items: baseline;
    gap: 0.5rem;
    font-size: 0.74rem;
    line-height: 1.5;
  }
  .cpb-tag {
    flex-shrink: 0;
    font-weight: 600;
    background: var(--surface);
    border-color: var(--border);
    color: var(--ink-secondary);
  }
  .cpb-txt {
    margin: 0;
    min-width: 0;
    color: var(--ink);
    font-weight: 500;
  }
</style>
