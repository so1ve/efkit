use super::super::types::{MoodPoint, MoodState, OperatorMoodCurve, ResolvedOperator};
use super::facility::{RoomSchedule, SimOutcome, assist_budget, crew_stats_mask};
use super::{ASSIST_MOOD, COST_BASE, EPS, RoomSpec, Timeline};

struct OperatorCurveParams<'a> {
    operator_id: &'a str,
    is_a: bool,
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
        .unwrap_or(0);
    let assist_a = schedule.assist.map(|a| a.on_shift_a).unwrap_or(false);
    let assist_b = schedule.assist.map(|a| !a.on_shift_a).unwrap_or(false);

    let mut curves = Vec::with_capacity(sim.steady_start_moods.len());
    for &sm in &sim.steady_start_moods {
        let drain = if sm.is_shift_a {
            st_a.drain
        } else {
            st_b.drain
        };
        let assist_eligible = if sm.is_shift_a {
            assist_a && ((target_mask & (1u64 << sm.op_idx)) != 0)
        } else {
            assist_b && ((target_mask & (1u64 << sm.op_idx)) != 0)
        };
        curves.push(trace_single_operator_curve(
            OperatorCurveParams {
                operator_id: &ops[sm.op_idx].id,
                is_a: sm.is_shift_a,
                hour: schedule.hour as f64,
                drain,
                start_mood: sm.start_mood,
                prev_midnight_mood: sm.prev_midnight_mood,
                assist_eligible,
            },
            timeline,
        ));
    }
    curves
}

/// Generate exact 24h mood curves for Control Center operators (base drain COST_BASE, no mood-down skills).
pub(crate) fn trace_center_mood_curves(
    ops: &[ResolvedOperator],
    a_indices: &[usize],
    b_indices: &[usize],
    h_center: u8,
    timeline: &Timeline,
) -> Vec<OperatorMoodCurve> {
    let h = h_center as f64;
    let mut curves = Vec::with_capacity(a_indices.len() + b_indices.len());
    for &idx in a_indices {
        let mut mood = 1.0f64;
        for _ in 0..80 {
            let cap = 1.0 / COST_BASE;
            let leave = h.min(mood / COST_BASE).min(cap);
            let rec = timeline.integrate_wrap(leave, 24.0);
            mood = (mood - COST_BASE * leave + rec).clamp(0.0, 1.0);
        }
        curves.push(trace_single_operator_curve(
            OperatorCurveParams {
                operator_id: &ops[idx].id,
                is_a: true,
                hour: h,
                drain: COST_BASE,
                start_mood: mood,
                prev_midnight_mood: mood,
                assist_eligible: false,
            },
            timeline,
        ));
    }
    for &idx in b_indices {
        let mut mood = 1.0f64;
        let mut prev_midnight = 1.0f64;
        let len_b = 24.0 - h;
        for _ in 0..80 {
            let leave = h + len_b.min(mood / COST_BASE);
            prev_midnight = (mood - COST_BASE * (leave - h) + timeline.integrate_wrap(leave, 24.0))
                .clamp(0.0, 1.0);
            mood = (prev_midnight + timeline.integrate_wrap(24.0, 24.0 + h)).clamp(0.0, 1.0);
        }
        curves.push(trace_single_operator_curve(
            OperatorCurveParams {
                operator_id: &ops[idx].id,
                is_a: false,
                hour: h,
                drain: COST_BASE,
                start_mood: mood,
                prev_midnight_mood: prev_midnight,
                assist_eligible: false,
            },
            timeline,
        ));
    }
    curves
}

fn trace_single_operator_curve(
    params: OperatorCurveParams<'_>,
    timeline: &Timeline,
) -> OperatorMoodCurve {
    let OperatorCurveParams {
        operator_id,
        is_a,
        hour: h,
        drain: d,
        start_mood,
        prev_midnight_mood,
        assist_eligible,
    } = params;

    let len = if is_a { h } else { 24.0 - h };
    let (usable, assist_offset) = assist_budget(start_mood, d, len, assist_eligible);
    let assist_hour = assist_offset.map(|off| if is_a { off } else { h + off });
    let work_cap = if d > EPS { usable / d } else { f64::INFINITY };
    let burned_out = work_cap < len - 1e-4;
    let leave_hour = if burned_out {
        Some(if is_a { work_cap } else { h + work_cap })
    } else {
        None
    };

    // Half-open [start, end) shift intervals:
    // - Shift A works [0, leave), burns out [leave, h) if burned_out, rests [h, 24].
    // - Shift B rests [0, h) from prev_midnight_mood, works [h, leave), burns out [leave, 24) if burned_out.
    let eval_at = |t: f64| -> (f64, MoodState) {
        if is_a {
            let leave = leave_hour.unwrap_or(h);
            if t < leave - EPS {
                let mut m = start_mood - d * t;
                if let Some(ah) = assist_hour
                    && t >= ah - EPS
                {
                    m = (m + ASSIST_MOOD).min(1.0);
                }
                let state = if assist_hour.map(|ah| (t - ah).abs() < 1e-3).unwrap_or(false) {
                    MoodState::Assist
                } else {
                    MoodState::Working
                };
                (m.clamp(0.0, 1.0), state)
            } else {
                let m_at_leave = (usable - d * leave).clamp(0.0, 1.0);
                let rec = timeline.integrate_wrap(leave, t);
                let state = if burned_out && t < h - EPS {
                    MoodState::Burnout
                } else {
                    MoodState::Resting
                };
                ((m_at_leave + rec).clamp(0.0, 1.0), state)
            }
        } else {
            let leave = leave_hour.unwrap_or(24.0);
            if t < h - EPS {
                let rec_now = timeline.integrate_wrap(0.0, t);
                (
                    (prev_midnight_mood + rec_now).clamp(0.0, 1.0),
                    MoodState::Resting,
                )
            } else if t < leave - EPS {
                let dt = t - h;
                let mut m = start_mood - d * dt;
                if let Some(ah) = assist_hour
                    && t >= ah - EPS
                {
                    m = (m + ASSIST_MOOD).min(1.0);
                }
                let state = if assist_hour.map(|ah| (t - ah).abs() < 1e-3).unwrap_or(false) {
                    MoodState::Assist
                } else {
                    MoodState::Working
                };
                (m.clamp(0.0, 1.0), state)
            } else {
                let m_at_leave = (usable - d * (leave - h)).clamp(0.0, 1.0);
                let rec = timeline.integrate_wrap(leave, t);
                let state = if burned_out && t < 24.0 - EPS {
                    MoodState::Burnout
                } else {
                    MoodState::Resting
                };
                ((m_at_leave + rec).clamp(0.0, 1.0), state)
            }
        }
    };

    let mut hourly = Vec::with_capacity(25);
    let mut min_mood = 1.0f64;
    for hr in 0..=24 {
        let (m, _) = eval_at(hr as f64);
        if m < min_mood {
            min_mood = m;
        }
        hourly.push((m * 10000.0).round() / 10000.0);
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
            t: (t_clamped * 1000.0).round() / 1000.0,
            mood: (m * 10000.0).round() / 10000.0,
            state: st,
        });
    }

    let (m0, _) = eval_at(0.0);
    let (m24, _) = eval_at(24.0);
    OperatorMoodCurve {
        operator_id: operator_id.to_string(),
        shift: if is_a {
            "A".to_string()
        } else {
            "B".to_string()
        },
        start_mood: (m0 * 10000.0).round() / 10000.0,
        min_mood: (min_mood * 10000.0).round() / 10000.0,
        end_mood: (m24 * 10000.0).round() / 10000.0,
        leave_hour: leave_hour.map(|x| (x * 100.0).round() / 100.0),
        assist_hour: assist_hour.map(|x| (x * 100.0).round() / 100.0),
        burned_out,
        hourly,
        keyframes,
    }
}
