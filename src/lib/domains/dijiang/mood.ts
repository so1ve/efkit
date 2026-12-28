import type { MoodState, OperatorMoodCurve } from "./types";

const EPS = 1e-6;
const ASSIST_HOVER_WINDOW = 0.15;

/**
 * Sample a piecewise-linear 24h operator mood curve at time `t` using half-open
 * `[start, end)` state intervals so hovering before a shift swap (e.g. 11:30)
 * keeps the preceding shift state and hovering right at the swap boundary (12:00)
 * reflects the incoming shift cleanly.
 */
export function sampleMoodCurveAt(
  curve: OperatorMoodCurve,
  t: number,
): { mood: number; state: MoodState } {
  const pts = curve.keyframes;
  if (!pts.length) return { mood: 1, state: "working" };

  if (t <= pts[0].t + EPS) {
    return { mood: pts[0].mood, state: pts[0].state };
  }
  const last = pts[pts.length - 1];
  if (t >= last.t - EPS) {
    return { mood: last.mood, state: last.state };
  }

  // Find the half-open interval [p0.t, p1.t) containing t.
  for (let i = 1; i < pts.length; i++) {
    const p0 = pts[i - 1];
    const p1 = pts[i];
    if (t < p1.t - EPS) {
      const dt = p1.t - p0.t;
      const mood =
        dt < EPS ? p0.mood : p0.mood + (p1.mood - p0.mood) * ((t - p0.t) / dt);
      let state: MoodState = p0.state;
      if (state === "assist" && t - p0.t > ASSIST_HOVER_WINDOW) {
        state = "working";
      } else if (
        curve.assist_hour !== null &&
        Math.abs(t - curve.assist_hour) <= ASSIST_HOVER_WINDOW &&
        (state === "working" || p1.state === "assist")
      ) {
        state = "assist";
      }
      return { mood, state };
    }
  }

  return { mood: last.mood, state: last.state };
}
