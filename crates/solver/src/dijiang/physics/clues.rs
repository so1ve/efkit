use super::super::types::{
    ClueBalanceMode, ClueBoosterInfo, ClueDistribution, CluePolicy, ResolvedOperator,
};
use super::facility::{
    RoomSchedule, crew_stats_mask, shift_assist_avg_mood, shift_work_upper_bound,
};
use super::{CLUE_HOURS_PER_UNIT, EPS, RoomSpec, Timeline};

#[inline]
pub(crate) fn resolve_clue_weights(policy: &CluePolicy) -> [f64; 7] {
    match policy.mode {
        ClueBalanceMode::Balanced16 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        ClueBalanceMode::Balanced17 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        ClueBalanceMode::Custom => policy.weights,
    }
}

/// Evaluate exact Clue 1..=7 daily distribution & balance metrics for Reception Room.
/// Bonuses apply on assignment. Each clue starts at 1.0 and uses the highest
/// bonus in the shift (α adds 0.5, β adds 1.0).
pub(crate) fn evaluate_clue_distribution(
    ops: &[ResolvedOperator],
    spec: &RoomSpec,
    schedule: RoomSchedule<'_>,
    daily_eq_hours_total: f64,
    timeline: &Timeline,
    clue_policy: &CluePolicy,
) -> (ClueDistribution, f64) {
    // Estimate share of daily output from A vs B using steady-state single-shift simulation split
    let st_a = crew_stats_mask(ops, schedule.crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, schedule.crew_b, 0, spec);
    let assist_a_avg = shift_assist_avg_mood(schedule.assist, true, st_a.count);
    let assist_b_avg = shift_assist_avg_mood(schedule.assist, false, st_b.count);

    let (wa, _) = shift_work_upper_bound(
        st_a.drain,
        schedule.hour as f64,
        timeline.recovery_a_rest(schedule.hour as usize),
        assist_a_avg,
    );
    let (wb, _) = shift_work_upper_bound(
        st_b.drain,
        (24 - schedule.hour) as f64,
        timeline.recovery_b_rest(schedule.hour as usize),
        assist_b_avg,
    );
    let ya = st_a.unit * wa;
    let yb = st_b.unit * wb;
    let ysum = (ya + yb).max(EPS);
    let total_clues = daily_eq_hours_total / CLUE_HOURS_PER_UNIT;
    let clues_a = total_clues * (ya / ysum);
    let clues_b = total_clues * (yb / ysum);

    let (wa_clue, c7_a) = shift_clue_weights(ops, schedule.crew_a);
    let (wb_clue, c7_b) = shift_clue_weights(ops, schedule.crew_b);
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

    let active_boosters = collect_active_boosters(ops, schedule.crew_a, schedule.crew_b);
    let balance_1_6 = clue_uniformity(&per_clue[0..6]);
    let balance_1_7 = clue_uniformity(&per_clue[0..7]);
    let clue7_boosted = c7_a || c7_b;
    let policy_score = compute_clue_policy_score(&per_clue, clue7_boosted, clue_policy);

    let dist = ClueDistribution {
        total_daily: (total_clues * 1000.0).round() / 1000.0,
        per_clue: per_clue.map(|x| (x * 1000.0).round() / 1000.0),
        shares: shares.map(|x| (x * 10000.0).round() / 10000.0),
        balance_score_1_6: balance_1_6,
        balance_score_1_7: balance_1_7,
        clue7_boosted,
        active_boosters,
    };
    (dist, policy_score)
}

fn shift_clue_weights(ops: &[ResolvedOperator], mask: u64) -> ([f64; 7], bool) {
    let mut w = [1.0f64; 7];
    let mut clue7_boosted = false;
    let mut m = mask;
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        let op = &ops[idx];
        if (1..=7).contains(&op.clue_index) && op.clue_tier > 0 {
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
}

fn collect_active_boosters(
    ops: &[ResolvedOperator],
    crew_a: u64,
    crew_b: u64,
) -> Vec<ClueBoosterInfo> {
    let mut active_boosters = Vec::new();
    for (mask, shift_label) in [(crew_a, "A"), (crew_b, "B")] {
        let mut m = mask;
        while m != 0 {
            let idx = m.trailing_zeros() as usize;
            m &= m - 1;
            let op = &ops[idx];
            if (1..=7).contains(&op.clue_index) && op.clue_tier > 0 {
                active_boosters.push(ClueBoosterInfo {
                    operator_id: op.id.clone(),
                    shift: shift_label.to_string(),
                    clue_index: op.clue_index,
                    tier: op.clue_tier,
                });
            }
        }
    }
    active_boosters
}

/// Balance score (0..100) from coefficient of variation across target clues.
fn clue_uniformity(slice: &[f64]) -> f64 {
    let mean = slice.iter().sum::<f64>() / (slice.len() as f64);
    if mean <= EPS {
        return 0.0;
    }
    let var = slice.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / (slice.len() as f64);
    let cv = var.sqrt() / mean;
    ((1.0 - cv).clamp(0.0, 1.0) * 1000.0).round() / 10.0
}

/// Zero-allocation fast clue score from precomputed 14-bit clue signatures (2 bits per clue 1..=7).
#[inline]
pub(crate) fn fast_clue_score_from_sigs(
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
fn compute_clue_policy_score(per_clue: &[f64; 7], clue7_boosted: bool, policy: &CluePolicy) -> f64 {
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
            return target_sum * 100.0 + min_target * 25.0 + total * 0.5 + c7_pen;
        }
    }

    let weights = resolve_clue_weights(policy);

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
    let geom_mean = (log_sum / w_sum).exp();
    let avoid_penalty = if weights[6] <= EPS && clue7_boosted {
        -0.5
    } else {
        0.0
    };
    let wasted: f64 = (0..7)
        .filter(|&c| weights[c] <= EPS)
        .map(|c| per_clue[c])
        .sum();

    geom_mean * 10.0 + min_ratio * 4.0 + weighted_useful * 1.5 - wasted * 1.5 + avoid_penalty
}
