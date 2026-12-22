export function clamp(value: number, min: number, max: number): number {
  if (value < min) return min;
  if (value > max) return max;
  return value;
}

export function clampInt(
  value: unknown,
  min: number,
  max: number,
  fallback: number,
): number {
  const n = typeof value === "number" ? Math.round(value) : Math.round(Number(value));
  if (!Number.isFinite(n)) return fallback;
  return clamp(n, min, max);
}
