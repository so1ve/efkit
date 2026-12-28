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

export function mapTuple4<T, U>(
  tuple: readonly [T, T, T, T],
  fn: (item: T, index: 0 | 1 | 2 | 3) => U,
): [U, U, U, U] {
  return [
    fn(tuple[0], 0),
    fn(tuple[1], 1),
    fn(tuple[2], 2),
    fn(tuple[3], 3),
  ];
}
