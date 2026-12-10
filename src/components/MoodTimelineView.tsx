import { useMemo, useState } from "react";
import type { CenterResult, OperatorMoodCurve, RoomResult } from "../lib/types";
import { OperatorAvatar } from "./OperatorAvatar";

interface MoodTimelineViewProps {
  center: CenterResult;
  rooms: RoomResult[];
  selectedRoomKey: string;
  onSelectRoomKey: (key: string) => void;
}

const LINE_COLORS = [
  "#0284c7",
  "#0d9488",
  "#4f46e5",
  "#d97706",
  "#dc2626",
  "#9333ea",
];

function sampleCurveAt(curve: OperatorMoodCurve, t: number): number {
  const pts = curve.keyframes;
  if (!pts.length) return 1;
  if (t <= pts[0].t) return pts[0].mood;
  if (t >= pts[pts.length - 1].t) return pts[pts.length - 1].mood;
  for (let i = 1; i < pts.length; i++) {
    if (t <= pts[i].t) {
      const p0 = pts[i - 1];
      const p1 = pts[i];
      const dt = p1.t - p0.t;
      if (dt < 1e-6) return p1.mood;
      const ratio = (t - p0.t) / dt;
      return p0.mood + (p1.mood - p0.mood) * ratio;
    }
  }
  return pts[pts.length - 1].mood;
}

export function MoodTimelineView({
  center,
  rooms,
  selectedRoomKey,
  onSelectRoomKey,
}: MoodTimelineViewProps) {
  const [hoverHour, setHoverHour] = useState<number | null>(null);

  const roomTabs = useMemo(
    () => [
      {
        key: "center",
        label: "总控中枢",
        hour: center.hour,
        a: center.a,
        b: center.b,
        curves: center.mood_curves,
      },
      ...rooms.map((r) => ({
        key: r.room_key,
        label: r.label,
        hour: r.hour,
        a: r.a,
        b: r.b,
        curves: r.mood_curves,
      })),
    ],
    [center, rooms]
  );

  const active = roomTabs.find((t) => t.key === selectedRoomKey) ?? roomTabs[0];

  // SVG chart dimensions
  const width = 760;
  const height = 270;
  const padL = 44;
  const padR = 16;
  const padT = 16;
  const padB = 30;
  const innerW = width - padL - padR;
  const innerH = height - padT - padB;

  const xOf = (t: number) => padL + (t / 24) * innerW;
  const yOf = (mood: number) => padT + (1 - Math.max(0, Math.min(1, mood))) * innerH;

  const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const relX = ((e.clientX - rect.left) / rect.width) * width;
    const hr = ((relX - padL) / innerW) * 24;
    if (hr >= 0 && hr <= 24) {
      setHoverHour(Math.round(hr * 4) / 4);
    } else {
      setHoverHour(null);
    }
  };

  return (
    <div className="space-y-4">
      {/* 24h Shift Gantt Overview */}
      <section className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-5 py-3">
          <h3 className="text-[13px] font-semibold text-[var(--ink)]">24 小时全舱班次总览</h3>
          <div className="flex items-center gap-3 text-xs text-[var(--ink-muted)]">
            <span className="inline-flex items-center gap-1.5">
              <span className="h-2 w-2 rounded-full bg-[var(--shift-a)]" />A 班
            </span>
            <span className="inline-flex items-center gap-1.5">
              <span className="h-2 w-2 rounded-full bg-[var(--shift-b)]" />B 班
            </span>
          </div>
        </div>

        <div className="p-4">
        <div className="space-y-2">
          {roomTabs.map((item) => {
            const isSelected = item.key === active.key;
            const aPct = (item.hour / 24) * 100;
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => onSelectRoomKey(item.key)}
                className={`flex w-full items-center gap-3 rounded-md border px-2.5 py-1.5 text-left transition-colors ${
                  isSelected
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]"
                    : "border-transparent hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <span className="w-16 shrink-0 text-xs font-medium text-[var(--ink)]">
                  {item.label}
                </span>
                <div className="relative flex h-7 flex-1 overflow-hidden rounded bg-[var(--surface-subtle)] border border-[var(--border)]">
                  <div
                    style={{ width: `${aPct}%` }}
                    className="flex items-center justify-center gap-1 overflow-hidden px-1 bg-[var(--shift-a)]/20 border-r border-[var(--shift-a)] text-[11px] font-medium tabular-nums text-[var(--ink)]"
                  >
                    <span className="shrink-0">A {item.hour}h</span>
                    <span className="hidden sm:inline-flex items-center gap-0.5 overflow-hidden">
                      {item.a.map((n) => (
                        <OperatorAvatar key={n} name={n} size="xs" />
                      ))}
                    </span>
                  </div>
                  <div
                    style={{ width: `${100 - aPct}%` }}
                    className="flex items-center justify-center gap-1 overflow-hidden px-1 bg-[var(--shift-b)]/20 text-[11px] font-medium tabular-nums text-[var(--ink)]"
                  >
                    <span className="shrink-0">B {24 - item.hour}h</span>
                    <span className="hidden sm:inline-flex items-center gap-0.5 overflow-hidden">
                      {item.b.map((n) => (
                        <OperatorAvatar key={n} name={n} size="xs" />
                      ))}
                    </span>
                  </div>
                </div>
                <span className="w-12 shrink-0 text-right text-xs tabular-nums text-[var(--ink-muted)]">
                  {item.hour}:00 换
                </span>
              </button>
            );
          })}
        </div>

        {/* Control center recovery timeline strip */}
        <div className="mt-3 pt-3 border-t border-[var(--border-subtle)]">
          <div className="mb-1.5 flex items-center justify-between text-xs text-[var(--ink-muted)]">
            <span>中枢全员恢复速率分段</span>
            <span className="tabular-nums">基础 12%/h</span>
          </div>
          <div className="flex h-5 w-full overflow-hidden rounded-sm border border-[var(--border)]">
            {center.timeline.map((seg, i) => {
              const pct = ((seg.t1 - seg.t0) / 24) * 100;
              return (
                <div
                  key={i}
                  style={{ width: `${pct}%` }}
                  title={`${seg.t0.toFixed(1)}h – ${seg.t1.toFixed(1)}h: ${(seg.recovery_rate * 100).toFixed(2)}%/h`}
                  className={`flex items-center justify-center text-[10px] font-medium tabular-nums border-r last:border-r-0 border-[var(--border)] ${
                    seg.recovery_bonus > 0
                      ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                      : "bg-[var(--surface-subtle)] text-[var(--ink-muted)]"
                  }`}
                >
                  {(seg.recovery_rate * 100).toFixed(1)}%/h
                </div>
              );
            })}
          </div>
        </div>
        </div>
      </section>

      {/* Interactive Hour-by-Hour Mood Curve */}
      <section className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface)]">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-5 py-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {roomTabs.map((tab) => (
              <button
                key={tab.key}
                type="button"
                onClick={() => onSelectRoomKey(tab.key)}
                className={`rounded-sm px-2.5 py-1 text-xs font-medium transition-colors ${
                  tab.key === active.key
                    ? "bg-[var(--ink)] text-[var(--surface)]"
                    : "bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {tab.label}
              </button>
            ))}
          </div>
          <span className="text-xs tabular-nums text-[var(--ink-muted)]">
            {hoverHour !== null ? `当前时刻：${hoverHour.toFixed(2)}h` : "悬停曲线查看逐刻心情"}
          </span>
        </div>

        <div className="p-4">

        <div className="w-full overflow-x-auto">
          <svg
            viewBox={`0 0 ${width} ${height}`}
            className="w-full min-w-[520px] select-none"
            onMouseMove={handleMouseMove}
            onMouseLeave={() => setHoverHour(null)}
          >
            {/* Shift A & B background bands */}
            <rect
              x={xOf(0)}
              y={padT}
              width={xOf(active.hour) - xOf(0)}
              height={innerH}
              fill="var(--shift-a)"
              opacity={0.05}
            />
            <rect
              x={xOf(active.hour)}
              y={padT}
              width={xOf(24) - xOf(active.hour)}
              height={innerH}
              fill="var(--shift-b)"
              opacity={0.05}
            />

            {/* Y gridlines */}
            {[0, 0.25, 0.5, 0.7, 1.0].map((v) => {
              const y = yOf(v);
              const isAssistLine = v === 0.7;
              return (
                <g key={v}>
                  <line
                    x1={padL}
                    x2={width - padR}
                    y1={y}
                    y2={y}
                    stroke={isAssistLine ? "var(--accent)" : "var(--border)"}
                    strokeDasharray={isAssistLine ? "4 3" : undefined}
                    strokeWidth={1}
                  />
                  <text
                    x={padL - 6}
                    y={y + 3.5}
                    textAnchor="end"
                    fontSize={10}
                    fill={isAssistLine ? "var(--accent)" : "var(--ink-muted)"}
                  >
                    {Math.round(v * 100)}%
                  </text>
                </g>
              );
            })}

            {/* X gridlines every 3h */}
            {[0, 3, 6, 9, 12, 15, 18, 21, 24].map((hr) => {
              const x = xOf(hr);
              return (
                <g key={hr}>
                  <line
                    x1={x}
                    x2={x}
                    y1={padT}
                    y2={height - padB}
                    stroke="var(--border)"
                    strokeWidth={0.75}
                    opacity={0.6}
                  />
                  <text
                    x={x}
                    y={height - 10}
                    textAnchor="middle"
                    fontSize={10}
                    fill="var(--ink-muted)"
                  >
                    {hr}h
                  </text>
                </g>
              );
            })}

            {/* Handover vertical marker */}
            <line
              x1={xOf(active.hour)}
              x2={xOf(active.hour)}
              y1={padT}
              y2={height - padB}
              stroke="var(--ink)"
              strokeDasharray="3 3"
              strokeWidth={1.25}
              opacity={0.45}
            />

            {/* Mood polylines */}
            {active.curves.map((curve, idx) => {
              const color = LINE_COLORS[idx % LINE_COLORS.length];
              const d = curve.keyframes
                .map((pt, i) => `${i === 0 ? "M" : "L"}${xOf(pt.t).toFixed(1)},${yOf(pt.mood).toFixed(1)}`)
                .join(" ");
              return (
                <g key={`${curve.shift}-${curve.operator_name}`}>
                  <path
                    d={d}
                    fill="none"
                    stroke={color}
                    strokeWidth={2}
                    strokeDasharray={curve.shift === "B" ? "6 3" : undefined}
                  />
                  {curve.assist_hour !== null && (
                    <circle
                      cx={xOf(curve.assist_hour)}
                      cy={yOf(sampleCurveAt(curve, curve.assist_hour))}
                      r={4}
                      fill="var(--accent)"
                      stroke="var(--surface)"
                      strokeWidth={1.5}
                    />
                  )}
                  {curve.leave_hour !== null && (
                    <circle
                      cx={xOf(curve.leave_hour)}
                      cy={yOf(0)}
                      r={4}
                      fill="var(--danger)"
                      stroke="var(--surface)"
                      strokeWidth={1.5}
                    />
                  )}
                </g>
              );
            })}

            {/* Hover crosshair */}
            {hoverHour !== null && (
              <g>
                <line
                  x1={xOf(hoverHour)}
                  x2={xOf(hoverHour)}
                  y1={padT}
                  y2={height - padB}
                  stroke="var(--ink)"
                  strokeWidth={1}
                  opacity={0.7}
                />
                {active.curves.map((curve, idx) => {
                  const m = sampleCurveAt(curve, hoverHour);
                  return (
                    <circle
                      key={`hover-${curve.operator_name}`}
                      cx={xOf(hoverHour)}
                      cy={yOf(m)}
                      r={3.5}
                      fill={LINE_COLORS[idx % LINE_COLORS.length]}
                      stroke="var(--surface)"
                      strokeWidth={1.5}
                    />
                  );
                })}
              </g>
            )}
          </svg>
        </div>

        {/* Operator mood telemetry table */}
        <div className="mt-3 overflow-x-auto">
          <table className="w-full text-xs border-collapse">
            <thead>
              <tr className="border-b border-[var(--border)] text-[var(--ink-muted)]">
                <th className="py-1.5 text-left font-medium">干员</th>
                <th className="py-1.5 text-left font-medium">班次</th>
                <th className="py-1.5 text-right font-medium">
                  {hoverHour !== null ? `${hoverHour.toFixed(2)}h 心情` : "0h 心情"}
                </th>
                <th className="py-1.5 text-right font-medium">最低心情</th>
                <th className="py-1.5 text-right font-medium">好友助力注入</th>
                <th className="py-1.5 text-right font-medium">状态</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border)] tabular-nums">
              {active.curves.map((curve, idx) => {
                const color = LINE_COLORS[idx % LINE_COLORS.length];
                const curVal =
                  hoverHour !== null ? sampleCurveAt(curve, hoverHour) : curve.start_mood;
                return (
                  <tr key={`${curve.shift}-${curve.operator_name}`}>
                    <td className="py-2 font-medium text-[var(--ink)]">
                      <span className="inline-flex items-center gap-2">
                        <OperatorAvatar name={curve.operator_name} size="sm" />
                        <span>{curve.operator_name}</span>
                      </span>
                    </td>
                    <td className="py-2 text-[var(--ink-muted)]">
                      <span className="inline-flex items-center gap-2">
                        <svg
                          width="18"
                          height="6"
                          viewBox="0 0 18 6"
                          aria-hidden="true"
                          className="shrink-0"
                        >
                          <line
                            x1="0"
                            y1="3"
                            x2="18"
                            y2="3"
                            stroke={color}
                            strokeWidth="2"
                            strokeDasharray={curve.shift === "B" ? "4 2.5" : undefined}
                          />
                        </svg>
                        <span>{curve.shift} 班</span>
                      </span>
                    </td>
                    <td className="py-1.5 text-right font-semibold text-[var(--ink)]">
                      {(curVal * 100).toFixed(1)}%
                    </td>
                    <td className="py-1.5 text-right text-[var(--ink)]">
                      {(curve.min_mood * 100).toFixed(1)}%
                    </td>
                    <td className="py-1.5 text-right text-[var(--ink-muted)]">
                      {curve.assist_hour !== null ? `+30% @ ${curve.assist_hour.toFixed(1)}h` : "—"}
                    </td>
                    <td className="py-1.5 text-right">
                      {curve.burned_out ? (
                        <span className="text-[var(--warn)] font-medium">
                          满耗下班 ({curve.leave_hour?.toFixed(1)}h)
                        </span>
                      ) : (
                        <span className="text-[var(--ok)] font-medium">全程在岗</span>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        </div>
      </section>
    </div>
  );
}
