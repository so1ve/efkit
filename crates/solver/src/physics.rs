use rustc_hash::FxHashMap;

use crate::types::{
    AssistResult, Category, ClueBalanceMode, ClueBoosterInfo, ClueDistribution, CluePolicy,
    GrowAllocation, GrowOutputItem, MfgKind, MoodPoint, OperatorInput, OperatorMoodCurve,
    ProductionSummary, RoomResult, TimelineSegment,
};

pub const REC_BASE: f64 = 0.12;
pub const COST_BASE: f64 = 0.072;
pub const HEAD: f64 = 0.40;
pub const CENTER_CAP: f64 = 1.0 / COST_BASE; // 13.888888... hours
pub const ASSIST_MOOD: f64 = 0.30;
pub const EPS: f64 = 1e-9;

pub const PROGRESS_PER_HOUR: f64 = 100.0 * 3600.0; // 360,000
pub const CLUE_HOURS_PER_UNIT: f64 = 8_800_000.0 / PROGRESS_PER_HOUR; // 24.444444...
pub const EXP_PER_SANITY: f64 = 170_000.0 / 80.0; // 2125.0

pub const MAX_SIM_DAYS: usize = 600;
pub const BURN_IN_DAYS: usize = 200;
pub const DRIFT_TOL: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    Guest,
    Mfg1,
    Mfg2,
    Grow,
}

#[derive(Debug, Clone)]
pub struct RoomSpec {
    pub kind: RoomKind,
    pub key: &'static str,
    pub label: &'static str,
    pub category: Category,
    pub level: u8,
    pub slots: u8,
    /// Weights for sub-kinds:
    /// - Guest: [1.0, 0.0, 0.0]
    /// - Mfg:   [1.0, 0.0, 0.0] (either OpExp or WpExp)
    /// - Grow:  [crystal_slots, fungus_slots, mineral_slots]
    pub weights: [f64; 3],
    pub num_kinds: usize,
}

impl RoomSpec {
    pub fn total_weight(&self) -> f64 {
        self.weights[0] + self.weights[1] + self.weights[2]
    }
}

#[derive(Debug, Clone)]
pub struct Timeline {
    pub h_center: u8,
    pub u_a: f64,
    pub u_b: f64,
    pub segs: Vec<TimelineSegment>,
    /// cum[h] = integral from 0 to h of recovery_rate dt, for h in 0..=24
    pub cum: [f64; 25],
}

impl Timeline {
    pub fn build(h_center: u8, u_a: f64, u_b: f64) -> Self {
        let h = h_center as f64;
        let mut segs = Vec::with_capacity(4);
        let mut push = |t0: f64, t1: f64, u: f64| {
            if t1 > t0 + EPS {
                segs.push(TimelineSegment {
                    t0,
                    t1,
                    recovery_bonus: u,
                    recovery_rate: REC_BASE * (1.0 + u),
                });
            }
        };
        let a1 = h.min(CENTER_CAP);
        push(0.0, a1, u_a);
        if h > a1 + EPS {
            push(a1, h, 0.0);
        }
        let b_len = 24.0 - h;
        let b1 = b_len.min(CENTER_CAP);
        push(h, h + b1, u_b);
        if b_len > b1 + EPS {
            push(h + b1, 24.0, 0.0);
        }

        let mut cum = [0.0f64; 25];
        for hour in 1..=24 {
            let u = hour as f64;
            let mut s = 0.0;
            for g in &segs {
                let a = g.t0.max(0.0);
                let b = g.t1.min(u);
                if b > a {
                    s += (b - a) * g.recovery_rate;
                }
            }
            cum[hour] = s;
        }
        Self {
            h_center,
            u_a,
            u_b,
            segs,
            cum,
        }
    }

    pub fn rate_at(&self, t_in_day: f64) -> f64 {
        let at = t_in_day.rem_euclid(24.0);
        for g in &self.segs {
            if at >= g.t0 - EPS && at < g.t1 - EPS {
                return g.recovery_rate;
            }
        }
        self.segs
            .last()
            .map(|g| g.recovery_rate)
            .unwrap_or(REC_BASE)
    }

    pub fn integrate_wrap(&self, t0: f64, t1: f64) -> f64 {
        if t1 <= t0 + EPS {
            return 0.0;
        }
        let mut total = 0.0;
        let mut t = t0;
        while t < t1 - EPS {
            let at = t.rem_euclid(24.0);
            let seg = self
                .segs
                .iter()
                .find(|x| at >= x.t0 - EPS && at < x.t1 - EPS)
                .unwrap_or_else(|| self.segs.last().unwrap());
            let remain = (seg.t1 - at).min(t1 - t);
            total += remain * seg.recovery_rate;
            t += remain;
        }
        total
    }

    /// Recovery during A's rest window [h, 24]
    #[inline]
    pub fn recovery_a_rest(&self, h: usize) -> f64 {
        self.cum[24] - self.cum[h]
    }

    /// Recovery during B's rest window [0, h]
    #[inline]
    pub fn recovery_b_rest(&self, h: usize) -> f64 {
        self.cum[h]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CrewStats {
    pub unit: f64,
    pub drain: f64,
    pub count: u8,
}

#[inline]
pub fn op_bonus_for_room(op: &OperatorInput, spec: &RoomSpec, kind_idx: usize) -> f64 {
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
pub fn op_mood_down_for_room(op: &OperatorInput, spec: &RoomSpec) -> f64 {
    match spec.kind {
        RoomKind::Guest => op.guest_mood_down,
        RoomKind::Mfg1 | RoomKind::Mfg2 => op.mfg_mood_down,
        RoomKind::Grow => op.grow_mood_down,
    }
}

pub fn crew_stats_mask(
    ops: &[OperatorInput],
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
        for j in 0..spec.num_kinds {
            b[j] += op_bonus_for_room(op, spec, j);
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
pub fn shift_work_upper_bound(
    d: f64,
    len: f64,
    r_window: f64,
    assist_avg_mood: f64,
) -> (f64, bool) {
    if len <= EPS {
        return (0.0, true);
    }
    let c = (d * len).min(1.0);
    let r_eff = r_window + assist_avg_mood;
    let stable = r_eff >= c - EPS;
    let cap = if d > EPS { 1.0 / d } else { f64::INFINITY };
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

#[derive(Debug, Clone)]
pub struct AssistPlanInternal {
    pub points: u8,
    /// true = shift A, false = shift B
    pub on_shift_a: bool,
    /// Cycle of bitmasks of operator indices receiving assist on day % cycle.len()
    pub cycle: Vec<u64>,
}

/// Build the optimal rotating assist plan for a shift of `crew_mask` using `points` (1 or 2).
pub fn build_assist_plan(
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
fn assist_budget(mood: f64, d: f64, len: f64, is_target: bool) -> (f64, Option<f64>) {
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

#[derive(Debug, Clone)]
pub struct SimOutcome {
    pub avg: f64,
    pub avg_by_kind: [f64; 3],
    pub converged: bool,
    pub cycle_len: u32,
    pub sim_days: u32,
    pub steady_start_moods: Vec<(usize, bool, f64)>, // (op_idx, is_shift_a, start_mood)
    pub steady_phase: usize,
}

/// Exact multi-day facility simulation matching Endfield game physics.
pub fn simulate_facility(
    ops: &[OperatorInput],
    spec: &RoomSpec,
    crew_a: u64,
    crew_b: u64,
    h: u8,
    timeline: &Timeline,
    assist: Option<&AssistPlanInternal>,
) -> SimOutcome {
    let mut ids = [0usize; 6];
    let mut is_a = [false; 6];
    let mut k = 0usize;

    let mut ma = crew_a;
    while ma != 0 {
        let idx = ma.trailing_zeros() as usize;
        ma &= ma - 1;
        ids[k] = idx;
        is_a[k] = true;
        k += 1;
    }
    let mut mb = crew_b;
    while mb != 0 {
        let idx = mb.trailing_zeros() as usize;
        mb &= mb - 1;
        ids[k] = idx;
        is_a[k] = false;
        k += 1;
    }

    if k == 0 {
        return SimOutcome {
            avg: 0.0,
            avg_by_kind: [0.0; 3],
            converged: true,
            cycle_len: 1,
            sim_days: 1,
            steady_start_moods: vec![],
            steady_phase: 0,
        };
    }

    let st_a = crew_stats_mask(ops, crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, crew_b, 0, spec);
    let d_a = st_a.drain;
    let d_b = st_b.drain;
    let len_a = h as f64;
    let len_b = (24 - h) as f64;

    let mut bonus = [[0.0f64; 6]; 3];
    for s in 0..k {
        let op = &ops[ids[s]];
        for j in 0..spec.num_kinds {
            bonus[j][s] = op_bonus_for_room(op, spec, j);
        }
    }

    let mut mood = [1.0f64; 6];
    let mut daily = vec![0.0f64; MAX_SIM_DAYS];
    let mut daily_kind = vec![[0.0f64; 3]; MAX_SIM_DAYS];
    let mut start_mood_history = vec![[1.0f64; 6]; MAX_SIM_DAYS];

    let cycle_days = assist.map(|a| a.cycle.len()).unwrap_or(0);
    let assist_a = assist.map(|a| a.on_shift_a).unwrap_or(false);
    let assist_b = assist.map(|a| !a.on_shift_a).unwrap_or(false);

    let mut seen: FxHashMap<(usize, [i64; 6]), usize> = FxHashMap::default();

    for day in 0..MAX_SIM_DAYS {
        start_mood_history[day] = mood;
        let phase = if cycle_days > 0 { day % cycle_days } else { 0 };
        let target_mask = assist.map(|a| a.cycle[phase]).unwrap_or(0);

        let mut leave_a = [0.0f64; 6];
        let mut usable_a = [0.0f64; 6];
        let mut times_a = [0.0f64; 6];
        let mut cnt_a = 0usize;

        for s in 0..k {
            if !is_a[s] {
                continue;
            }
            let eligible = assist_a && ((target_mask & (1u64 << ids[s])) != 0);
            let (usable, _) = assist_budget(mood[s], d_a, len_a, eligible);
            usable_a[s] = usable;
            let cap = if d_a > EPS {
                usable / d_a
            } else {
                f64::INFINITY
            };
            leave_a[s] = len_a.min(cap);
            times_a[cnt_a] = leave_a[s];
            cnt_a += 1;
        }
        times_a[..cnt_a].sort_by(|x, y| x.total_cmp(y));

        let mut day_k = [0.0f64; 3];
        {
            let mut prev = 0.0;
            let mut present = [false; 6];
            let mut n = 0usize;
            for s in 0..k {
                if is_a[s] {
                    present[s] = true;
                    n += 1;
                }
            }
            for ti in 0..cnt_a {
                let t = times_a[ti];
                if t > prev + EPS && n > 0 {
                    let hours = t - prev;
                    let head = 1.0 + HEAD * (n as f64);
                    for j in 0..spec.num_kinds {
                        let mut bsum = 0.0;
                        for s in 0..k {
                            if present[s] {
                                bsum += bonus[j][s];
                            }
                        }
                        day_k[j] += hours * head * spec.weights[j] * (1.0 + bsum);
                    }
                    prev = t;
                }
                for s in 0..k {
                    if present[s] && leave_a[s] <= t + EPS {
                        present[s] = false;
                        n -= 1;
                    }
                }
            }
            if len_a > prev + EPS && n > 0 {
                let hours = len_a - prev;
                let head = 1.0 + HEAD * (n as f64);
                for j in 0..spec.num_kinds {
                    let mut bsum = 0.0;
                    for s in 0..k {
                        if present[s] {
                            bsum += bonus[j][s];
                        }
                    }
                    day_k[j] += hours * head * spec.weights[j] * (1.0 + bsum);
                }
            }
        }

        // Shift B [h, 24)
        let mut leave_b = [0.0f64; 6];
        let mut usable_b = [0.0f64; 6];
        let mut times_b = [0.0f64; 6];
        let mut cnt_b = 0usize;

        for s in 0..k {
            if is_a[s] {
                continue;
            }
            let eligible = assist_b && ((target_mask & (1u64 << ids[s])) != 0);
            let (usable, _) = assist_budget(mood[s], d_b, len_b, eligible);
            usable_b[s] = usable;
            let cap = if d_b > EPS {
                usable / d_b
            } else {
                f64::INFINITY
            };
            leave_b[s] = len_a + len_b.min(cap);
            times_b[cnt_b] = leave_b[s];
            cnt_b += 1;
        }
        times_b[..cnt_b].sort_by(|x, y| x.total_cmp(y));

        {
            let mut prev = len_a;
            let mut present = [false; 6];
            let mut n = 0usize;
            for s in 0..k {
                if !is_a[s] {
                    present[s] = true;
                    n += 1;
                }
            }
            for ti in 0..cnt_b {
                let t = times_b[ti];
                if t > prev + EPS && n > 0 {
                    let hours = t - prev;
                    let head = 1.0 + HEAD * (n as f64);
                    for j in 0..spec.num_kinds {
                        let mut bsum = 0.0;
                        for s in 0..k {
                            if present[s] {
                                bsum += bonus[j][s];
                            }
                        }
                        day_k[j] += hours * head * spec.weights[j] * (1.0 + bsum);
                    }
                    prev = t;
                }
                for s in 0..k {
                    if present[s] && leave_b[s] <= t + EPS {
                        present[s] = false;
                        n -= 1;
                    }
                }
            }
            if 24.0 > prev + EPS && n > 0 {
                let hours = 24.0 - prev;
                let head = 1.0 + HEAD * (n as f64);
                for j in 0..spec.num_kinds {
                    let mut bsum = 0.0;
                    for s in 0..k {
                        if present[s] {
                            bsum += bonus[j][s];
                        }
                    }
                    day_k[j] += hours * head * spec.weights[j] * (1.0 + bsum);
                }
            }
        }

        // Next day mood after recovery
        for s in 0..k {
            let (base, consumed, recover) = if is_a[s] {
                (
                    usable_a[s],
                    d_a * leave_a[s],
                    timeline.integrate_wrap(leave_a[s], 24.0),
                )
            } else {
                (
                    usable_b[s],
                    d_b * (leave_b[s] - len_a),
                    timeline.integrate_wrap(leave_b[s], 24.0)
                        + timeline.integrate_wrap(24.0, 24.0 + len_a),
                )
            };
            mood[s] = (base - consumed + recover).clamp(0.0, 1.0);
        }

        daily_kind[day] = day_k;
        daily[day] = day_k[0] + day_k[1] + day_k[2];

        let mut q = [0i64; 6];
        for s in 0..k {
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
            let mut avg_k = [0.0f64; 3];
            for d in start..=day {
                sum += daily[d];
                for j in 0..spec.num_kinds {
                    avg_k[j] += daily_kind[d][j];
                }
            }
            let cl = cycle_len as f64;
            for j in 0..spec.num_kinds {
                avg_k[j] /= cl;
            }
            let steady_moods = (0..k)
                .map(|s| (ids[s], is_a[s], start_mood_history[start][s]))
                .collect();
            let steady_phase = if cycle_days > 0 {
                start % cycle_days
            } else {
                0
            };
            return SimOutcome {
                avg: sum / cl,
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

    // Fallback drift check
    let w_start = BURN_IN_DAYS.min(MAX_SIM_DAYS - 1);
    let w_days = MAX_SIM_DAYS - w_start;
    let half = w_days / 2;
    let mut sum_all = 0.0;
    let mut sum_first = 0.0;
    let mut sum_second = 0.0;
    let mut avg_k = [0.0f64; 3];
    for d in w_start..MAX_SIM_DAYS {
        sum_all += daily[d];
        if d - w_start < half {
            sum_first += daily[d];
        } else {
            sum_second += daily[d];
        }
        for j in 0..spec.num_kinds {
            avg_k[j] += daily_kind[d][j];
        }
    }
    let mean = sum_all / (w_days as f64);
    let drift =
        (sum_first / (half.max(1) as f64) - sum_second / ((w_days - half).max(1) as f64)).abs();
    let converged = mean.is_finite() && drift <= DRIFT_TOL * mean.abs().max(1.0);
    for j in 0..spec.num_kinds {
        avg_k[j] /= w_days as f64;
    }
    let last_idx = MAX_SIM_DAYS - 1;
    let steady_moods = (0..k)
        .map(|s| (ids[s], is_a[s], start_mood_history[last_idx][s]))
        .collect();
    let steady_phase = if cycle_days > 0 {
        last_idx % cycle_days
    } else {
        0
    };
    SimOutcome {
        avg: mean,
        avg_by_kind: avg_k,
        converged,
        cycle_len: 0,
        sim_days: MAX_SIM_DAYS as u32,
        steady_start_moods: steady_moods,
        steady_phase,
    }
}

/// Generate exact 24h mood curves (keyframes + 25 hourly points) for a facility in steady state.
pub fn trace_facility_mood_curves(
    ops: &[OperatorInput],
    spec: &RoomSpec,
    crew_a: u64,
    crew_b: u64,
    h: u8,
    timeline: &Timeline,
    assist: Option<&AssistPlanInternal>,
    sim: &SimOutcome,
) -> Vec<OperatorMoodCurve> {
    let st_a = crew_stats_mask(ops, crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, crew_b, 0, spec);
    let target_mask = assist
        .map(|a| a.cycle[sim.steady_phase % a.cycle.len()])
        .unwrap_or(0);
    let assist_a = assist.map(|a| a.on_shift_a).unwrap_or(false);
    let assist_b = assist.map(|a| !a.on_shift_a).unwrap_or(false);

    let mut curves = Vec::with_capacity(sim.steady_start_moods.len());
    for &(op_idx, is_a, start_mood) in &sim.steady_start_moods {
        let d = if is_a { st_a.drain } else { st_b.drain };
        let eligible = if is_a {
            assist_a && ((target_mask & (1u64 << op_idx)) != 0)
        } else {
            assist_b && ((target_mask & (1u64 << op_idx)) != 0)
        };
        curves.push(trace_single_operator_curve(
            &ops[op_idx].name,
            is_a,
            h as f64,
            d,
            start_mood,
            eligible,
            timeline,
        ));
    }
    curves
}

/// Generate exact 24h mood curves for Control Center operators (base drain COST_BASE, no mood-down skills).
pub fn trace_center_mood_curves(
    ops: &[OperatorInput],
    a_indices: &[usize],
    b_indices: &[usize],
    h_center: u8,
    timeline: &Timeline,
) -> Vec<OperatorMoodCurve> {
    let h = h_center as f64;
    let mut curves = Vec::with_capacity(a_indices.len() + b_indices.len());
    for &idx in a_indices {
        // Compute steady-state start mood for center shift A
        let mut mood = 1.0f64;
        for _ in 0..80 {
            let cap = 1.0 / COST_BASE;
            let leave = h.min(mood / COST_BASE).min(cap);
            let rec = timeline.integrate_wrap(leave, 24.0);
            mood = (mood - COST_BASE * leave + rec).clamp(0.0, 1.0);
        }
        curves.push(trace_single_operator_curve(
            &ops[idx].name,
            true,
            h,
            COST_BASE,
            mood,
            false,
            timeline,
        ));
    }
    for &idx in b_indices {
        let mut mood = 1.0f64;
        for _ in 0..80 {
            let len_b = 24.0 - h;
            let leave = h + len_b.min(mood / COST_BASE);
            let rec =
                timeline.integrate_wrap(leave, 24.0) + timeline.integrate_wrap(24.0, 24.0 + h);
            mood = (mood - COST_BASE * (leave - h) + rec).clamp(0.0, 1.0);
        }
        curves.push(trace_single_operator_curve(
            &ops[idx].name,
            false,
            h,
            COST_BASE,
            mood,
            false,
            timeline,
        ));
    }
    curves
}

fn trace_single_operator_curve(
    name: &str,
    is_a: bool,
    h: f64,
    d: f64,
    start_mood: f64,
    assist_eligible: bool,
    timeline: &Timeline,
) -> OperatorMoodCurve {
    // Evaluate mood at any t in [0, 24]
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

    // For shift B, `start_mood` is the mood at shift start `t = h`.
    // Compute mood at t = 0 by walking backwards from shift B's previous end or simulating 1 cycle from t=h.
    let eval_at = |t: f64| -> (f64, &'static str) {
        if is_a {
            let leave = leave_hour.unwrap_or(h);
            if t <= leave + EPS {
                let mut m = start_mood - d * t;
                if let Some(ah) = assist_hour {
                    if t >= ah - EPS {
                        m = (m + ASSIST_MOOD).min(1.0);
                    }
                }
                let state = if assist_hour.map(|ah| (t - ah).abs() < 1e-3).unwrap_or(false) {
                    "assist"
                } else {
                    "working"
                };
                (m.clamp(0.0, 1.0), state)
            } else {
                let m_at_leave = (usable - d * leave).clamp(0.0, 1.0);
                let rec = timeline.integrate_wrap(leave, t);
                let state = if burned_out && t < h - EPS {
                    "burnout"
                } else {
                    "resting"
                };
                ((m_at_leave + rec).clamp(0.0, 1.0), state)
            }
        } else {
            // Shift B works [h, 24), rests [0, h) (carrying over from t=24 of previous steady day)
            let leave = leave_hour.unwrap_or(24.0);
            if t < h - EPS {
                let m_at_leave = (usable - d * (leave - h)).clamp(0.0, 1.0);
                let rec_prev = timeline.integrate_wrap(leave, 24.0);
                let rec_now = timeline.integrate_wrap(24.0, 24.0 + t);
                ((m_at_leave + rec_prev + rec_now).clamp(0.0, 1.0), "resting")
            } else if t <= leave + EPS {
                let dt = t - h;
                let mut m = start_mood - d * dt;
                if let Some(ah) = assist_hour {
                    if t >= ah - EPS {
                        m = (m + ASSIST_MOOD).min(1.0);
                    }
                }
                let state = if assist_hour.map(|ah| (t - ah).abs() < 1e-3).unwrap_or(false) {
                    "assist"
                } else {
                    "working"
                };
                (m.clamp(0.0, 1.0), state)
            } else {
                let m_at_leave = (usable - d * (leave - h)).clamp(0.0, 1.0);
                let rec = timeline.integrate_wrap(leave, t);
                ((m_at_leave + rec).clamp(0.0, 1.0), "burnout")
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
        if let Some(last) = keyframes.last() {
            let last_pt: &MoodPoint = last;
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
            state: st.to_string(),
        });
    }

    let (m0, _) = eval_at(0.0);
    let (m24, _) = eval_at(24.0);
    OperatorMoodCurve {
        operator_name: name.to_string(),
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

/// Evaluate exact Clue 1..=7 daily distribution & balance metrics for Reception Room.
/// Game rule: "进驻即生效，同类不可叠加" (base weight 1.0 per clue; α = +0.5, β = +1.0, max per clue within shift).
pub fn evaluate_clue_distribution(
    ops: &[OperatorInput],
    crew_a: u64,
    crew_b: u64,
    h: u8,
    daily_eq_hours_total: f64,
    spec: &RoomSpec,
    timeline: &Timeline,
    assist: Option<&AssistPlanInternal>,
    clue_policy: &CluePolicy,
) -> (ClueDistribution, f64) {
    // Estimate share of daily output from A vs B using steady-state single-shift simulation split
    let st_a = crew_stats_mask(ops, crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, crew_b, 0, spec);
    let assist_a_avg = match assist {
        Some(ap) if ap.on_shift_a && st_a.count > 0 => {
            ASSIST_MOOD * (ap.points as f64) / (st_a.count as f64)
        }
        _ => 0.0,
    };
    let assist_b_avg = match assist {
        Some(ap) if !ap.on_shift_a && st_b.count > 0 => {
            ASSIST_MOOD * (ap.points as f64) / (st_b.count as f64)
        }
        _ => 0.0,
    };
    let (wa, _) = shift_work_upper_bound(
        st_a.drain,
        h as f64,
        timeline.recovery_a_rest(h as usize),
        assist_a_avg,
    );
    let (wb, _) = shift_work_upper_bound(
        st_b.drain,
        (24 - h) as f64,
        timeline.recovery_b_rest(h as usize),
        assist_b_avg,
    );
    let ya = st_a.unit * wa;
    let yb = st_b.unit * wb;
    let ysum = (ya + yb).max(EPS);
    let total_clues = daily_eq_hours_total / CLUE_HOURS_PER_UNIT;
    let clues_a = total_clues * (ya / ysum);
    let clues_b = total_clues * (yb / ysum);

    let shift_weights = |mask: u64| -> ([f64; 7], bool) {
        let mut w = [1.0f64; 7];
        let mut clue7_boosted = false;
        let mut m = mask;
        while m != 0 {
            let idx = m.trailing_zeros() as usize;
            m &= m - 1;
            let op = &ops[idx];
            if op.clue_index >= 1 && op.clue_index <= 7 && op.clue_tier > 0 {
                let c = (op.clue_index - 1) as usize;
                let boost = if op.clue_tier >= 2 { 1.0 } else { 0.5 };
                if 1.0 + boost > w[c] {
                    w[c] = 1.0 + boost;
                }
                if op.clue_index == 7 {
                    clue7_boosted = true;
                }
            }
        }
        (w, clue7_boosted)
    };

    let (wa_clue, c7_a) = shift_weights(crew_a);
    let (wb_clue, c7_b) = shift_weights(crew_b);
    let sum_wa: f64 = wa_clue.iter().sum();
    let sum_wb: f64 = wb_clue.iter().sum();

    let mut per_clue = [0.0f64; 7];
    for c in 0..7 {
        per_clue[c] = clues_a * (wa_clue[c] / sum_wa) + clues_b * (wb_clue[c] / sum_wb);
    }

    let mut shares = [0.0f64; 7];
    if total_clues > EPS {
        for c in 0..7 {
            shares[c] = per_clue[c] / total_clues;
        }
    }

    let mut active_boosters = Vec::new();
    for (mask, shift_label) in [(crew_a, "A"), (crew_b, "B")] {
        let mut m = mask;
        while m != 0 {
            let idx = m.trailing_zeros() as usize;
            m &= m - 1;
            let op = &ops[idx];
            if op.clue_index >= 1 && op.clue_index <= 7 && op.clue_tier > 0 {
                active_boosters.push(ClueBoosterInfo {
                    operator_name: op.name.clone(),
                    shift: shift_label.to_string(),
                    clue_index: op.clue_index,
                    tier: op.clue_tier,
                });
            }
        }
    }

    // Balance score (0..100): ratio of min to max across target clues (or normalized entropy/CV)
    let uniformity = |slice: &[f64]| -> f64 {
        let mean = slice.iter().sum::<f64>() / (slice.len() as f64);
        if mean <= EPS {
            return 0.0;
        }
        let var = slice.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / (slice.len() as f64);
        let cv = var.sqrt() / mean;
        ((1.0 - cv).clamp(0.0, 1.0) * 1000.0).round() / 10.0
    };

    let balance_1_6 = uniformity(&per_clue[0..6]);
    let balance_1_7 = uniformity(&per_clue[0..7]);

    // Compute optimization scalar score for clue policy!
    let policy_score = compute_clue_policy_score(&per_clue, c7_a || c7_b, clue_policy);

    let dist = ClueDistribution {
        total_daily: (total_clues * 1000.0).round() / 1000.0,
        per_clue: per_clue.map(|x| (x * 1000.0).round() / 1000.0),
        shares: shares.map(|x| (x * 10000.0).round() / 10000.0),
        balance_score_1_6: balance_1_6,
        balance_score_1_7: balance_1_7,
        clue7_boosted: c7_a || c7_b,
        active_boosters,
    };
    (dist, policy_score)
}

/// Zero-allocation fast clue score from precomputed 14-bit clue signatures (2 bits per clue 1..=7).
#[inline]
pub fn fast_clue_score_from_sigs(
    sig_a: u32,
    sig_b: u32,
    total_eq_hours: f64,
    frac_a: f64,
    policy: &CluePolicy,
) -> f64 {
    let mut wa = [1.0f64; 7];
    let mut wb = [1.0f64; 7];
    let mut sum_wa = 0.0;
    let mut sum_wb = 0.0;
    for c in 0..7 {
        let ta = (sig_a >> (c * 2)) & 3;
        let tb = (sig_b >> (c * 2)) & 3;
        wa[c] = match ta {
            2 => 2.0,
            1 => 1.5,
            _ => 1.0,
        };
        wb[c] = match tb {
            2 => 2.0,
            1 => 1.5,
            _ => 1.0,
        };
        sum_wa += wa[c];
        sum_wb += wb[c];
    }
    let total_clues = total_eq_hours / CLUE_HOURS_PER_UNIT;
    let clues_a = total_clues * frac_a;
    let clues_b = total_clues * (1.0 - frac_a);
    let mut per_clue = [0.0f64; 7];
    for c in 0..7 {
        per_clue[c] = clues_a * (wa[c] / sum_wa) + clues_b * (wb[c] / sum_wb);
    }
    let clue7_boosted = ((sig_a >> 12) & 3) > 0 || ((sig_b >> 12) & 3) > 0;
    compute_clue_policy_score(&per_clue, clue7_boosted, policy)
}

/// Scalar quality score for clue balance & preferences (higher is better).
/// Rewards balanced production across positively-weighted clues (especially 1..=6),
/// rewards avoiding Clue 7 when its weight is 0, and rewards higher total useful clues.
pub fn compute_clue_policy_score(
    per_clue: &[f64; 7],
    clue7_boosted: bool,
    policy: &CluePolicy,
) -> f64 {
    // Active temporary snipe mode: directly maximize expected daily output of the requested clue(s)!
    if !policy.snipe_clues.is_empty() {
        let mut target_sum = 0.0;
        let mut min_target = f64::INFINITY;
        let mut want7 = false;
        let mut cnt = 0usize;
        for &c in &policy.snipe_clues {
            if (1..=7).contains(&c) {
                let v = per_clue[(c - 1) as usize];
                target_sum += v;
                if v < min_target {
                    min_target = v;
                }
                if c == 7 {
                    want7 = true;
                }
                cnt += 1;
            }
        }
        if cnt > 0 {
            let total: f64 = per_clue.iter().sum();
            let c7_pen = if !want7 && clue7_boosted { -0.25 } else { 0.0 };
            // Strongly reward total target clue yield + weakest target clue (if multi-sniping), tiny tie-break on total clues
            return target_sum * 100.0 + min_target * 25.0 + total * 0.5 + c7_pen;
        }
    }

    let weights = match policy.mode {
        ClueBalanceMode::Balanced16 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        ClueBalanceMode::Balanced17 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        ClueBalanceMode::Custom => policy.weights,
    };

    let mut w_sum = 0.0;
    let mut weighted_useful = 0.0;
    let mut min_ratio = f64::INFINITY;
    let mut log_sum = 0.0;

    for c in 0..7 {
        let w = weights[c].max(0.0);
        if w > EPS {
            w_sum += w;
            weighted_useful += w * per_clue[c];
            let ratio = per_clue[c] / w;
            if ratio < min_ratio {
                min_ratio = ratio;
            }
            log_sum += w * (per_clue[c].max(1e-6)).ln();
        }
    }

    if w_sum <= EPS {
        return per_clue.iter().sum();
    }

    // Geometric mean across target clues naturally maximizes both total useful output AND uniformity!
    // (By AM-GM inequality, for fixed sum, geometric mean is uniquely maximized when all clues are equal!)
    let geom_mean = (log_sum / w_sum).exp();
    // Add strong bonus for bottleneck (min_ratio) + useful total, and explicit penalty if a 0-weight clue (Clue 7) was boosted
    let avoid_penalty = if weights[6] <= EPS && clue7_boosted {
        -0.5
    } else {
        0.0
    };
    // Small penalty for producing 0-weight clues (encourages shifting probability mass into 1..6)
    let wasted: f64 = (0..7)
        .filter(|&c| weights[c] <= EPS)
        .map(|c| per_clue[c])
        .sum();

    geom_mean * 10.0 + min_ratio * 4.0 + weighted_useful * 1.5 - wasted * 1.5 + avoid_penalty
}

pub fn build_room_specs(
    levels: crate::types::FacilityLevels,
    mfg: [MfgKind; 2],
    grow: GrowAllocation,
) -> Vec<RoomSpec> {
    let mut specs = Vec::with_capacity(4);
    if levels.guest > 0 {
        specs.push(RoomSpec {
            kind: RoomKind::Guest,
            key: "guest",
            label: "会客室",
            category: Category::Clue,
            level: levels.guest,
            slots: levels.guest,
            weights: [1.0, 0.0, 0.0],
            num_kinds: 1,
        });
    }
    let mfg_cat = |k: MfgKind| match k {
        MfgKind::OpExp => Category::OpExp,
        MfgKind::WpExp => Category::WpExp,
    };
    specs.push(RoomSpec {
        kind: RoomKind::Mfg1,
        key: "mfg1",
        label: "制造舱 Ⅰ",
        category: mfg_cat(mfg[0]),
        level: levels.mfg1,
        slots: levels.mfg1,
        weights: [1.0, 0.0, 0.0],
        num_kinds: 1,
    });
    specs.push(RoomSpec {
        kind: RoomKind::Mfg2,
        key: "mfg2",
        label: "制造舱 Ⅱ",
        category: mfg_cat(mfg[1]),
        level: levels.mfg2,
        slots: levels.mfg2,
        weights: [1.0, 0.0, 0.0],
        num_kinds: 1,
    });
    if levels.grow > 0 && grow.total() > 0 {
        specs.push(RoomSpec {
            kind: RoomKind::Grow,
            key: "grow",
            label: "培养舱",
            category: Category::Grow,
            level: levels.grow,
            slots: levels.grow,
            weights: [grow.crystal as f64, grow.fungus as f64, grow.mineral as f64],
            num_kinds: 3,
        });
    }
    specs
}

pub fn build_production_summary(
    rooms: &[RoomResult],
    levels: crate::types::FacilityLevels,
    grow: GrowAllocation,
) -> ProductionSummary {
    // Manufacturing recipe table (verified against ENDFIELD_PRODUCTION_REFERENCE.md)
    let exp_per_eq_hour = |level: u8| -> f64 {
        let (total_progress, exp_per_item) = match level {
            1 => (92_000.0, 200.0),
            2 => (420_000.0, 1_000.0),
            _ => (3_520_000.0, 10_000.0),
        };
        PROGRESS_PER_HOUR / total_progress * exp_per_item
    };

    let mut op_exp_daily = 0.0;
    let mut wp_exp_daily = 0.0;
    let mut clue_daily = 0.0;
    let mut grow_items = Vec::new();

    for r in rooms {
        match r.category {
            Category::OpExp => {
                op_exp_daily += r.daily_eq_hours * exp_per_eq_hour(r.level);
            }
            Category::WpExp => {
                wp_exp_daily += r.daily_eq_hours * exp_per_eq_hour(r.level);
            }
            Category::Clue => {
                clue_daily += r.daily_eq_hours / CLUE_HOURS_PER_UNIT;
            }
            Category::Grow => {
                let (total_progress, grade) = match levels.grow {
                    1 => (6_250_000.0, "紫1"),
                    2 => (10_000_000.0, "紫2"),
                    _ => (45_000_000.0, "金色"),
                };
                let specs = [
                    ("晶植", grow.crystal, 3.0),
                    ("菌类", grow.fungus, 1.0),
                    ("矿物", grow.mineral, 1.0),
                ];
                for (kind, slots, out_cnt) in specs {
                    if slots == 0 {
                        continue;
                    }
                    let eq_h = r
                        .avg_by_kind
                        .iter()
                        .find(|(k, _)| k == kind)
                        .map(|(_, v)| *v)
                        .unwrap_or(0.0);
                    let units = eq_h * PROGRESS_PER_HOUR / total_progress * out_cnt;
                    grow_items.push(GrowOutputItem {
                        kind: kind.to_string(),
                        name: format!("{grade}{kind}"),
                        slots,
                        eq_hours: (eq_h * 100.0).round() / 100.0,
                        daily_units: (units * 1000.0).round() / 1000.0,
                    });
                }
            }
        }
    }

    let op_exp_sanity = op_exp_daily / EXP_PER_SANITY;
    let wp_exp_sanity = wp_exp_daily / EXP_PER_SANITY;
    ProductionSummary {
        op_exp_daily: (op_exp_daily * 100.0).round() / 100.0,
        op_exp_sanity: (op_exp_sanity * 100.0).round() / 100.0,
        wp_exp_daily: (wp_exp_daily * 100.0).round() / 100.0,
        wp_exp_sanity: (wp_exp_sanity * 100.0).round() / 100.0,
        total_exp_sanity: ((op_exp_sanity + wp_exp_sanity) * 100.0).round() / 100.0,
        clue_daily: (clue_daily * 1000.0).round() / 1000.0,
        grow_items,
    }
}

pub fn assist_to_result(ops: &[OperatorInput], ap: &AssistPlanInternal) -> AssistResult {
    let cycle = ap
        .cycle
        .iter()
        .map(|&mask| {
            let mut names = Vec::new();
            let mut m = mask;
            while m != 0 {
                let idx = m.trailing_zeros() as usize;
                m &= m - 1;
                names.push(ops[idx].name.clone());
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
