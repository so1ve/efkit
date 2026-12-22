<script lang="ts">
  import { Check, ChevronUp, Crosshair, GripVertical, Plus, Trash2 } from "@lucide/svelte";
  import {
    computeVerticalEdge,
    reorderArrayByDrop,
    type EssenceWeaponDragPayload,
  } from "#lib/dnd";
  import {
    ALL_ESSENCE_WEAPONS,
    ESSENCE_CATALOG,
    termName,
  } from "#lib/essence-data";
  import { resolveOperatorName } from "#lib/operators.gen";
  import { account } from "#stores/account.svelte";
  import {
    efDraggable,
    efDropZone,
    ItemIconBox,
    OperatorAvatar,
    rarityColorVar,
    SearchInput,
    SegmentedControl,
    WEAPON_TYPE_LABEL,
    EssenceTermPills,
  } from "#ui/index";

  let {
    activeTargetIds,
    effectiveFocusId,
    equippedOwnerByWeapon,
    onFocusWeapon,
  }: {
    activeTargetIds: string[];
    effectiveFocusId: string | null;
    equippedOwnerByWeapon: Map<string, { name: string; weaponLevel: number }>;
    onFocusWeapon: (wid: string | null) => void;
  } = $props();

  let pickerOpen = $state(false);
  let weaponQuery = $state("");
  let rarityFilter = $state(6);
  let emptyOver = $state(false);
  let dropTargetId = $state<string | null>(null);
  let dropEdge = $state<"before" | "after" | null>(null);

  const es = $derived(account.essenceState);
  const gradSet = $derived(new Set(es.graduatedWeaponIds));
  const selectedSet = $derived(new Set(es.selectedWeaponIds));
  const rosterWeaponSet = $derived(new Set(account.rosterWeaponIds));
  const plannerSyncIds = $derived(
    [...new Set(account.plannerWeaponIds)].filter((id) => ESSENCE_CATALOG.weapons[id])
  );
  const missingPlannerIds = $derived(plannerSyncIds.filter((id) => !selectedSet.has(id)));

  const filteredPicker = $derived.by(() => {
    const q = weaponQuery.trim().toLowerCase();
    return ALL_ESSENCE_WEAPONS.filter((w) => {
      if (rarityFilter === -1 && !rosterWeaponSet.has(w.id)) return false;
      if (rarityFilter > 0 && w.rarity !== rarityFilter) return false;
      if (!q) return true;
      const hay = `${w.name} ${w.signatureFor.map(resolveOperatorName).join(" ")} ${w.recommendedFor
        .map(resolveOperatorName)
        .join(" ")} ${w.terms.map(termName).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  });

  const missingFilteredIds = $derived(
    filteredPicker.map((w) => w.id).filter((id) => !selectedSet.has(id))
  );

  function toggleWeapon(wid: string, withNotice = false) {
    const wName = ESSENCE_CATALOG.weapons[wid]?.name ?? wid;
    const exists = es.selectedWeaponIds.includes(wid);
    account.setEssenceState(
      (prev) => ({
        ...prev,
        selectedWeaponIds: prev.selectedWeaponIds.includes(wid)
          ? prev.selectedWeaponIds.filter((id) => id !== wid)
          : [wid, ...prev.selectedWeaponIds],
        initialized: true,
      }),
      {
        label: exists ? `移除待刷武器「${wName}」` : `添加待刷武器「${wName}」`,
        ...(withNotice && exists ? { undoNotice: `已从待刷列表移除「${wName}」` } : {}),
      }
    );
  }

  function handleDropAt(anchorIndex: number, payload: EssenceWeaponDragPayload, pos: "before" | "after") {
    const cur = $state.snapshot(es.selectedWeaponIds) as string[];
    if (payload.mode === "reorder") {
      const reordered = reorderArrayByDrop(cur, payload.fromIndex, anchorIndex, pos);
      if (!reordered) return;
      account.setEssenceState((prev) => ({ ...prev, selectedWeaponIds: reordered.next, initialized: true }), {
        label: `调整「${payload.weaponName}」待刷顺序`,
      });
      return;
    }
    const existingIdx = cur.indexOf(payload.weaponId);
    if (existingIdx >= 0 && anchorIndex >= 0) {
      const reordered = reorderArrayByDrop(cur, existingIdx, anchorIndex, pos);
      if (!reordered) return;
      account.setEssenceState((prev) => ({ ...prev, selectedWeaponIds: reordered.next, initialized: true }), {
        label: `调整「${payload.weaponName}」待刷顺序`,
      });
      return;
    }
    if (existingIdx >= 0) return;
    account.setEssenceState(
      (prev) => {
        const next = [...prev.selectedWeaponIds];
        const at = anchorIndex < 0 ? 0 : pos === "before" ? Math.max(0, anchorIndex) : Math.min(next.length, anchorIndex + 1);
        next.splice(at, 0, payload.weaponId);
        return { ...prev, selectedWeaponIds: next, initialized: true };
      },
      { label: `拖入待刷武器「${payload.weaponName}」` }
    );
  }
</script>

<section data-tour="essence-step1" class="ef-panel eq-panel">
  <div class="eq-head">
    <div class="eq-title-row">
      <span class="eq-num">1</span>
      <h1>待刷基质武器</h1>
      <span class="ef-badge tabular-nums">{activeTargetIds.length} / {es.selectedWeaponIds.length}</span>
    </div>
    <button
      type="button"
      class={["ef-btn ef-btn--sm", pickerOpen && "ef-btn--primary", !pickerOpen && "ef-btn--dark"]}
      onclick={() => (pickerOpen = !pickerOpen)}
    >
      {#if pickerOpen}<Check size={13} />完成点选{:else}<Plus size={13} />添加武器{/if}
    </button>
  </div>

  <div class="eq-quick">
    {#if plannerSyncIds.length > 0}
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        disabled={missingPlannerIds.length === 0}
        onclick={() => account.mergeWeaponsToEssenceList(missingPlannerIds)}
      >
        <Plus size={12} />
        {missingPlannerIds.length > 0 ? `并入养成专武 (+${missingPlannerIds.length})` : `养成专武已在列 (${plannerSyncIds.length})`}
      </button>
    {/if}
    <button
      type="button"
      class="ef-btn ef-btn--sm"
      disabled={rosterWeaponSet.size === 0}
      onclick={() => { rarityFilter = -1; pickerOpen = true; }}
    >
      从名册按需勾选
    </button>
    {#if es.selectedWeaponIds.length > 0}
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() =>
          account.setEssenceState((prev) => ({ ...prev, selectedWeaponIds: [], initialized: true }), {
            label: "清空待刷武器",
            undoNotice: `已清空 ${es.selectedWeaponIds.length} 把待刷基质武器`,
          })}
      >
        清空
      </button>
    {/if}
  </div>

  {#if pickerOpen}
    <div class="eq-picker">
      <div class="eq-picker-top">
        <SegmentedControl
          value={rarityFilter}
          ariaLabel="按武器范围或星级筛选"
          options={[
            { value: -1, label: "名册已配", disabled: rosterWeaponSet.size === 0 },
            { value: 6, label: "6★" },
            { value: 5, label: "5★" },
            { value: 4, label: "4★" },
            { value: 0, label: "全部" },
          ]}
          onchange={(v) => (rarityFilter = v)}
        />
        <div class="eq-picker-btns">
          {#if missingFilteredIds.length > 0}
            <button type="button" class="ef-btn ef-btn--sm" onclick={() => account.mergeWeaponsToEssenceList(missingFilteredIds)}>
              <Plus size={12} />并入筛选 (+{missingFilteredIds.length})
            </button>
          {/if}
          <button type="button" class="ef-btn ef-btn--sm" onclick={() => (pickerOpen = false)}>
            <ChevronUp size={13} />收起
          </button>
        </div>
      </div>

      <SearchInput bind:value={weaponQuery} surface="raised" allowClear placeholder="搜索武器名、适配干员或词条..." />

      <div class="eq-picker-list">
        {#each filteredPicker as w (w.id)}
          {const picked = $derived(selectedSet.has(w.id))}
          <button
            type="button"
            class={["eq-pick-row", picked && "is-picked"]}
            {@attach efDraggable({
              payload: { channel: "essence-weapon", mode: "add", weaponId: w.id, weaponName: w.name },
              ghost: { kind: "pill", badge: "+基质", label: w.name, iconUrl: w.icon },
            })}
            onclick={() => toggleWeapon(w.id)}
          >
            <div class="eq-pick-left">
              <GripVertical size={13} />
              <ItemIconBox icon={w.icon} name={w.name} rarity={w.rarity} size="sm" />
              <div class="eq-pick-meta">
                <div class="eq-pick-name">
                  <strong class="ef-trunc">{w.name}</strong>
                  <span class="tabular-nums" style:color={rarityColorVar(w.rarity)}>{w.rarity}★</span>
                  <span class="eq-muted">{WEAPON_TYPE_LABEL[w.weaponType]}</span>
                </div>
                <div class="eq-muted">{w.terms.map(termName).join(" + ")}</div>
              </div>
            </div>
            <span class={["ef-badge", picked && "eq-picked-badge"]}>{picked ? "已选" : "加入"}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  {#if es.selectedWeaponIds.length === 0}
    <div
      class={["ef-empty", emptyOver && "ef-drop-active"]}
      {@attach efDropZone({
        accept: (p): p is EssenceWeaponDragPayload => p.channel === "essence-weapon",
        onStateChange: ({ isOver }) => (emptyOver = isOver),
        onDrop: (p) => handleDropAt(-1, p, "before"),
      })}
    >
      点击或拖入上方「添加武器」，自动计算同时覆盖最多专武的能量淤积点与预刻写方案。
    </div>
  {:else}
    <div class="eq-list">
      {#each es.selectedWeaponIds as wid, idx (wid)}
        {const w = $derived(ESSENCE_CATALOG.weapons[wid])}
        {#if w}
          {const graduated = $derived(gradSet.has(w.id))}
          {const equippedOwner = $derived(equippedOwnerByWeapon.get(w.id))}
          {const rawSigId = $derived(w.signatureFor[0] ?? w.recommendedFor[0])}
          {const sigOp = $derived(equippedOwner?.name ?? (rawSigId ? resolveOperatorName(rawSigId) : undefined))}
          {const ownerInPlanner = $derived(sigOp ? account.plannedOperatorNames.has(sigOp) : false)}
          {const isFocused = $derived(effectiveFocusId === w.id)}
          <div
            data-testid="essence-weapon-row-{w.id}"
            class={["eq-row", graduated && "is-dim", isFocused && !graduated && "is-focused"]}
            {@attach efDropZone({
              accept: (p): p is EssenceWeaponDragPayload =>
                p.channel === "essence-weapon" && !(p.mode === "reorder" && p.weaponId === w.id),
              computePosition: (_x, y, el) => computeVerticalEdge(el, y),
              onStateChange: ({ isOver, position }) => {
                dropTargetId = isOver ? w.id : null;
                dropEdge = isOver ? position : null;
              },
              onDrop: (p, pos) => handleDropAt(idx, p, pos),
            })}
          >
            {#if dropTargetId === w.id && dropEdge === "before"}
              <span class="eq-drop-line eq-drop-line--top" aria-hidden="true"></span>
            {:else if dropTargetId === w.id && dropEdge === "after"}
              <span class="eq-drop-line eq-drop-line--bot" aria-hidden="true"></span>
            {/if}

            <div class="eq-row-left">
              <span
                class="eq-grip"
                title="按住拖动调整武器优先级"
                {@attach efDraggable({
                  payload: () => ({
                    channel: "essence-weapon",
                    mode: "reorder",
                    weaponId: w.id,
                    fromIndex: idx,
                    weaponName: w.name,
                  }),
                  ghost: { kind: "pill", badge: `#${idx + 1}`, label: w.name, iconUrl: w.icon },
                })}
              >
                <GripVertical size={14} />
              </span>
              <ItemIconBox icon={w.icon} name={w.name} rarity={w.rarity} />
              <div class="eq-row-meta">
                <div class="eq-row-title">
                  <strong class="ef-trunc">{w.name}</strong>
                  <span class="tabular-nums eq-rarity" style:color={rarityColorVar(w.rarity)}>{w.rarity}★</span>
                  {#if sigOp}
                    <button type="button" class="eq-op-chip" onclick={() => account.inspectOperator(sigOp)}>
                      <OperatorAvatar name={sigOp} size="xs" />
                      <span>{sigOp}</span>
                      {#if equippedOwner}<span class="eq-muted tabular-nums">Lv.{equippedOwner.weaponLevel}</span>{/if}
                    </button>
                    <button
                      type="button"
                      class={["ef-btn ef-btn--xs", ownerInPlanner && "eq-in-plan"]}
                      onclick={() => account.togglePlanOperator(sigOp, w.id)}
                    >
                      {#if ownerInPlanner}<Check size={10} />养成中{:else}<Plus size={10} />养成{/if}
                    </button>
                  {/if}
                </div>
                <EssenceTermPills terms={w.terms} />
              </div>
            </div>

            <div class="eq-row-btns">
              {#if !graduated && activeTargetIds.length > 1}
                <button
                  type="button"
                  aria-pressed={isFocused}
                  class={["ef-btn ef-btn--sm", isFocused && "ef-btn--primary"]}
                  onclick={() => onFocusWeapon(isFocused ? null : w.id)}
                >
                  <Crosshair size={12} /><span>聚焦</span>
                </button>
              {/if}
              <button
                type="button"
                class={["ef-btn ef-btn--sm", graduated && "eq-grad"]}
                onclick={() => account.toggleWeaponEssenceGraduated(w.id)}
              >
                <Check size={12} /><span>{graduated ? "已毕业" : "毕业"}</span>
              </button>
              <button
                type="button"
                class="ef-btn ef-btn--sm ef-btn--icon ef-btn--ghost"
                aria-label="移除 {w.name}"
                onclick={() => toggleWeapon(w.id, true)}
              >
                <Trash2 size={14} />
              </button>
            </div>
          </div>
        {/if}
      {/each}
    </div>
  {/if}
</section>

<style>
  .eq-panel { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem; }
  .eq-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .eq-title-row { display: flex; align-items: center; gap: 0.45rem; }
  .eq-title-row h1 { margin: 0; font-size: 0.875rem; font-weight: 600; }
  .eq-num { display: inline-flex; align-items: center; justify-content: center; width: 1.25rem; height: 1.25rem; border-radius: 999px; background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700; }
  .eq-quick { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .eq-picker { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.75rem; border-radius: 4px; border: 1px solid var(--accent); background: var(--surface-raised); }
  .eq-picker-top, .eq-picker-btns { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; }
  .eq-picker-list { max-height: 16rem; overflow-y: auto; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); }
  .eq-pick-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    width: 100%; padding: 0.5rem 0.625rem; border: 0; border-bottom: 1px solid var(--border-subtle);
    background: transparent; text-align: left; font-size: 0.75rem; cursor: grab;
  }
  .eq-pick-row:last-child { border-bottom: 0; }
  .eq-pick-row:hover { background: var(--surface-subtle); }
  .eq-pick-row.is-picked { background: var(--accent-bg); }
  .eq-pick-left { display: flex; align-items: center; gap: 0.45rem; min-width: 0; color: var(--ink-muted); }
  .eq-pick-meta { min-width: 0; color: var(--ink); }
  .eq-pick-name { display: flex; align-items: center; gap: 0.35rem; }
  .eq-picked-badge { background: var(--ink); border-color: var(--ink); color: var(--surface); }
  .eq-muted { font-size: 0.65rem; color: var(--ink-muted); }
  .eq-list { border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised); overflow: hidden; }
  .eq-row {
    position: relative; display: flex; flex-direction: column; gap: 0.5rem;
    padding: 0.625rem; border-bottom: 1px solid var(--border-subtle);
  }
  .eq-row:last-child { border-bottom: 0; }
  @media (min-width: 640px) { .eq-row { flex-direction: row; align-items: center; justify-content: space-between; } }
  .eq-row.is-dim { opacity: 0.55; }
  .eq-row.is-focused { background: color-mix(in srgb, var(--accent-bg) 55%, transparent); }
  .eq-drop-line { position: absolute; inset-inline: 0; height: 2px; background: var(--accent-bright); z-index: 5; }
  .eq-drop-line--top { top: 0; }
  .eq-drop-line--bot { bottom: 0; }
  .eq-row-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .eq-grip { display: inline-flex; cursor: grab; color: var(--ink-muted); flex-shrink: 0; }
  .eq-row-meta { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .eq-row-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; color: var(--ink); }
  .eq-rarity { font-size: 0.6875rem; font-weight: 700; }
  .eq-op-chip {
    display: inline-flex; align-items: center; gap: 0.25rem; padding: 1px 5px;
    border: 0; border-radius: 3px; background: var(--surface-subtle);
    color: var(--ink-secondary); font-size: 0.625rem;
  }
  .eq-op-chip:hover { color: var(--ink); text-decoration: underline; }
  .eq-in-plan { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .eq-grad { border-color: color-mix(in srgb, var(--ok) 45%, transparent); background: var(--ok-bg); color: var(--ok); }
  .eq-row-btns { display: flex; align-items: center; justify-content: flex-end; gap: 0.25rem; flex-shrink: 0; }
</style>
