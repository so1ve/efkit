<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import { sampleMoodCurveAt } from "#lib/domains/dijiang/mood";
  import {
    formatClockTime,
    getRoomShiftTimes,
  } from "#lib/domains/dijiang/shift-time";
  import type {
    CenterResult,
    OperatorMoodCurve,
    RoomKey,
    RoomResult,
  } from "#lib/domains/dijiang/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { formatDijiangRoom, formatMoodState } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";

  let {
    center,
    rooms,
    selectedRoomKey,
    onSelectRoomKey,
  }: {
    center: CenterResult;
    rooms: RoomResult[];
    selectedRoomKey: RoomKey;
    onSelectRoomKey: (key: RoomKey) => void;
  } = $props();

  const LINE_COLORS = [
    "var(--chart-1)",
    "var(--chart-2)",
    "var(--chart-3)",
    "var(--chart-4)",
    "var(--chart-5)",
    "var(--chart-6)",
  ] as const;
  let hoverHour = $state<number | null>(null);
  const startHour = $derived(dijiangStore.shiftStartHour);

  const roomTabs = $derived([
    {
      key: "control_center" as RoomKey,
      label: formatDijiangRoom("control_center"),
      hour: center.hour,
      a: center.a,
      b: center.b,
      curves: center.mood_curves,
    },
    ...rooms.map((r) => ({
      key: r.room_key,
      label: formatDijiangRoom(r.room_key),
      hour: r.hour,
      a: r.a,
      b: r.b,
      curves: r.mood_curves,
    })),
  ]);
  const active = $derived(roomTabs.find((t) => t.key === selectedRoomKey) ?? roomTabs[0]);

  const width = 760, height = 270, padL = 44, padR = 16, padT = 16, padB = 30;
  const innerW = width - padL - padR;
  const innerH = height - padT - padB;
  const xOf = (t: number) => padL + (t / 24) * innerW;
  const yOf = (m: number) => padT + (1 - clamp(m, 0, 1)) * innerH;

  function buildPath(curve: OperatorMoodCurve): string {
    return curve.keyframes
      .map((p, i) => `${i === 0 ? "M" : "L"}${xOf(p.t).toFixed(1)},${yOf(p.mood).toFixed(1)}`)
      .join(" ");
  }

  function updateHoverFromPointer(e: PointerEvent & { currentTarget: SVGSVGElement }) {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const relX = ((e.clientX - rect.left) / rect.width) * width;
    const hr = ((relX - padL) / innerW) * 24;
    hoverHour = hr >= 0 && hr <= 24 ? Math.round(hr * 4) / 4 : null;
  }

  function handlePointerMove(e: PointerEvent & { currentTarget: SVGSVGElement }) {
    if (e.pointerType !== "mouse" && e.buttons === 0 && e.pressure === 0) return;
    updateHoverFromPointer(e);
  }

  function handlePointerLeave(e: PointerEvent) {
    if (e.pointerType === "mouse") hoverHour = null;
  }
</script>

<div class="mt-wrap">
  <section class="ef-panel ef-panel--clip">
    <div class="ef-panel-head">
      <h3>24 小时全舱班次总览</h3>
      <div class="mt-legend">
        <span><span class="mt-legend-dot" style:background="var(--shift-a)"></span>A 班</span>
        <span><span class="mt-legend-dot" style:background="var(--shift-b)"></span>B 班</span>
      </div>
    </div>
    <div class="mt-gantt">
      {#each roomTabs as item (item.key)}
        {const aPct = $derived((item.hour / 24) * 100)}
        {const isSelected = $derived(item.key === active.key)}
        {const times = $derived(getRoomShiftTimes(startHour, item.hour))}
        <button
          type="button"
          aria-pressed={isSelected}
          class={["mt-gantt-row", isSelected && "is-sel"]}
          onclick={() => onSelectRoomKey(item.key)}
        >
          <span class="mt-room-lbl">{item.label}</span>
          <div class="mt-track">
            <div
              class="mt-seg mt-seg--a"
              style:width="{aPct}%"
              title="A 班 {times.shiftA.range}（{times.shiftA.duration}h）"
            >
              {#if aPct >= 34}
                <span class="mt-seg-range tabular-nums">{times.shiftA.range}</span>
                <span class="mt-seg-short tabular-nums">A {item.hour}h</span>
              {:else if aPct >= 22}
                <span class="tabular-nums">A {item.hour}h</span>
              {:else}
                <span class="tabular-nums">{item.hour}h</span>
              {/if}
              <span class="mt-avatars">
                {#each item.a as n (n)}<OperatorAvatar name={n} size="xs" />{/each}
              </span>
            </div>
            <div
              class="mt-seg mt-seg--b"
              style:width="{100 - aPct}%"
              title="B 班 {times.shiftB.range}（{times.shiftB.duration}h）"
            >
              {#if 100 - aPct >= 34}
                <span class="mt-seg-range tabular-nums">{times.shiftB.range}</span>
                <span class="mt-seg-short tabular-nums">B {24 - item.hour}h</span>
              {:else if 100 - aPct >= 22}
                <span class="tabular-nums">B {24 - item.hour}h</span>
              {:else}
                <span class="tabular-nums">{24 - item.hour}h</span>
              {/if}
              <span class="mt-avatars">
                {#each item.b as n (n)}<OperatorAvatar name={n} size="xs" />{/each}
              </span>
            </div>
          </div>
          <span class="mt-hour-lbl tabular-nums">{times.swapClock} 换</span>
        </button>
      {/each}
    </div>
  </section>

  <section class="ef-panel ef-panel--clip">
    <div class="ef-panel-head">
      <h3>{active.label} 心情变化曲线</h3>
      <SegmentedControl
        value={active.key}
        options={roomTabs.map((t) => ({ value: t.key, label: t.label }))}
        ariaLabel="切换舱室心情曲线"
        onchange={onSelectRoomKey}
      />
    </div>
    <div class="mt-chart-box">
      <div class="mt-svg-scroll">
        <svg
          viewBox="0 0 {width} {height}"
          class="mt-svg"
          role="img"
          aria-label="{active.label} 24小时心情曲线"
          onpointerdown={updateHoverFromPointer}
          onpointermove={handlePointerMove}
          onpointerleave={handlePointerLeave}
        >
          {#each [0, 0.25, 0.5, 0.75, 1] as y (y)}
            <line x1={padL} y1={yOf(y)} x2={width - padR} y2={yOf(y)} stroke="var(--border-subtle)" stroke-dasharray={y === 0 || y === 1 ? undefined : "3 3"} />
            <text x={padL - 8} y={yOf(y) + 4} text-anchor="end" font-size="11" fill="var(--ink-muted)">{Math.round(y * 100)}%</text>
          {/each}
          {#each [0, 4, 8, 12, 16, 20, 24] as hr (hr)}
            <line x1={xOf(hr)} y1={padT} x2={xOf(hr)} y2={height - padB} stroke="var(--border-subtle)" />
            <text x={xOf(hr)} y={height - 10} text-anchor="middle" font-size="11" fill="var(--ink-muted)">{formatClockTime(hr, startHour)}</text>
          {/each}
          <line x1={xOf(active.hour)} y1={padT} x2={xOf(active.hour)} y2={height - padB} stroke="var(--accent)" stroke-dasharray="4 3" stroke-width="1.5" />
          {#each active.curves as curve, idx (`${curve.operator_id}-${curve.shift}`)}
            <path d={buildPath(curve)} fill="none" stroke={LINE_COLORS[idx % LINE_COLORS.length]} stroke-width="2" />
          {/each}
          {#if hoverHour !== null}
            {const hoverClock = $derived(formatClockTime(hoverHour, startHour))}
            <line x1={xOf(hoverHour)} y1={padT} x2={xOf(hoverHour)} y2={height - padB} stroke="var(--ink-muted)" stroke-width="1" />
            {#each active.curves as curve, idx (`${curve.operator_id}-${curve.shift}`)}
              {const pt = $derived(sampleMoodCurveAt(curve, hoverHour))}
              <circle cx={xOf(hoverHour)} cy={yOf(pt.mood)} r="3.5" fill={LINE_COLORS[idx % LINE_COLORS.length]}>
                <title>{OPERATOR_META[curve.operator_id].name} {hoverClock} {Math.round(pt.mood * 100)}% {formatMoodState(pt.state)}</title>
              </circle>
            {/each}
          {/if}
        </svg>
      </div>

      <div class="mt-curve-legend">
        {#each active.curves as curve, idx (`${curve.operator_id}-${curve.shift}`)}
          {const pt = $derived(hoverHour !== null ? sampleMoodCurveAt(curve, hoverHour) : null)}
          <div
            class="ef-badge mt-curve-chip tabular-nums"
            title={pt ? `${OPERATOR_META[curve.operator_id].name} ${formatMoodState(pt.state)}` : curve.burned_out ? formatMoodState("burnout") : undefined}
          >
            <span class="mt-line-dot" style:background={LINE_COLORS[idx % LINE_COLORS.length]}></span>
            <OperatorAvatar name={curve.operator_id} size="xs" />
            <span>{OPERATOR_META[curve.operator_id].name}</span>
            <span class="mt-muted">
              {#if pt && hoverHour !== null}
                {formatClockTime(hoverHour, startHour)} {Math.round(pt.mood * 100)}% {formatMoodState(pt.state)}
              {:else}
                最低 {Math.round(curve.min_mood * 100)}%{curve.burned_out ? ` (${formatMoodState("burnout")})` : ""}
              {/if}
            </span>
          </div>
        {/each}
      </div>
    </div>
  </section>
</div>

<style>
  .mt-wrap { display: flex; flex-direction: column; gap: 1rem; }
  .mt-legend { display: flex; gap: 0.75rem; font-size: 0.75rem; color: var(--ink-muted); }
  .mt-legend span { display: inline-flex; align-items: center; gap: 0.35rem; }
  .mt-legend-dot { width: 8px; height: 8px; border-radius: 999px; display: inline-block; flex-shrink: 0; }
  .mt-gantt { padding: 0.875rem; display: flex; flex-direction: column; gap: 0.45rem; }
  .mt-gantt-row {
    display: flex; align-items: center; gap: 0.75rem; width: 100%;
    padding: 0.35rem 0.625rem; border-radius: var(--radius-md); border: 1px solid transparent;
    background: transparent; text-align: left;
    transition: background-color var(--motion-fast) ease, border-color var(--motion-fast) ease;
  }
  .mt-gantt-row:hover { background: var(--surface-subtle); }
  .mt-gantt-row.is-sel { border-color: var(--accent); background: var(--accent-bg); }
  .mt-room-lbl { width: 4.5rem; flex-shrink: 0; font-size: 0.75rem; font-weight: 500; }
  .mt-track { display: flex; flex: 1; height: 1.75rem; border-radius: var(--radius-sm); border: 1px solid var(--border); overflow: hidden; background: var(--surface-subtle); }
  .mt-seg { display: flex; align-items: center; justify-content: center; gap: 0.25rem; padding: 0 0.25rem; font-size: 0.6875rem; font-weight: 500; overflow: hidden; white-space: nowrap; }
  .mt-seg-range { display: none; }
  .mt-seg-short { display: inline; }
  .mt-seg--a { background: color-mix(in srgb, var(--shift-a) 22%, transparent); border-right: 1px solid var(--shift-a); }
  .mt-seg--b { background: color-mix(in srgb, var(--shift-b) 22%, transparent); }
  .mt-avatars { display: none; align-items: center; gap: 2px; }
  @media (min-width: 640px) {
    .mt-seg-range { display: inline; }
    .mt-seg-short { display: none; }
    .mt-avatars { display: inline-flex; }
  }
  .mt-hour-lbl { min-width: 3.6rem; text-align: right; flex-shrink: 0; font-size: 0.72rem; color: var(--ink-muted); white-space: nowrap; }
  .mt-chart-box { padding: 1rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .mt-svg-scroll { width: 100%; overflow-x: auto; -webkit-overflow-scrolling: touch; }
  .mt-svg { width: 100%; min-width: 520px; height: auto; display: block; touch-action: pan-x pan-y; }
  .mt-curve-legend { display: flex; flex-wrap: wrap; gap: 0.375rem; }
  .mt-curve-chip { padding: 0.2rem 0.5rem; font-size: 0.7rem; font-weight: 500; color: var(--ink); }
  .mt-line-dot { width: 8px; height: 3px; border-radius: var(--radius-xs); flex-shrink: 0; }
  .mt-muted { color: var(--ink-muted); }
</style>
