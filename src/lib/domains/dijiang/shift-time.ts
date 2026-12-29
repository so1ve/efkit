import { clampInt } from "#lib/utils/math";

export interface ShiftTimeRange {
  start: string;
  end: string;
  range: string;
  duration: number;
}

export interface RoomShiftScheduleTimes {
  startHour: number;
  splitHour: number;
  startClock: string;
  swapClock: string;
  shiftA: ShiftTimeRange;
  shiftB: ShiftTimeRange;
}

export function normalizeShiftStartHour(raw: unknown): number {
  const n = typeof raw === "number" ? raw : Number(raw);
  if (!Number.isFinite(n)) return 0;
  return ((Math.round(n) % 24) + 24) % 24;
}

export function formatClockHour(hour: number, allowEnd24 = false): string {
  if (allowEnd24 && hour === 24) return "24:00";
  const h = ((Math.round(hour) % 24) + 24) % 24;
  return `${String(h).padStart(2, "0")}:00`;
}

/**
 * Formats a fractional offset in `[0, 24]` relative to `startHour` as `HH:MM`.
 */
export function formatClockTime(offsetHours: number, startHour: number): string {
  const base = normalizeShiftStartHour(startHour);
  if (base === 0 && Math.abs(offsetHours - 24) < 1e-6) {
    return "24:00";
  }
  const totalMinutes =
    ((Math.round((base + offsetHours) * 60) % (24 * 60)) + 24 * 60) % (24 * 60);
  const hh = Math.floor(totalMinutes / 60);
  const mm = totalMinutes % 60;
  return `${String(hh).padStart(2, "0")}:${String(mm).padStart(2, "0")}`;
}

/**
 * Maps a solver room split `splitHour ∈ [1, 23]` onto concrete 24-hour clock
 * time ranges starting at `startHour ∈ [0, 23]`.
 *
 * When a shift ends cleanly on midnight (`start + duration === 24`), the end
 * label uses `24:00` to match the in-game schedule UI.
 */
export function getRoomShiftTimes(
  startHour: number,
  splitHour: number,
): RoomShiftScheduleTimes {
  const base = normalizeShiftStartHour(startHour);
  const durA = clampInt(splitHour, 1, 23, 12);
  const durB = 24 - durA;

  const swapRaw = base + durA;
  const swapMod = swapRaw % 24;

  const aStart = formatClockHour(base);
  const aEnd = formatClockHour(swapRaw, true);
  const bStart = formatClockHour(swapMod);
  const bEnd = formatClockHour(swapMod + durB, true);

  return {
    startHour: base,
    splitHour: durA,
    startClock: aStart,
    swapClock: bStart,
    shiftA: {
      start: aStart,
      end: aEnd,
      range: `${aStart} - ${aEnd}`,
      duration: durA,
    },
    shiftB: {
      start: bStart,
      end: bEnd,
      range: `${bStart} - ${bEnd}`,
      duration: durB,
    },
  };
}
