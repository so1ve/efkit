import { clamp } from "#lib/utils/math";
export function describeArcPath(
  cx: number,
  cy: number,
  r: number,
  startDeg: number,
  endDeg: number,
): string {
  const span = clamp(endDeg - startDeg, 0.5, 359.5);
  const rad0 = ((startDeg - 90) * Math.PI) / 180;
  const rad1 = ((startDeg + span - 90) * Math.PI) / 180;
  const x0 = cx + r * Math.cos(rad0);
  const y0 = cy + r * Math.sin(rad0);
  const x1 = cx + r * Math.cos(rad1);
  const y1 = cy + r * Math.sin(rad1);
  const largeArc = span <= 180 ? "0" : "1";
  return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r} ${r} 0 ${largeArc} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
}
