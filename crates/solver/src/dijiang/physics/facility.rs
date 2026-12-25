use rustc_hash::FxHashMap;

use super::super::types::{AssistResult, Category, ResolvedOperator};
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
    pub crew_a: u64,
    pub crew_b: u64,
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
    mask: u64,
    fill_count: u8,
    spec: &RoomSpec,
) -> CrewStats {
    let mut r = 0.0;
    let mut b = [0.0f64; 3];
    let mut m = mask;
    let mut rel_count = 0u8;
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        rel_count += 1;
        let op = &ops[idx];
        r += op_mood_down_for_room(op, spec);
        for (j, b_slot) in b.iter_mut().enumerate().take(spec.num_kinds) {
            *b_slot += op_bonus_for_room(op, spec, j);
        }
    }
    let count = rel_count + fill_count;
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
    /// true = shift A, false = shift B
    pub on_shift_a: bool,
    /// Cycle of bitmasks of operator indices receiving assist on day % cycle.len()
    pub cycle: Vec<u64>,
}

/// Build the optimal rotating assist plan for a shift of `crew_mask` using `points` (1 or 2).
pub(crate) fn build_assist_plan(
    crew_mask: u64,
    points: u8,
    on_shift_a: bool,
) -> Option<AssistPlanInternal> {
    if points == 0 || crew_mask == 0 {
        return None;
    }
    let mut members = Vec::with_capacity(3);
    let mut m = crew_mask;
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        members.push(idx);
    }
    let n = members.len();
    let pts = (points as usize).min(n);
    let cycle = if pts == n {
        vec![crew_mask]
    } else if n == 3 && pts == 2 {
        // 3-day rotation: [0,1], [1,2], [2,0] -> every operator gets +20%/day average!
        vec![
            (1u64 << members[0]) | (1u64 << members[1]),
            (1u64 << members[1]) | (1u64 << members[2]),
            (1u64 << members[2]) | (1u64 << members[0]),
        ]
    } else if n == 3 && pts == 1 {
        vec![1u64 << members[0], 1u64 << members[1], 1u64 << members[2]]
    } else if n == 2 && pts == 1 {
        vec![1u64 << members[0], 1u64 << members[1]]
    } else {
        vec![crew_mask]
    };
    Some(AssistPlanInternal {
        points: pts as u8,
        on_shift_a,
        cycle,
    })
}

#[inline]
pub(crate) fn shift_assist_avg_mood(
    assist: Option<&AssistPlanInternal>,
    on_shift_a: bool,
    crew_count: u8,
) -> f64 {
    match assist {
        Some(ap) if ap.on_shift_a == on_shift_a && crew_count > 0 => {
            ASSIST_MOOD * (ap.points as f64) / (crew_count as f64)
        }
        _ => 0.0,
    }
}

pub(crate) fn assist_to_result(ops: &[ResolvedOperator], ap: &AssistPlanInternal) -> AssistResult {
    let cycle = ap
        .cycle
        .iter()
        .map(|&mask| {
            let mut names = Vec::new();
            let mut m = mask;
            while m != 0 {
                let idx = m.trailing_zeros() as usize;
                m &= m - 1;
                names.push(ops[idx].id.clone());
            }
            names
        })
        .collect();
    AssistResult {
        points: ap.points,
        shift: if ap.on_shift_a { "A" } else { "B" }.to_string(),
        cycle,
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
    pub is_shift_a: bool,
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

struct SimCrew {
    ids: [usize; 6],
    is_a: [bool; 6],
    k: usize,
    bonus: [[f64; 6]; 3],
}

impl SimCrew {
    fn from_masks(ops: &[ResolvedOperator], spec: &RoomSpec, crew_a: u64, crew_b: u64) -> Self {
        let mut ids = [0usize; 6];
        let mut is_a = [false; 6];
        let mut k = 0usize;

        let mut ma = crew_a;
        while ma != 0 && k < 6 {
            let idx = ma.trailing_zeros() as usize;
            ma &= ma - 1;
            if idx >= ops.len() {
                continue;
            }
            ids[k] = idx;
            is_a[k] = true;
            k += 1;
        }
        let mut mb = crew_b;
        while mb != 0 && k < 6 {
            let idx = mb.trailing_zeros() as usize;
            mb &= mb - 1;
            if idx >= ops.len() {
                continue;
            }
            ids[k] = idx;
            is_a[k] = false;
            k += 1;
        }

        let mut bonus = [[0.0f64; 6]; 3];
        for s in 0..k {
            let op = &ops[ids[s]];
            for (j, row) in bonus.iter_mut().enumerate().take(spec.num_kinds) {
                row[s] = op_bonus_for_room(op, spec, j);
            }
        }
        Self {
            ids,
            is_a,
            k,
            bonus,
        }
    }
}

#[derive(Clone, Copy)]
struct ShiftSimParams {
    shift_a: bool,
    t_start: f64,
    t_end: f64,
    drain: f64,
    assist_enabled: bool,
    target_mask: u64,
}

#[inline]
fn simulate_shift(
    crew: &SimCrew,
    spec: &RoomSpec,
    params: ShiftSimParams,
    mood: &[f64; 6],
    day_k: &mut [f64; 3],
) -> ([f64; 6], [f64; 6]) {
    let shift_len = params.t_end - params.t_start;
    let mut leave = [0.0f64; 6];
    let mut usable = [0.0f64; 6];
    let mut times = [0.0f64; 6];
    let mut cnt = 0usize;

    for s in 0..crew.k {
        if crew.is_a[s] != params.shift_a {
            continue;
        }
        let eligible = params.assist_enabled && ((params.target_mask & (1u64 << crew.ids[s])) != 0);
        let (u, _) = assist_budget(mood[s], params.drain, shift_len, eligible);
        usable[s] = u;
        let cap = if params.drain > EPS {
            u / params.drain
        } else {
            f64::INFINITY
        };
        leave[s] = params.t_start + shift_len.min(cap);
        times[cnt] = leave[s];
        cnt += 1;
    }
    times[..cnt].sort_by(|x, y| x.total_cmp(y));

    let mut prev = params.t_start;
    let mut present = [false; 6];
    let mut n = 0usize;
    for s in 0..crew.k {
        if crew.is_a[s] == params.shift_a {
            present[s] = true;
            n += 1;
        }
    }

    let accumulate = |hours: f64, n_present: usize, present: &[bool; 6], day_k: &mut [f64; 3]| {
        let head = 1.0 + HEAD * (n_present as f64);
        for (j, dk) in day_k.iter_mut().enumerate().take(spec.num_kinds) {
            let mut bsum = 0.0;
            for (s, &is_present) in present.iter().enumerate().take(crew.k) {
                if is_present {
                    bsum += crew.bonus[j][s];
                }
            }
            *dk += hours * head * spec.weights[j] * (1.0 + bsum);
        }
    };

    for &t in &times[..cnt] {
        if t > prev + EPS && n > 0 {
            accumulate(t - prev, n, &present, day_k);
            prev = t;
        }
        for s in 0..crew.k {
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

struct SimHistory<'a> {
    daily: &'a [f64],
    daily_a: &'a [f64],
    daily_b: &'a [f64],
    daily_kind: &'a [[f64; 3]],
    start_mood_history: &'a [[f64; 6]],
    midnight_after_day: &'a [[f64; 6]],
}

fn build_drift_fallback(
    crew: &SimCrew,
    spec: &RoomSpec,
    hist: &SimHistory<'_>,
    cycle_days: usize,
) -> SimOutcome {
    let w_start = BURN_IN_DAYS.min(MAX_SIM_DAYS - 1);
    let w_days = MAX_SIM_DAYS - w_start;
    let half = w_days / 2;
    let mut sum_all = 0.0;
    let mut sum_a = 0.0;
    let mut sum_b = 0.0;
    let mut sum_first = 0.0;
    let mut sum_second = 0.0;
    let mut avg_k = [0.0f64; 3];
    for d in w_start..MAX_SIM_DAYS {
        sum_all += hist.daily[d];
        sum_a += hist.daily_a[d];
        sum_b += hist.daily_b[d];
        if d - w_start < half {
            sum_first += hist.daily[d];
        } else {
            sum_second += hist.daily[d];
        }
        for (j, ak) in avg_k.iter_mut().enumerate().take(spec.num_kinds) {
            *ak += hist.daily_kind[d][j];
        }
    }
    let mean = sum_all / (w_days as f64);
    let drift =
        (sum_first / (half.max(1) as f64) - sum_second / ((w_days - half).max(1) as f64)).abs();
    let converged = mean.is_finite() && drift <= DRIFT_TOL * mean.abs().max(1.0);
    for ak in avg_k.iter_mut().take(spec.num_kinds) {
        *ak /= w_days as f64;
    }
    let last_idx = MAX_SIM_DAYS - 1;
    let prev_idx = last_idx.saturating_sub(1);
    let steady_moods = (0..crew.k)
        .map(|s| SteadyOpMood {
            op_idx: crew.ids[s],
            is_shift_a: crew.is_a[s],
            start_mood: hist.start_mood_history[last_idx][s],
            prev_midnight_mood: if crew.is_a[s] {
                hist.start_mood_history[last_idx][s]
            } else {
                hist.midnight_after_day[prev_idx][s]
            },
        })
        .collect();
    let steady_phase = if cycle_days > 0 {
        last_idx % cycle_days
    } else {
        0
    };
    SimOutcome {
        avg: mean,
        avg_shift_a: sum_a / (w_days as f64),
        avg_shift_b: sum_b / (w_days as f64),
        avg_by_kind: avg_k,
        converged,
        cycle_len: 0,
        sim_days: MAX_SIM_DAYS as u32,
        steady_start_moods: steady_moods,
        steady_phase,
    }
}

/// Exact multi-day facility simulation matching Endfield game physics.
pub(crate) fn simulate_facility(
    ops: &[ResolvedOperator],
    spec: &RoomSpec,
    schedule: RoomSchedule<'_>,
    timeline: &Timeline,
) -> SimOutcome {
    let crew = SimCrew::from_masks(ops, spec, schedule.crew_a, schedule.crew_b);
    if crew.k == 0 {
        return SimOutcome {
            avg: 0.0,
            avg_shift_a: 0.0,
            avg_shift_b: 0.0,
            avg_by_kind: [0.0; 3],
            converged: true,
            cycle_len: 1,
            sim_days: 1,
            steady_start_moods: vec![],
            steady_phase: 0,
        };
    }

    let st_a = crew_stats_mask(ops, schedule.crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, schedule.crew_b, 0, spec);
    let d_a = st_a.drain;
    let d_b = st_b.drain;
    let len_a = schedule.hour as f64;

    let mut mood = [1.0f64; 6];
    let mut daily = vec![0.0f64; MAX_SIM_DAYS];
    let mut daily_a = vec![0.0f64; MAX_SIM_DAYS];
    let mut daily_b = vec![0.0f64; MAX_SIM_DAYS];
    let mut daily_kind = vec![[0.0f64; 3]; MAX_SIM_DAYS];
    let mut start_mood_history = vec![[1.0f64; 6]; MAX_SIM_DAYS];
    let mut midnight_after_day = vec![[1.0f64; 6]; MAX_SIM_DAYS];

    let cycle_days = schedule.assist.map(|a| a.cycle.len()).unwrap_or(0);
    let assist_a = schedule.assist.map(|a| a.on_shift_a).unwrap_or(false);
    let assist_b = schedule.assist.map(|a| !a.on_shift_a).unwrap_or(false);

    let mut seen: FxHashMap<(usize, [i64; 6]), usize> = FxHashMap::default();

    for day in 0..MAX_SIM_DAYS {
        start_mood_history[day] = mood;
        let phase = if cycle_days > 0 { day % cycle_days } else { 0 };
        let target_mask = schedule.assist.map(|a| a.cycle[phase]).unwrap_or(0);

        let mut day_k_a = [0.0f64; 3];
        let (usable_a, leave_a) = simulate_shift(
            &crew,
            spec,
            ShiftSimParams {
                shift_a: true,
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
                shift_a: false,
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
        daily_a[day] = day_k_a[0] + day_k_a[1] + day_k_a[2];
        daily_b[day] = day_k_b[0] + day_k_b[1] + day_k_b[2];

        // Next day mood after recovery, recording exact midnight (`t = 24.0`) mood for shift B traces
        for s in 0..crew.k {
            if crew.is_a[s] {
                let next = (usable_a[s] - d_a * leave_a[s]
                    + timeline.integrate_wrap(leave_a[s], 24.0))
                .clamp(0.0, 1.0);
                midnight_after_day[day][s] = next;
                mood[s] = next;
            } else {
                let midnight = (usable_b[s] - d_b * (leave_b[s] - len_a)
                    + timeline.integrate_wrap(leave_b[s], 24.0))
                .clamp(0.0, 1.0);
                midnight_after_day[day][s] = midnight;
                mood[s] = (midnight + timeline.integrate_wrap(24.0, 24.0 + len_a)).clamp(0.0, 1.0);
            }
        }

        daily_kind[day] = day_k;
        daily[day] = daily_a[day] + daily_b[day];

        let mut q = [0i64; 6];
        for s in 0..crew.k {
            q[s] = (mood[s] * 1_000_000_000.0).round() as i64;
        }
        let next_phase = if cycle_days > 0 {
            (day + 1) % cycle_days
        } else {
            0
        };
        if let Some(&start) = seen.get(&(next_phase, q)) {
            let cycle_len = day + 1 - start;
            let mut sum = 0.0;
            let mut sum_a = 0.0;
            let mut sum_b = 0.0;
            let mut avg_k = [0.0f64; 3];
            for d in start..=day {
                sum += daily[d];
                sum_a += daily_a[d];
                sum_b += daily_b[d];
                for (j, ak) in avg_k.iter_mut().enumerate().take(spec.num_kinds) {
                    *ak += daily_kind[d][j];
                }
            }
            let cl = cycle_len as f64;
            for ak in avg_k.iter_mut().take(spec.num_kinds) {
                *ak /= cl;
            }
            // In the periodic cycle [start..=day], `day` immediately precedes `start`,
            // so `midnight_after_day[day]` is the exact midnight mood entering `start`.
            let steady_moods = (0..crew.k)
                .map(|s| SteadyOpMood {
                    op_idx: crew.ids[s],
                    is_shift_a: crew.is_a[s],
                    start_mood: start_mood_history[start][s],
                    prev_midnight_mood: if crew.is_a[s] {
                        start_mood_history[start][s]
                    } else {
                        midnight_after_day[day][s]
                    },
                })
                .collect();
            let steady_phase = if cycle_days > 0 {
                start % cycle_days
            } else {
                0
            };
            return SimOutcome {
                avg: sum / cl,
                avg_shift_a: sum_a / cl,
                avg_shift_b: sum_b / cl,
                avg_by_kind: avg_k,
                converged: true,
                cycle_len: cycle_len as u32,
                sim_days: (day + 1) as u32,
                steady_start_moods: steady_moods,
                steady_phase,
            };
        }
        seen.insert((next_phase, q), day + 1);
    }

    build_drift_fallback(
        &crew,
        spec,
        &SimHistory {
            daily: &daily,
            daily_a: &daily_a,
            daily_b: &daily_b,
            daily_kind: &daily_kind,
            start_mood_history: &start_mood_history,
            midnight_after_day: &midnight_after_day,
        },
        cycle_days,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dijiang::types::RoomKey;

    #[test]
    fn sim_crew_from_masks_guards_excess_and_oob_bits() {
        let ops = vec![
            ResolvedOperator {
                id: "op_0".to_string(),
                ..Default::default()
            },
            ResolvedOperator {
                id: "op_1".to_string(),
                ..Default::default()
            },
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
        let crew = SimCrew::from_masks(&ops, &spec, 0xFF, 0xFF00);
        assert!(crew.k <= 6);
        assert_eq!(crew.k, 2);
        assert_eq!(crew.ids[0], 0);
        assert_eq!(crew.ids[1], 1);

        // Even with 10 valid operators, k is strictly capped at 6 without panicking
        let many_ops: Vec<ResolvedOperator> = (0..10)
            .map(|i| ResolvedOperator {
                id: format!("op_{i}"),
                ..Default::default()
            })
            .collect();
        let capped = SimCrew::from_masks(&many_ops, &spec, 0b11111, 0b1111100000);
        assert_eq!(capped.k, 6);
    }
}
