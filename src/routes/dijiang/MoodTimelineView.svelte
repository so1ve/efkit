<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import type {
    DijiangCenterResult,
    DijiangMoodCurve,
    DijiangRoomResult,
    MoodState,
    RoomKey,
  } from "#lib/domains/dijiang/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { formatDijiangRoom, formatMoodState } from "#lib/i18n/dijiang";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";

  let {
    center,
    rooms,
    selectedRoomKey,
    onSelectRoomKey,
  }: {
    center: DijiangCenterResult;
    rooms: DijiangRoomResult[];
    selectedRoomKey: RoomKey;
    onSelectRoomKey: (key: RoomKey) => void;
  } = $props();

  const LINE_COLORS = ["#0284c7", "#0d9488", "#4f46e5", "#d97706", "#dc2626", "#9333ea"];
  let hoverHour = $state<number | null>(null);

  function sampleAt(curve: DijiangMoodCurve, t: number): { mood: number; state: MoodState } {
    const pts = curve.keyframes;
    if (!pts.length) return { mood: 1, state: "working" };
    if (t <= pts[0].t) return { mood: pts[0].mood, state: pts[0].state };
    if (t >= pts[pts.length - 1].t) {
      const last = pts[pts.length - 1];
      return { mood: last.mood, state: last.state };
    }
    for (let i = 1; i < pts.length; i++) {
      if (t <= pts[i].t) {
        const p0 = pts[i - 1];
        const p1 = pts[i];
        const dt = p1.t - p0.t;
        const mood = dt < 1e-6 ? p1.mood : p0.mood + (p1.mood - p0.mood) * ((t - p0.t) / dt);
        const state: MoodState =
          Math.abs(t - p0.t) < 1e-3
            ? p0.state
            : p1.state === "assist" && Math.abs(t - p1.t) > 0.15
              ? p0.state
              : p1.state;
        return { mood, state };
      }
    }
    const last = pts[pts.length - 1];
    return { mood: last.mood, state: last.state };
  }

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

  function buildPath(curve: DijiangMoodCurve): string {
    return curve.keyframes
      .map((p, i) => `${i === 0 ? "M" : "L"}${xOf(p.t).toFixed(1)},${yOf(p.mood).toFixed(1)}`)
      .join(" ");
  }

  function onMouseMove(e: MouseEvent) {
    const svg = e.currentTarget as SVGSVGElement;
    const rect = svg.getBoundingClientRect();
    const relX = ((e.clientX - rect.left) / rect.width) * width;
    const hr = ((relX - padL) / innerW) * 24;
    hoverHour = hr >= 0 && hr <= 24 ? Math.round(hr * 4) / 4 : null;
  }
</script>

<div class="mt-wrap">
  <section class="ef-panel ef-panel--clip">
    <div class="ef-panel-head">
      <h3>24 小时全舱班次总览</h3>
      <div class="mt-legend">
        <span><i style:background="var(--shift-a)"></i>A 班</span>
        <span><i style:background="var(--shift-b)"></i>B 班</span>
      </div>
    </div>
    <div class="mt-gantt">
      {#each roomTabs as item (item.key)}
        {const aPct = $derived((item.hour / 24) * 100)}
        <button
          type="button"
          class={["mt-gantt-row", item.key === active.key && "is-sel"]}
          onclick={() => onSelectRoomKey(item.key)}
        >
          <span class="mt-room-lbl">{item.label}</span>
          <div class="mt-track">
            <div class="mt-seg mt-seg--a" style:width="{aPct}%">
              <span>A {item.hour}h</span>
              <span class="mt-avatars">
                {#each item.a as n (n)}<OperatorAvatar name={n} size="xs" />{/each}
              </span>
            </div>
            <div class="mt-seg mt-seg--b" style:width="{100 - aPct}%">
              <span>B {24 - item.hour}h</span>
              <span class="mt-avatars">
                {#each item.b as n (n)}<OperatorAvatar name={n} size="xs" />{/each}
              </span>
            </div>
          </div>
          <span class="mt-hour-lbl tabular-nums">{item.hour}:00 换</span>
        </button>
      {/each}
    </div>
  </section>

  <section class="ef-panel ef-panel--clip">
    <div class="ef-panel-head">
      <h3>{active.label} 心情变化曲线</h3>
      <div class="mt-tabs">
        {#each roomTabs as t (t.key)}
          <button type="button" class={["mt-tab-btn", t.key === active.key && "is-sel"]} onclick={() => onSelectRoomKey(t.key)}>
            {t.label}
          </button>
        {/each}
      </div>
    </div>
    <div class="mt-chart-box">
      <svg viewBox="0 0 {width} {height}" class="mt-svg" role="img" aria-label="{active.label} 24小时心情曲线" onmousemove={onMouseMove} onmouseleave={() => (hoverHour = null)}>
        {#each [0, 0.25, 0.5, 0.75, 1] as y (y)}
          <line x1={padL} y1={yOf(y)} x2={width - padR} y2={yOf(y)} stroke="var(--border-subtle)" stroke-dasharray={y === 0 || y === 1 ? undefined : "3 3"} />
          <text x={padL - 8} y={yOf(y) + 4} text-anchor="end" font-size="10" fill="var(--ink-muted)">{Math.round(y * 100)}%</text>
        {/each}
        {#each [0, 4, 8, 12, 16, 20, 24] as hr (hr)}
          <line x1={xOf(hr)} y1={padT} x2={xOf(hr)} y2={height - padB} stroke="var(--border-subtle)" />
          <text x={xOf(hr)} y={height - 10} text-anchor="middle" font-size="10" fill="var(--ink-muted)">{hr}h</text>
        {/each}
        <line x1={xOf(active.hour)} y1={padT} x2={xOf(active.hour)} y2={height - padB} stroke="var(--accent)" stroke-dasharray="4 3" stroke-width="1.5" />
        {#each active.curves as curve, idx (curve.operator_id)}
          <path d={buildPath(curve)} fill="none" stroke={LINE_COLORS[idx % LINE_COLORS.length]} stroke-width="2" />
        {/each}
        {#if hoverHour !== null}
          <line x1={xOf(hoverHour)} y1={padT} x2={xOf(hoverHour)} y2={height - padB} stroke="var(--ink-muted)" stroke-width="1" />
          {#each active.curves as curve, idx (curve.operator_id)}
            {const pt = $derived(sampleAt(curve, hoverHour))}
            <circle cx={xOf(hoverHour)} cy={yOf(pt.mood)} r="3.5" fill={LINE_COLORS[idx % LINE_COLORS.length]}>
              <title>{OPERATOR_META[curve.operator_id].name} {hoverHour.toFixed(2)}h {Math.round(pt.mood * 100)}% {formatMoodState(pt.state)}</title>
            </circle>
          {/each}
        {/if}
      </svg>

      <div class="mt-curve-legend">
        {#each active.curves as curve, idx (curve.operator_id)}
          {const pt = $derived(hoverHour !== null ? sampleAt(curve, hoverHour) : null)}
          <div
            class="mt-curve-chip tabular-nums"
            title={pt ? `${OPERATOR_META[curve.operator_id].name} ${formatMoodState(pt.state)}` : curve.burned_out ? formatMoodState("burnout") : undefined}
          >
            <span class="mt-line-dot" style:background={LINE_COLORS[idx % LINE_COLORS.length]}></span>
            <OperatorAvatar name={curve.operator_id} size="xs" />
            <span>{OPERATOR_META[curve.operator_id].name}</span>
            <span class="mt-muted">
              {#if pt && hoverHour !== null}
                {hoverHour.toFixed(2)}h: {Math.round(pt.mood * 100)}% {formatMoodState(pt.state)}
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
  .mt-legend i { width: 8px; height: 8px; border-radius: 999px; display: inline-block; }
  .mt-gantt { padding: 0.875rem; display: flex; flex-direction: column; gap: 0.45rem; }
  .mt-gantt-row {
    display: flex; align-items: center; gap: 0.75rem; width: 100%;
    padding: 0.35rem 0.625rem; border-radius: 6px; border: 1px solid transparent;
    background: transparent; text-align: left;
  }
  .mt-gantt-row:hover { background: var(--surface-subtle); }
  .mt-gantt-row.is-sel { border-color: var(--accent); background: var(--accent-bg); }
  .mt-room-lbl { width: 4.5rem; flex-shrink: 0; font-size: 0.75rem; font-weight: 500; }
  .mt-track { display: flex; flex: 1; height: 1.75rem; border-radius: 4px; border: 1px solid var(--border); overflow: hidden; background: var(--surface-subtle); }
  .mt-seg { display: flex; align-items: center; justify-content: center; gap: 0.25rem; padding: 0 0.25rem; font-size: 0.6875rem; font-weight: 500; overflow: hidden; }
  .mt-seg--a { background: color-mix(in srgb, var(--shift-a) 22%, transparent); border-right: 1px solid var(--shift-a); }
  .mt-seg--b { background: color-mix(in srgb, var(--shift-b) 22%, transparent); }
  .mt-avatars { display: none; align-items: center; gap: 2px; }
  @media (min-width: 640px) { .mt-avatars { display: inline-flex; } }
  .mt-hour-lbl { width: 3.2rem; text-align: right; flex-shrink: 0; font-size: 0.72rem; color: var(--ink-muted); }
  .mt-tabs { display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .mt-tab-btn { padding: 0.2rem 0.5rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); color: var(--ink-muted); font-size: 0.7rem; }
  .mt-tab-btn.is-sel { background: var(--ink); border-color: var(--ink); color: var(--surface); }
  .mt-chart-box { padding: 1rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .mt-svg { width: 100%; height: auto; display: block; }
  .mt-curve-legend { display: flex; flex-wrap: wrap; gap: 0.375rem; }
  .mt-curve-chip { display: inline-flex; align-items: center; gap: 0.3rem; padding: 0.2rem 0.5rem; border-radius: 4px; background: var(--surface-subtle); font-size: 0.7rem; }
  .mt-line-dot { width: 8px; height: 3px; border-radius: 2px; }
  .mt-muted { color: var(--ink-muted); }
</style>
