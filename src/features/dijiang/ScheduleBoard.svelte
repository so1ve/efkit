<script lang="ts">
  import {
    Activity,
    AlertTriangle,
    Check,
    CheckCircle2,
    GripVertical,
    Lock,
    Minus,
    Plus,
    Unlock,
  } from "@lucide/svelte";
  import type { DijiangOperatorDragPayload } from "#lib/dnd";
  import { CATALOG_BY_NAME, operatorRoomTag, operatorTagSummary } from "#lib/game-data";
  import type { Category, CenterResult, RoomLock, RoomResult, SolveOutput } from "#lib/types";
  import { account } from "#stores/account.svelte";
  import {
    efDraggable,
    efDropZone,
    OperatorAvatar,
    rarityColorVar,
    ResponsivePopover,
    SearchInput,
  } from "#ui/index";

  let {
    center,
    rooms,
    baseline = null,
    locks,
    ownedNames,
    onToggleOperatorLock,
    onToggleHourLock,
    onChangeHour,
    onSwapOperator,
    onInspectRoomCurve,
  }: {
    center: CenterResult;
    rooms: RoomResult[];
    baseline?: SolveOutput | null;
    locks: RoomLock[];
    ownedNames: string[];
    onToggleOperatorLock: (roomKey: RoomLock["room_key"], shift: "A" | "B", operatorName: string) => void;
    onToggleHourLock: (roomKey: RoomLock["room_key"], hour: number) => void;
    onChangeHour: (roomKey: string, nextHour: number) => void;
    onSwapOperator: (roomKey: string, shift: "A" | "B", oldName: string, newName: string) => void;
    onInspectRoomCurve: (roomKey: string) => void;
  } = $props();

  let openMenuKey = $state<string | null>(null);
  let menuQuery = $state("");
  let dropKey = $state<string | null>(null);

  function roomColor(cat: Category | "center"): string {
    if (cat === "clue") return "var(--cat-clue)";
    if (cat === "op_exp") return "var(--cat-op)";
    if (cat === "wp_exp") return "var(--cat-wp)";
    if (cat === "grow") return "var(--cat-grow)";
    return "var(--ink-muted)";
  }

  const assignedLocation = $derived.by(() => {
    const map = new Map<string, string>();
    for (const n of center.a) map.set(n, "中枢 A");
    for (const n of center.b) map.set(n, "中枢 B");
    for (const r of rooms) {
      for (const n of r.a) map.set(n, `${r.label} A`);
      for (const n of r.b) map.set(n, `${r.label} B`);
    }
    return map;
  });

  const allCards = $derived([
    {
      roomKey: "center" as RoomLock["room_key"],
      label: "总控中枢",
      category: "center" as Category | "center",
      hour: center.hour,
      a: center.a,
      b: center.b,
      stable: center.mood_curves.every((c) => !c.burned_out),
      assist: false,
      summary: `${center.a.length}人 / ${center.b.length}人`,
    },
    ...rooms.map((r) => ({
      roomKey: r.room_key,
      label: r.label,
      category: r.category,
      hour: r.hour,
      a: r.a,
      b: r.b,
      stable: r.stable_a && r.stable_b,
      assist: r.assist,
      summary: `${r.daily_eq_hours.toFixed(1)} 等效时/日`,
    })),
  ]);

  function isOpLocked(roomKey: string, shift: "A" | "B", name: string) {
    const l = locks.find((x) => x.room_key === roomKey);
    return l ? (shift === "A" ? l.locked_a.includes(name) : l.locked_b.includes(name)) : false;
  }
  function isHourLocked(roomKey: string) {
    return locks.find((x) => x.room_key === roomKey)?.hour != null;
  }
  function isChanged(roomKey: string, shift: "A" | "B", name: string) {
    if (!baseline?.center) return false;
    const baseRoom = roomKey === "center" ? baseline.center : baseline.rooms.find((x) => x.room_key === roomKey);
    if (!baseRoom) return false;
    return !(shift === "A" ? baseRoom.a : baseRoom.b).includes(name);
  }

  const filteredCandidates = $derived.by(() => {
    const q = menuQuery.trim().toLowerCase();
    if (!q) return ownedNames;
    return ownedNames.filter((n) => {
      const op = CATALOG_BY_NAME.get(n);
      const hay = `${n} ${op?.enName ?? ""} ${op ? operatorTagSummary(op).join(" ") : ""}`.toLowerCase();
      return hay.includes(q);
    });
  });
</script>

<section data-tour="board" class="sb-grid">
  {#each allCards as card (card.roomKey)}
    {const hrLocked = $derived(isHourLocked(card.roomKey))}
    <article class="ef-panel sb-card">
      <header class="sb-head">
        <div class="sb-head-left">
          <span class="sb-dot" style:background={roomColor(card.category)}></span>
          <h3>{card.label}</h3>
          {#if card.assist}<span class="ef-badge ef-badge--accent">助力</span>{/if}
          {#if card.stable}
            <span class="ef-badge ef-badge--ok"><CheckCircle2 size={11} />稳态</span>
          {:else}
            <span class="ef-badge ef-badge--warn"><AlertTriangle size={11} />注意心情</span>
          {/if}
        </div>
        <div class="sb-head-right">
          <div class="sb-hour-ctrl tabular-nums">
            <button type="button" class="sb-step" disabled={card.hour <= 1} aria-label="减少 A 班时长" onclick={() => onChangeHour(card.roomKey, card.hour - 1)}>
              <Minus size={11} />
            </button>
            <span>{card.hour}h / {24 - card.hour}h</span>
            <button type="button" class="sb-step" disabled={card.hour >= 23} aria-label="增加 A 班时长" onclick={() => onChangeHour(card.roomKey, card.hour + 1)}>
              <Plus size={11} />
            </button>
            <button type="button" class={["sb-step", hrLocked && "is-locked"]} aria-label="锁定换班时长" onclick={() => onToggleHourLock(card.roomKey, card.hour)}>
              {#if hrLocked}<Lock size={11} />{:else}<Unlock size={11} />{/if}
            </button>
          </div>
          <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost" title="查看心情曲线" onclick={() => onInspectRoomCurve(card.roomKey)}>
            <Activity size={13} />
          </button>
        </div>
      </header>

      <div class="sb-shifts">
        {#each [["A", card.a], ["B", card.b]] as const as [shift, members] (shift)}
          <div class="sb-shift">
            <div class="sb-shift-lbl">
              <i style:background={shift === "A" ? "var(--shift-a)" : "var(--shift-b)"}></i>
              <span>{shift} 班（{shift === "A" ? card.hour : 24 - card.hour}h）</span>
            </div>
            <div class="sb-members">
              {#each members as name (`${card.roomKey}-${shift}-${name}`)}
                {const slotKey = $derived(`${card.roomKey}-${shift}-${name}`)}
                {const op = $derived(CATALOG_BY_NAME.get(name))}
                {const locked = $derived(isOpLocked(card.roomKey, shift, name))}
                {const changed = $derived(isChanged(card.roomKey, shift, name))}
                {const tag = $derived(op ? operatorRoomTag(op, card.roomKey, card.category === "center" ? undefined : card.category) : "—")}
                <div
                  data-testid="dijiang-slot-{slotKey}"
                  class={["sb-slot", locked && "is-locked", changed && "is-changed", dropKey === slotKey && "ef-drop-active"]}
                  {@attach efDropZone({
                    accept: (p): p is DijiangOperatorDragPayload => p.channel === "dijiang-operator" && p.operatorName !== name,
                    onStateChange: ({ isOver }) => (dropKey = isOver ? slotKey : null),
                    onDrop: (p) => onSwapOperator(card.roomKey, shift, name, p.operatorName),
                  })}
                >
                  {#if changed}
                    <span class="sb-chip-flag">换入</span>
                  {/if}
                  <span
                    class="sb-grip"
                    title="拖动与其他班次干员互换"
                    {@attach efDraggable({
                      payload: () => ({ channel: "dijiang-operator", operatorName: name, fromRoomKey: card.roomKey, fromShift: shift }),
                      ghost: { kind: "pill", badge: `${card.label}${shift}`, label: name },
                    })}
                  >
                    <GripVertical size={13} />
                  </span>

                  <ResponsivePopover
                    open={openMenuKey === slotKey}
                    title="替换干员 {name}"
                    scrollable={false}
                    panelClass="sb-pop"
                    onClose={() => { if (openMenuKey === slotKey) openMenuKey = null; }}
                  >
                    {#snippet trigger({ props })}
                      <button
                        {...props}
                        type="button"
                        class="sb-pick-btn"
                        onclick={() => {
                          menuQuery = "";
                          openMenuKey = openMenuKey === slotKey ? null : slotKey;
                        }}
                      >
                        <div class="sb-av">
                          <OperatorAvatar {name} size="md" />
                          <span class="sb-av-r" style:background={rarityColorVar(op?.rarity ?? 4)}></span>
                        </div>
                        <div class="sb-op-meta">
                          <div class="ef-trunc sb-op-name">{name}</div>
                          <div class="ef-trunc sb-op-tag">{tag}</div>
                        </div>
                      </button>
                    {/snippet}

                    <div class="sb-pop-head">
                      <button type="button" class="ef-btn ef-btn--xs sb-inspect-btn" onclick={() => { openMenuKey = null; account.inspectOperator(name); }}>
                        <span>查看「{name}」技能与能力</span><span>图鉴</span>
                      </button>
                      <SearchInput bind:value={menuQuery} allowClear placeholder="搜索替换干员..." />
                    </div>
                    <div class="sb-pop-list">
                      {#each filteredCandidates as cand (cand)}
                        {const loc = $derived(assignedLocation.get(cand))}
                        <button
                          type="button"
                          class={["ef-menu-item", cand === name && "is-selected"]}
                          onclick={() => {
                            openMenuKey = null;
                            onSwapOperator(card.roomKey, shift, name, cand);
                          }}
                        >
                          <span class="sb-cand">
                            <OperatorAvatar name={cand} size="sm" />
                            <span class="ef-trunc">{cand}</span>
                          </span>
                          {#if cand === name}
                            <Check size={13} color="var(--accent)" />
                          {:else if loc}
                            <span class="sb-loc">{loc}</span>
                          {/if}
                        </button>
                      {/each}
                    </div>
                  </ResponsivePopover>

                  <button
                    type="button"
                    class={["sb-lock-btn", locked && "is-locked"]}
                    aria-pressed={locked}
                    aria-label={locked ? "取消锁定" : "锁定干员"}
                    onclick={() => onToggleOperatorLock(card.roomKey, shift, name)}
                  >
                    {#if locked}<Lock size={12} />{:else}<Unlock size={12} />{/if}
                  </button>
                </div>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    </article>
  {/each}
</section>

<style>
  .sb-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1280px) { .sb-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .sb-card { overflow: hidden; }
  .sb-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.625rem 0.875rem; border-bottom: 1px solid var(--border-subtle); background: var(--surface-raised);
  }
  .sb-head-left, .sb-head-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .sb-head h3 { margin: 0; font-size: 0.8125rem; font-weight: 700; }
  .sb-dot { width: 8px; height: 8px; border-radius: 999px; flex-shrink: 0; }
  .sb-hour-ctrl {
    display: inline-flex; align-items: center; gap: 2px; height: 1.5rem; padding: 0 2px;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    font-size: 0.6875rem; font-weight: 600;
  }
  .sb-step {
    display: inline-flex; align-items: center; justify-content: center;
    width: 1.25rem; height: 1.25rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted);
  }
  .sb-step:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .sb-step.is-locked { color: var(--accent); }
  .sb-shifts { display: grid; grid-template-columns: 1fr; gap: 0.625rem; padding: 0.75rem 0.875rem; }
  @media (min-width: 640px) { .sb-shifts { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .sb-shift { display: flex; flex-direction: column; gap: 0.375rem; }
  .sb-shift-lbl { display: inline-flex; align-items: center; gap: 0.35rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .sb-shift-lbl i { width: 7px; height: 7px; border-radius: 999px; display: inline-block; }
  .sb-members { display: flex; flex-direction: column; gap: 0.35rem; }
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
  .sb-grip { display: inline-flex; color: var(--ink-muted); cursor: grab; opacity: 0.65; flex-shrink: 0; }
  .sb-grip:hover { opacity: 1; color: var(--ink); }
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
  :global(.sb-pop) { width: 264px; max-height: 340px; padding: 0; }
  .sb-pop-head { display: flex; flex-direction: column; gap: 0.375rem; padding: 0.5rem; border-bottom: 1px solid var(--border-subtle); flex-shrink: 0; }
  .sb-inspect-btn { width: 100%; justify-content: space-between; }
  .sb-pop-list { flex: 1; min-height: 0; overflow-y: auto; padding: 0.25rem; }
  .sb-cand { display: inline-flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .sb-loc { font-size: 0.625rem; color: var(--ink-muted); flex-shrink: 0; }
</style>
