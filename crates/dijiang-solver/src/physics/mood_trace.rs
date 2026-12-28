use endfield_operators::OperatorId;

use crate::mask::{OpMask, round_scaled};
use crate::types::{MoodPoint, MoodState, OperatorMoodCurve, ResolvedOperator, Shift};

use super::facility::{RoomSchedule, SimOutcome, assist_budget, crew_stats_mask};
use super::{ASSIST_MOOD, COST_BASE, EPS, RoomSpec, Timeline};

struct OperatorCurveParams {
    operator_id: OperatorId,
    shift: Shift,
    hour: f64,
    drain: f64,
    start_mood: f64,
    prev_midnight_mood: f64,
    assist_eligible: bool,
}

/// Generate exact 24h mood curves (keyframes + 25 hourly points) for a facility in steady state.
pub(crate) fn trace_facility_mood_curves(
    ops: &[ResolvedOperator],
    spec: &RoomSpec,
    schedule: RoomSchedule<'_>,
    timeline: &Timeline,
    sim: &SimOutcome,
) -> Vec<OperatorMoodCurve> {
    let st_a = crew_stats_mask(ops, schedule.crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, schedule.crew_b, 0, spec);
    let target_mask = schedule
        .assist
        .map(|a| a.cycle[sim.steady_phase % a.cycle.len()])
        .unwrap_or(OpMask::EMPTY);
    let assist_shift = schedule.assist.map(|a| a.shift);

    sim.steady_start_moods
        .iter()
        .map(|&sm| {
            let drain = if sm.shift.is_a() {
                st_a.drain
            } else {
                st_b.drain
            };
            let assist_eligible = assist_shift == Some(sm.shift) && target_mask.contains(sm.op_idx);
            trace_single_operator_curve(
                OperatorCurveParams {
                    operator_id: ops[sm.op_idx].id,
                    shift: sm.shift,
                    hour: schedule.hour as f64,
                    drain,
                    start_mood: sm.start_mood,
                    prev_midnight_mood: sm.prev_midnight_mood,
                    assist_eligible,
                },
                timeline,
            )
        })
        .collect()
}

fn converge_center_mood(shift: Shift, h: f64, timeline: &Timeline) -> (f64, f64) {
    let (work_start, work_end) = match shift {
        Shift::A => (0.0, h),
        Shift::B => (h, 24.0),
    };
    let shift_len = work_end - work_start;
    let mut mood = 1.0f64;
    let mut prev_midnight = 1.0f64;

    for _ in 0..80 {
        let work = shift_len.min(mood / COST_BASE);
        let leave = work_start + work;
        let midnight =
            (mood - COST_BASE * work + timeline.integrate_wrap(leave, 24.0)).clamp(0.0, 1.0);
        prev_midnight = midnight;
        mood = if shift.is_a() {
            midnight
        } else {
            (midnight + timeline.integrate_wrap(24.0, 24.0 + h)).clamp(0.0, 1.0)
        };
    }
    (mood, prev_midnight)
}

/// Generate exact 24h mood curves for Control Center operators (base drain COST_BASE, no mood-down skills).
pub(crate) fn trace_center_mood_curves(
    ops: &[ResolvedOperator],
    center_a: OpMask,
    center_b: OpMask,
    h_center: u8,
    timeline: &Timeline,
) -> Vec<OperatorMoodCurve> {
    let h = h_center as f64;
    let mut curves = Vec::with_capacity((center_a.len() + center_b.len()) as usize);
    for (mask, shift) in [(center_a, Shift::A), (center_b, Shift::B)] {
        if mask.is_empty() {
            continue;
        }
        let (start_mood, prev_midnight_mood) = converge_center_mood(shift, h, timeline);
        for idx in mask {
            curves.push(trace_single_operator_curve(
                OperatorCurveParams {
                    operator_id: ops[idx].id,
                    shift,
                    hour: h,
                    drain: COST_BASE,
                    start_mood,
                    prev_midnight_mood,
                    assist_eligible: false,
                },
                timeline,
            ));
        }
    }
    curves
}

fn trace_single_operator_curve(
    params: OperatorCurveParams,
    timeline: &Timeline,
) -> OperatorMoodCurve {
    let OperatorCurveParams {
        operator_id,
        shift,
        hour: h,
        drain: d,
        start_mood,
        prev_midnight_mood,
        assist_eligible,
    } = params;

    let (work_start, work_end) = match shift {
        Shift::A => (0.0, h),
        Shift::B => (h, 24.0),
    };
    let len = work_end - work_start;
    let (usable, assist_offset) = assist_budget(start_mood, d, len, assist_eligible);
    let assist_hour = assist_offset.map(|off| work_start + off);
    let work_cap = if d > EPS { usable / d } else { f64::INFINITY };
    let burned_out = work_cap < len - 1e-4;
    let leave_hour = burned_out.then_some(work_start + work_cap);
    let leave = leave_hour.unwrap_or(work_end);

    // Half-open [start, end) shift intervals:
    // - Shift A works [0, leave), burns out [leave, h) if burned_out, rests [h, 24].
    // - Shift B rests [0, h) from prev_midnight_mood, works [h, leave), burns out [leave, 24) if burned_out.
    let eval_at = |t: f64| -> (f64, MoodState) {
        if t < work_start - EPS {
            let rec_now = timeline.integrate_wrap(0.0, t);
            (
                (prev_midnight_mood + rec_now).clamp(0.0, 1.0),
                MoodState::Resting,
            )
        } else if t < leave - EPS {
            let mut m = start_mood - d * (t - work_start);
            if let Some(ah) = assist_hour
                && t >= ah - EPS
            {
                m = (m + ASSIST_MOOD).min(1.0);
            }
            let state = if assist_hour.is_some_and(|ah| (t - ah).abs() < 1e-3) {
                MoodState::Assist
            } else {
                MoodState::Working
            };
            (m.clamp(0.0, 1.0), state)
        } else {
            let m_at_leave = (usable - d * (leave - work_start)).clamp(0.0, 1.0);
            let rec = timeline.integrate_wrap(leave, t);
            let state = if burned_out && t < work_end - EPS {
                MoodState::Burnout
            } else {
                MoodState::Resting
            };
            ((m_at_leave + rec).clamp(0.0, 1.0), state)
        }
    };

    let mut hourly = Vec::with_capacity(25);
    let mut min_mood = 1.0f64;
    for hr in 0..=24 {
        let (m, _) = eval_at(hr as f64);
        if m < min_mood {
            min_mood = m;
        }
        hourly.push(round_scaled(m, 10000.0));
    }

    // Collect keyframe timestamps (0, 24, h, timeline transitions, leave_hour, assist_hour)
    let mut ts = vec![0.0, h, 24.0];
    for seg in &timeline.segs {
        ts.push(seg.t0);
        ts.push(seg.t1);
    }
    if let Some(lh) = leave_hour {
        ts.push(lh);
    }
    if let Some(ah) = assist_hour {
        if ah > EPS {
            ts.push((ah - 1e-3).max(0.0));
        }
        ts.push(ah);
    }
    for hr in 1..24 {
        ts.push(hr as f64);
    }
    ts.sort_by(|a, b| a.total_cmp(b));

    let mut keyframes = Vec::with_capacity(ts.len());
    for t in ts {
        let t_clamped = t.clamp(0.0, 24.0);
        if let Some(last_pt) = keyframes.last() {
            let last_pt: &MoodPoint = last_pt;
            if (t_clamped - last_pt.t).abs() < 1e-4 {
                continue;
            }
        }
        let (m, st) = eval_at(t_clamped);
        if m < min_mood {
            min_mood = m;
        }
        keyframes.push(MoodPoint {
            t: round_scaled(t_clamped, 1000.0),
            mood: round_scaled(m, 10000.0),
            state: st,
        });
    }

    let (m0, _) = eval_at(0.0);
    let (m24, _) = eval_at(24.0);
    OperatorMoodCurve {
        operator_id,
        shift,
        start_mood: round_scaled(m0, 10000.0),
        min_mood: round_scaled(min_mood, 10000.0),
        end_mood: round_scaled(m24, 10000.0),
        leave_hour: leave_hour.map(|x| round_scaled(x, 100.0)),
        assist_hour: assist_hour.map(|x| round_scaled(x, 100.0)),
        burned_out,
        hourly,
        keyframes,
    }
}
