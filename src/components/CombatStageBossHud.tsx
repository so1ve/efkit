import { useMemo } from "react";
import {
  OFFICIAL_INFLICTION_ICONS,
  resolveEnemyOfficialStatusTiles,
  type CombatElement,
  type PlaybackFrameSnapshot,
} from "../lib/combat";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { formatWan, SlashDivider } from "./OperatorControls";

function polarToCartesian(
  cx: number,
  cy: number,
  r: number,
  degFromTop: number
) {
  const rad = ((degFromTop - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

export function describeArcPath(
  cx: number,
  cy: number,
  r: number,
  startDeg: number,
  endDeg: number
): string {
  const clampedSpan = Math.max(0.5, Math.min(359.5, endDeg - startDeg));
  const start = polarToCartesian(cx, cy, r, startDeg);
  const end = polarToCartesian(cx, cy, r, startDeg + clampedSpan);
  const largeArc = clampedSpan <= 180 ? "0" : "1";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} 1 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}

const FOUR_ARC_SEGMENTS: ReadonlyArray<readonly [number, number]> = [
  [9, 81],
  [99, 171],
  [189, 261],
  [279, 351],
];

/**
 * Official Endfield 4-Arc Infliction / Armor Break Stack Ring next to Boss HP bar.
 */
function OfficialStackArcBadge({
  kind,
  stacks,
  isConsuming = false,
}: {
  kind: Exclude<CombatElement, "Physical"> | "Break";
  stacks: number;
  isConsuming?: boolean;
}) {
  const meta = OFFICIAL_INFLICTION_ICONS[kind];

  return (
    <div
      title={`${meta.label} ${stacks}层`}
      className={`relative inline-flex h-7.5 w-7.5 shrink-0 items-center justify-center transition-transform ${
        isConsuming ? "scale-118" : ""
      }`}
    >
      {isConsuming && (
        <span
          aria-hidden="true"
          style={{ borderColor: meta.accent }}
          className="pointer-events-none absolute inset-0 animate-ping rounded-full border-2 opacity-75"
        />
      )}
      <svg
        viewBox="0 0 32 32"
        className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
        aria-hidden="true"
      >
        {FOUR_ARC_SEGMENTS.map(([a0, a1], idx) => {
          const lit = idx < stacks;
          return (
            <path
              key={`arc-${idx}`}
              d={describeArcPath(16, 16, 13.8, a0, a1)}
              fill="none"
              stroke={lit ? "#ffffff" : "rgba(255, 255, 255, 0.2)"}
              strokeWidth={lit ? 2.6 : 1.7}
              strokeLinecap="round"
              style={
                lit
                  ? { filter: `drop-shadow(0 0 3px ${meta.accent})` }
                  : undefined
              }
            />
          );
        })}
      </svg>

      <span
        style={{
          backgroundColor: meta.plateBg,
          borderColor: `${meta.accent}88`,
        }}
        className="relative inline-flex h-[21px] w-[21px] items-center justify-center rounded-full border shadow-xs"
      >
        <img
          src={meta.hudIcon}
          alt={meta.label}
          className="h-3.5 w-3.5 object-contain"
          draggable={false}
        />
      </span>
    </div>
  );
}

export function CombatStageBossHud({
  enemyId,
  enemyName,
  enemyLevel,
  frame,
}: {
  enemyId: string;
  enemyName: string;
  enemyLevel: number;
  frame: PlaybackFrameSnapshot;
}) {
  const statusTiles = useMemo(
    () => resolveEnemyOfficialStatusTiles(frame.enemyVisual),
    [frame.enemyVisual]
  );

  const ev = frame.enemyVisual;
  const activeInflictKind =
    ev.inflictElement && ev.inflictStacks > 0 ? ev.inflictElement : null;
  const consumingInflictKind =
    !activeInflictKind &&
    frame.consumedStacksFlash &&
    frame.consumedStacksFlash.element !== "Break" &&
    frame.consumedStacksFlash.element !== "Physical"
      ? frame.consumedStacksFlash.element
      : null;
  const consumingBreak =
    ev.armorBreakStacks === 0 &&
    frame.consumedStacksFlash?.element === "Break";

  return (
    <div className="relative flex w-full justify-start sm:justify-center">
      {/* Official Endfield Boss HP Bar + 2-Half Stagger Bar + Right 4-Arc Infliction Ring */}
      <div
        data-testid="official-boss-hud"
        className="flex w-[208px] flex-col sm:w-[332px]"
      >
        <div className="flex items-center gap-1.5">
          <img
            src={resolveEnemyAvatar(enemyId)}
            alt=""
            className="h-5 w-5 shrink-0 rounded-xs border border-white/25 bg-black/55 object-contain"
            draggable={false}
          />
          <div className="min-w-0 flex-1">
            <div className="mb-0.5 flex items-center justify-between gap-1 text-[10.5px] leading-none">
              <span className="truncate font-bold text-white drop-shadow-xs">
                <span className="mr-1 font-display-num text-white/75">
                  Lv.{enemyLevel}
                </span>
                {enemyName}
              </span>
              <span className="shrink-0 font-display-num text-[10px] font-bold tabular-nums text-white/85">
                {frame.liveHpCutPct >= 100
                  ? `击破 ${frame.liveHpCutPct.toFixed(0)}%`
                  : `${frame.liveHpRemainingPct.toFixed(1)}%`}
              </span>
            </div>

            <div className="h-[6.5px] w-full overflow-hidden border border-white/25 bg-[#12151b]/88">
              <div
                style={{ width: `${frame.liveHpRemainingPct}%` }}
                className={`h-full transition-[width] duration-75 ${
                  frame.liveHpCutPct >= 100 ? "bg-[#38d9a9]" : "bg-[#e84a62]"
                }`}
              />
            </div>

            <div className="relative mt-[2px] grid h-[3px] w-full grid-cols-2 gap-[3px]">
              {[0, 1].map((half) => {
                const halfFill = Math.max(
                  0,
                  Math.min(100, (frame.livePoisePct - half * 50) * 2)
                );
                return (
                  <div
                    key={`poise-half-${half}`}
                    className="h-full overflow-hidden bg-white/22"
                  >
                    <div
                      style={{ width: `${halfFill}%` }}
                      className={`h-full ${
                        ev.isStaggered ? "bg-[#facc15]" : "bg-[#f08c7d]"
                      }`}
                    />
                  </div>
                );
              })}
              <span
                aria-hidden="true"
                className="absolute top-1/2 left-1/2 h-[4.5px] w-[3.5px] -translate-x-1/2 -translate-y-1/2 border-x border-white/75"
              />
            </div>
          </div>

          <div
            data-testid="official-infliction-ring"
            className="flex min-w-[30px] shrink-0 items-center gap-0.5"
          >
            {activeInflictKind && (
              <OfficialStackArcBadge
                kind={activeInflictKind}
                stacks={ev.inflictStacks}
              />
            )}
            {consumingInflictKind && frame.consumedStacksFlash && (
              <OfficialStackArcBadge
                kind={consumingInflictKind}
                stacks={frame.consumedStacksFlash.count}
                isConsuming
              />
            )}
            {ev.armorBreakStacks > 0 && (
              <OfficialStackArcBadge
                kind="Break"
                stacks={ev.armorBreakStacks}
              />
            )}
            {consumingBreak && frame.consumedStacksFlash && (
              <OfficialStackArcBadge
                kind="Break"
                stacks={frame.consumedStacksFlash.count}
                isConsuming
              />
            )}
          </div>
        </div>

        {statusTiles.length > 0 && (
          <div
            data-testid="official-debuff-tiles"
            className="pointer-events-auto mt-1 flex flex-wrap items-center gap-1 pl-6"
          >
            {statusTiles.map((tile) => (
              <span
                key={tile.id}
                title={tile.label}
                className="relative inline-flex h-[18px] w-[18px] items-center justify-center rounded-[3px] border border-white/35 bg-[#171b22]/90 shadow-2xs"
              >
                <img
                  src={tile.icon}
                  alt={tile.label}
                  className="h-3.5 w-3.5 object-contain"
                  draggable={false}
                />
                {tile.stackText && (
                  <span className="absolute -right-0.5 -bottom-0.5 inline-flex h-2.5 min-w-2.5 items-center justify-center rounded-[2px] bg-[#0e1015] px-0.5 font-display-num text-[8px] leading-none font-extrabold text-white ring-1 ring-white/30">
                    {tile.stackText}
                  </span>
                )}
              </span>
            ))}
          </div>
        )}
      </div>

      <div className="absolute top-0 right-0 inline-flex items-center gap-0.5 rounded-xs bg-black/60 px-1 py-0.5 text-[9.5px] tabular-nums text-white/85 backdrop-blur-xs sm:gap-1 sm:px-1.5 sm:text-[10.5px]">
        <strong className="font-display-num text-[10.5px] font-bold text-white sm:text-xs">
          {formatWan(frame.liveCumulativeDamage)}
        </strong>
        <SlashDivider />
        <span className="font-display-num text-[10px] font-semibold text-[#ebe028] sm:text-[11px]">
          {formatWan(frame.liveDps)}/s
        </span>
      </div>
    </div>
  );
}
