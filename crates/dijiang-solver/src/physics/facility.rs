use std::ops::Range;

use arrayvec::ArrayVec;
use rustc_hash::FxHashMap;

use crate::mask::OpMask;
use crate::types::{AssistResult, Category, ResolvedOperator, Shift};

use super::{ASSIST_MOOD, COST_BASE, EPS, HEAD, RoomKind, RoomSpec, Timeline};

const MAX_SIM_DAYS: usize = 600;
const BURN_IN_DAYS: usize = 200;
const DRIFT_TOL: f64 = 1e-4;

#[derive(Debug, Clone, Copy)]
pub(crate) struct CrewStats {
    pub unit: f64,
    pub drain: f64,
    pub count: u8,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct RoomSchedule<'a> {
    pub crew_a: OpMask,
    pub crew_b: OpMask,
    pub hour: u8,
    pub assist: Option<&'a AssistPlanInternal>,
}

#[inline]
pub(crate) fn op_bonus_for_room(op: &ResolvedOperator, spec: &RoomSpec, kind_idx: usize) -> f64 {
    match spec.kind {
        RoomKind::Guest => op.guest_efficiency,
        RoomKind::Mfg1 | RoomKind::Mfg2 => match spec.category {
            Category::OpExp => op.mfg_op_exp,
            Category::WpExp => op.mfg_wp_exp,
            _ => 0.0,
        },
        RoomKind::Grow => match kind_idx {
            0 => op.grow_crystal,
            1 => op.grow_fungus,
            2 => op.grow_mineral,
            _ => 0.0,
        },
    }
}

#[inline]
pub(crate) fn op_mood_down_for_room(op: &ResolvedOperator, spec: &RoomSpec) -> f64 {
    match spec.kind {
        RoomKind::Guest => op.guest_mood_down,
        RoomKind::Mfg1 | RoomKind::Mfg2 => op.mfg_mood_down,
        RoomKind::Grow => op.grow_mood_down,
    }
}

pub(crate) fn crew_stats_mask(
    ops: &[ResolvedOperator],
    mask: OpMask,
    fill_count: u8,
    spec: &RoomSpec,
) -> CrewStats {
    let mut r = 0.0;
    let mut b = [0.0f64; 3];
    for idx in mask {
        let op = &ops[idx];
        r += op_mood_down_for_room(op, spec);
        for (j, b_slot) in b.iter_mut().enumerate().take(spec.num_kinds) {
            *b_slot += op_bonus_for_room(op, spec, j);
        }
    }
    let count = mask.len() as u8 + fill_count;
    if count == 0 {
        return CrewStats {
            unit: 0.0,
            drain: COST_BASE,
            count: 0,
        };
    }
    let mut inner = 0.0;
    for j in 0..spec.num_kinds {
        inner += spec.weights[j] * (1.0 + b[j]);
    }
    let unit = (1.0 + HEAD * (count as f64)) * inner;
    let drain = COST_BASE * (1.0 - r).max(0.0);
    CrewStats { unit, drain, count }
}

/// Fast closed-form upper bound for a single shift given rest recovery R.
/// Exact whenever stable and non-capped; safe upper bound otherwise.
#[inline]
pub(crate) fn shift_work_upper_bound(
    d: f64,
    len: f64,
    r_window: f64,
    assist_avg_mood: f64,
) -> (f64, bool) {
    if len <= EPS {
        return (0.0, true);
    }
    let max_usable = 1.0 + assist_avg_mood.max(0.0);
    let c = (d * len).min(max_usable);
    let r_eff = r_window + assist_avg_mood;
    let stable = r_eff >= c - EPS;
    let cap = if d > EPS {
        max_usable / d
    } else {
        f64::INFINITY
    };
    let work = if stable {
        len.min(cap)
    } else {
        let rest_h = (24.0 - len).max(EPS);
        let vbar = r_eff / rest_h;
        let w_star = if d + vbar > EPS {
            (24.0 * vbar) / (d + vbar)
        } else {
            0.0
        };
        len.min(cap).min(w_star)
    };
    (work, stable)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AssistPlanInternal {
    pub points: u8,
    pub shift: Shift,
    /// Cycle of operator-index masks receiving assist on day % cycle.len()
    pub cycle: Vec<OpMask>,
}

/// Build the optimal rotating assist plan for a shift of `crew_mask` using `points` (1 or 2).
pub(crate) fn build_assist_plan(
    crew_mask: OpMask,
    points: u8,
    shift: Shift,
) -> Option<AssistPlanInternal> {
    if points == 0 || crew_mask.is_empty() {
        return None;
    }
    let members: ArrayVec<usize, 6> = crew_mask.iter().take(6).collect();
    let n = members.len();
    let pts = (points as usize).min(n);
    let cycle = if pts == n {
        vec![crew_mask]
    } else {
        (0..n)
            .map(|start| {
                let mut day_mask = OpMask::EMPTY;
                for offset in 0..pts {
                    day_mask.insert(members[(start + offset) % n]);
                }
                day_mask
            })
            .collect()
    };
    Some(AssistPlanInternal {
        points: pts as u8,
        shift,
        cycle,
    })
}

#[inline]
pub(crate) fn shift_assist_avg_mood(
    assist: Option<&AssistPlanInternal>,
    shift: Shift,
    crew_count: u8,
) -> f64 {
    match assist {
        Some(ap) if ap.shift == shift && crew_count > 0 => {
            ASSIST_MOOD * (ap.points as f64) / (crew_count as f64)
        }
        _ => 0.0,
    }
}

pub(crate) fn assist_to_result(ops: &[ResolvedOperator], ap: &AssistPlanInternal) -> AssistResult {
    AssistResult {
        points: ap.points,
        shift: ap.shift,
        cycle: ap.cycle.iter().map(|mask| mask.to_ids(ops)).collect(),
    }
}

#[inline]
pub(super) fn assist_budget(mood: f64, d: f64, len: f64, is_target: bool) -> (f64, Option<f64>) {
    if !is_target || d <= EPS {
        return (mood, None);
    }
    let can_reach_70 = mood <= 0.70 + EPS || (mood - 0.70) / d <= len - EPS;
    if !can_reach_70 {
        return (mood, None);
    }
    let at = if mood <= 0.70 + EPS {
        0.0
    } else {
        (mood - 0.70) / d
    };
    (mood + ASSIST_MOOD, Some(at))
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SteadyOpMood {
    pub op_idx: usize,
    pub shift: Shift,
    pub start_mood: f64,
    /// For shift B, exact mood at midnight (`t = 0.0`) carried over from the previous steady-state cycle day.
    pub prev_midnight_mood: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct SimOutcome {
    pub avg: f64,
    pub avg_shift_a: f64,
    pub avg_shift_b: f64,
    pub avg_by_kind: [f64; 3],
    pub converged: bool,
    pub cycle_len: u32,
    pub sim_days: u32,
    pub steady_start_moods: Vec<SteadyOpMood>,
    pub steady_phase: usize,
}

#[derive(Default)]
pub(crate) struct SimScratch {
    daily: Vec<f64>,
    daily_a: Vec<f64>,
    daily_b: Vec<f64>,
    daily_kind: Vec<[f64; 3]>,
    start_mood_history: Vec<[f64; 6]>,
    midnight_after_day: Vec<[f64; 6]>,
    seen: FxHashMap<(usize, [i64; 6]), usize>,
}

impl SimScratch {
    fn clear(&mut self) {
        self.daily.clear();
        self.daily_a.clear();
        self.daily_b.clear();
        self.daily_kind.clear();
        self.start_mood_history.clear();
        self.midnight_after_day.clear();
        self.seen.clear();
    }
}

#[derive(Debug, Clone, Copy)]
struct CrewSlot {
    op_idx: usize,
    shift: Shift,
    bonus: [f64; 3],
}

struct SimCrew(ArrayVec<CrewSlot, 6>);

impl SimCrew {
    fn from_masks(
        ops: &[ResolvedOperator],
        spec: &RoomSpec,
        crew_a: OpMask,
        crew_b: OpMask,
    ) -> Self {
        let mut slots = ArrayVec::new();
        for (mask, shift) in [(crew_a, Shift::A), (crew_b, Shift::B)] {
            for idx in mask {
                if slots.is_full() {
                    break;
                }
                let Some(op) = ops.get(idx) else {
                    continue;
                };
                let mut bonus = [0.0f64; 3];
                for (j, slot) in bonus.iter_mut().enumerate().take(spec.num_kinds) {
                    *slot = op_bonus_for_room(op, spec, j);
                }
                slots.push(CrewSlot {
                    op_idx: idx,
                    shift,
                    bonus,
                });
            }
        }
        Self(slots)
    }

    #[inline]
    fn slots(&self) -> &[CrewSlot] {
        &self.0
    }
}

#[derive(Clone, Copy)]
struct ShiftSimParams {
    shift: Shift,
    t_start: f64,
    t_end: f64,
    drain: f64,
    assist_enabled: bool,
    target_mask: OpMask,
}

#[inline]
fn simulate_shift(
    crew: &SimCrew,
    spec: &RoomSpec,
    params: ShiftSimParams,
    mood: &[f64; 6],
    day_k: &mut [f64; 3],
) -> ([f64; 6], [f64; 6]) {
    let slots = crew.slots();
    let shift_len = params.t_end - params.t_start;
    let mut leave = [0.0f64; 6];
    let mut usable = [0.0f64; 6];
    let mut times = ArrayVec::<f64, 6>::new();

    for (s, slot) in slots.iter().enumerate() {
        if slot.shift != params.shift {
            continue;
        }
        let eligible = params.assist_enabled && params.target_mask.contains(slot.op_idx);
        let (u, _) = assist_budget(mood[s], params.drain, shift_len, eligible);
        usable[s] = u;
        let cap = if params.drain > EPS {
            u / params.drain
        } else {
            f64::INFINITY
        };
        leave[s] = params.t_start + shift_len.min(cap);
        times.push(leave[s]);
    }
    times.sort_by(|x, y| x.total_cmp(y));

    let mut prev = params.t_start;
    let mut present = [false; 6];
    let mut n = 0usize;
    for (s, slot) in slots.iter().enumerate() {
        if slot.shift == params.shift {
            present[s] = true;
            n += 1;
        }
    }

    let accumulate = |hours: f64, n_present: usize, present: &[bool; 6], day_k: &mut [f64; 3]| {
        let head = 1.0 + HEAD * (n_present as f64);
        for (j, dk) in day_k.iter_mut().enumerate().take(spec.num_kinds) {
            let mut bsum = 0.0;
            for (s, slot) in slots.iter().enumerate() {
                if present[s] {
                    bsum += slot.bonus[j];
                }
            }
            *dk += hours * head * spec.weights[j] * (1.0 + bsum);
        }
    };

    for &t in &times {
        if t > prev + EPS && n > 0 {
            accumulate(t - prev, n, &present, day_k);
            prev = t;
        }
        for s in 0..slots.len() {
            if present[s] && leave[s] <= t + EPS {
                present[s] = false;
                n -= 1;
            }
        }
    }
    if params.t_end > prev + EPS && n > 0 {
        accumulate(params.t_end - prev, n, &present, day_k);
    }

    (usable, leave)
}

#[derive(Clone, Copy)]
struct WindowSummarySpec {
    steady_day: usize,
    prev_day: usize,
    cycle_days: usize,
    converged: bool,
    cycle_len: u32,
    sim_days: u32,
}

fn summarize_window(
    crew: &SimCrew,
    spec: &RoomSpec,
    scratch: &SimScratch,
    window: Range<usize>,
    summary: WindowSummarySpec,
) -> SimOutcome {
    let mut sum_all = 0.0;
    let mut sum_a = 0.0;
    let mut sum_b = 0.0;
    let mut avg_k = [0.0f64; 3];
    let len = window.len() as f64;
    for d in window {
        sum_all += scratch.daily[d];
        sum_a += scratch.daily_a[d];
        sum_b += scratch.daily_b[d];
        for (j, ak) in avg_k.iter_mut().enumerate().take(spec.num_kinds) {
            *ak += scratch.daily_kind[d][j];
        }
    }
    for ak in avg_k.iter_mut().take(spec.num_kinds) {
        *ak /= len;
    }

    let steady_start_moods = crew
        .slots()
        .iter()
        .enumerate()
        .map(|(s, slot)| SteadyOpMood {
            op_idx: slot.op_idx,
            shift: slot.shift,
            start_mood: scratch.start_mood_history[summary.steady_day][s],
            prev_midnight_mood: if slot.shift.is_a() {
                scratch.start_mood_history[summary.steady_day][s]
            } else {
                scratch.midnight_after_day[summary.prev_day][s]
            },
        })
        .collect();

    SimOutcome {
        avg: sum_all / len,
        avg_shift_a: sum_a / len,
        avg_shift_b: sum_b / len,
        avg_by_kind: avg_k,
        converged: summary.converged,
        cycle_len: summary.cycle_len,
        sim_days: summary.sim_days,
        steady_start_moods,
        steady_phase: if summary.cycle_days > 0 {
            summary.steady_day % summary.cycle_days
        } else {
            0
        },
    }
}

/// Exact multi-day facility simulation matching Endfield game physics.
pub(crate) fn simulate_facility(
    ops: &[ResolvedOperator],
    spec: &RoomSpec,
    schedule: RoomSchedule<'_>,
    timeline: &Timeline,
) -> SimOutcome {
    let mut scratch = SimScratch::default();
    simulate_facility_with_scratch(ops, spec, schedule, timeline, &mut scratch)
}

/// Exact multi-day facility simulation reusing `SimScratch` across repeated candidate checks.
pub(crate) fn simulate_facility_with_scratch(
    ops: &[ResolvedOperator],
    spec: &RoomSpec,
    schedule: RoomSchedule<'_>,
    timeline: &Timeline,
    scratch: &mut SimScratch,
) -> SimOutcome {
    let crew = SimCrew::from_masks(ops, spec, schedule.crew_a, schedule.crew_b);
    if crew.slots().is_empty() {
        return SimOutcome {
            avg: 0.0,
            avg_shift_a: 0.0,
            avg_shift_b: 0.0,
            avg_by_kind: [0.0; 3],
            converged: true,
            cycle_len: 1,
            sim_days: 1,
            steady_start_moods: Vec::new(),
            steady_phase: 0,
        };
    }

    let st_a = crew_stats_mask(ops, schedule.crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, schedule.crew_b, 0, spec);
    let d_a = st_a.drain;
    let d_b = st_b.drain;
    let len_a = schedule.hour as f64;

    scratch.clear();
    let mut mood = [1.0f64; 6];

    let cycle_days = schedule.assist.map(|a| a.cycle.len()).unwrap_or(0);
    let assist_a = schedule.assist.is_some_and(|a| a.shift == Shift::A);
    let assist_b = schedule.assist.is_some_and(|a| a.shift == Shift::B);

    for day in 0..MAX_SIM_DAYS {
        scratch.start_mood_history.push(mood);
        let phase = if cycle_days > 0 { day % cycle_days } else { 0 };
        let target_mask = schedule
            .assist
            .map(|a| a.cycle[phase])
            .unwrap_or(OpMask::EMPTY);

        let mut day_k_a = [0.0f64; 3];
        let (usable_a, leave_a) = simulate_shift(
            &crew,
            spec,
            ShiftSimParams {
                shift: Shift::A,
                t_start: 0.0,
                t_end: len_a,
                drain: d_a,
                assist_enabled: assist_a,
                target_mask,
            },
            &mood,
            &mut day_k_a,
        );
        let mut day_k_b = [0.0f64; 3];
        let (usable_b, leave_b) = simulate_shift(
            &crew,
            spec,
            ShiftSimParams {
                shift: Shift::B,
                t_start: len_a,
                t_end: 24.0,
                drain: d_b,
                assist_enabled: assist_b,
                target_mask,
            },
            &mood,
            &mut day_k_b,
        );

        let mut day_k = [0.0f64; 3];
        for ((dk, &a), &b) in day_k
            .iter_mut()
            .zip(day_k_a.iter())
            .zip(day_k_b.iter())
            .take(spec.num_kinds)
        {
            *dk = a + b;
        }
        let sum_a = day_k_a[0] + day_k_a[1] + day_k_a[2];
        let sum_b = day_k_b[0] + day_k_b[1] + day_k_b[2];

        // Next day mood after recovery, recording exact midnight (`t = 24.0`) mood for shift B traces
        let mut midnight_row = [1.0f64; 6];
        for (s, slot) in crew.slots().iter().enumerate() {
            if slot.shift.is_a() {
                let next = (usable_a[s] - d_a * leave_a[s]
                    + timeline.integrate_wrap(leave_a[s], 24.0))
                .clamp(0.0, 1.0);
                midnight_row[s] = next;
                mood[s] = next;
            } else {
                let midnight = (usable_b[s] - d_b * (leave_b[s] - len_a)
                    + timeline.integrate_wrap(leave_b[s], 24.0))
                .clamp(0.0, 1.0);
                midnight_row[s] = midnight;
                mood[s] = (midnight + timeline.integrate_wrap(24.0, 24.0 + len_a)).clamp(0.0, 1.0);
            }
        }
        scratch.midnight_after_day.push(midnight_row);
        scratch.daily_kind.push(day_k);
        scratch.daily_a.push(sum_a);
        scratch.daily_b.push(sum_b);
        scratch.daily.push(sum_a + sum_b);

        let mut q = [0i64; 6];
        for s in 0..crew.slots().len() {
            q[s] = (mood[s] * 1_000_000_000.0).round() as i64;
        }
        let next_phase = if cycle_days > 0 {
            (day + 1) % cycle_days
        } else {
            0
        };
        if let Some(&start) = scratch.seen.get(&(next_phase, q)) {
            let cycle_len = (day + 1 - start) as u32;
            return summarize_window(
                &crew,
                spec,
                scratch,
                start..(day + 1),
                WindowSummarySpec {
                    steady_day: start,
                    prev_day: day,
                    cycle_days,
                    converged: true,
                    cycle_len,
                    sim_days: (day + 1) as u32,
                },
            );
        }
        scratch.seen.insert((next_phase, q), day + 1);
    }

    let w_start = BURN_IN_DAYS.min(MAX_SIM_DAYS - 1);
    let w_days = MAX_SIM_DAYS - w_start;
    let half = w_days / 2;
    let sum_first: f64 = scratch.daily[w_start..(w_start + half)].iter().sum();
    let sum_second: f64 = scratch.daily[(w_start + half)..MAX_SIM_DAYS].iter().sum();
    let mean = (sum_first + sum_second) / (w_days as f64);
    let drift =
        (sum_first / (half.max(1) as f64) - sum_second / ((w_days - half).max(1) as f64)).abs();
    let converged = mean.is_finite() && drift <= DRIFT_TOL * mean.abs().max(1.0);
    let last_idx = MAX_SIM_DAYS - 1;

    summarize_window(
        &crew,
        spec,
        scratch,
        w_start..MAX_SIM_DAYS,
        WindowSummarySpec {
            steady_day: last_idx,
            prev_day: last_idx.saturating_sub(1),
            cycle_days,
            converged,
            cycle_len: 0,
            sim_days: MAX_SIM_DAYS as u32,
        },
    )
}

#[cfg(test)]
mod tests {
    use endfield_operators::OperatorId;

    use super::*;
    use crate::types::RoomKey;

    #[test]
    fn sim_crew_from_masks_guards_excess_and_oob_bits() {
        let ops = vec![
            ResolvedOperator::new(OperatorId::Perlica),
            ResolvedOperator::new(OperatorId::ChenQianyu),
        ];
        let spec = RoomSpec {
            kind: RoomKind::Mfg1,
            key: RoomKey::Manufacture1,
            category: Category::OpExp,
            level: 3,
            slots: 3,
            weights: [1.0, 0.0, 0.0],
            num_kinds: 1,
        };
        // 8 bits in crew_a + 8 bits in crew_b, including out-of-range operator indices
        let crew = SimCrew::from_masks(
            &ops,
            &spec,
            OpMask::from_raw(0xFF),
            OpMask::from_raw(0xFF00),
        );
        assert!(crew.slots().len() <= 6);
        assert_eq!(crew.slots().len(), 2);
        assert_eq!(crew.slots()[0].op_idx, 0);
        assert_eq!(crew.slots()[1].op_idx, 1);

        // Even with 10 valid operators, crew size is strictly capped at 6 without panicking
        let many_ops: Vec<ResolvedOperator> = OperatorId::ALL
            .iter()
            .take(10)
            .map(|&id| ResolvedOperator::new(id))
            .collect();
        let capped = SimCrew::from_masks(
            &many_ops,
            &spec,
            OpMask::from_raw(0b11111),
            OpMask::from_raw(0b1111100000),
        );
        assert_eq!(capped.slots().len(), 6);
    }
}
