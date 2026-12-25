use rustc_hash::{FxHashMap, FxHashSet};

use super::super::super::physics::{EPS, Timeline};
use super::super::super::types::{
    CluePolicy, GrowAllocation, MfgKind, ResolvedOperator, RoomKey, SolveInput,
};
use super::super::{CenterCandidate, ParsedLock};
use super::enumerate_subsets;

fn center_opportunity_cost(
    op: &ResolvedOperator,
    mfg: [MfgKind; 2],
    grow: GrowAllocation,
    clue_policy: &CluePolicy,
) -> f64 {
    let mut cost = 0.0;
    if mfg.contains(&MfgKind::OpExp) {
        cost += op.mfg_op_exp * 10.0;
    }
    if mfg.contains(&MfgKind::WpExp) {
        cost += op.mfg_wp_exp * 10.0;
    }
    cost += op.mfg_mood_down * 6.0;
    if grow.crystal > 0 {
        cost += op.grow_crystal * (grow.crystal as f64) * 1.5;
    }
    if grow.fungus > 0 {
        cost += op.grow_fungus * (grow.fungus as f64) * 1.5;
    }
    if grow.mineral > 0 {
        cost += op.grow_mineral * (grow.mineral as f64) * 1.5;
    }
    if grow.total() > 0 {
        cost += op.grow_mood_down * 4.0;
    }
    cost += op.guest_efficiency * 12.0 + op.guest_mood_down * 2.0;
    if (1..=7).contains(&op.clue_index) && op.clue_tier > 0 {
        if clue_policy.snipe_clues.contains(&op.clue_index) {
            // Very high opportunity cost: keep targeted clue boosters OUT of Center when another +12% can cover!
            cost += 50.0;
        } else if op.clue_index != 7 {
            cost += 0.2;
        }
    }
    cost
}

pub(in super::super) fn enumerate_centers(
    ops: &[ResolvedOperator],
    input: &SolveInput,
    clue_policy: &CluePolicy,
    locks: &FxHashMap<RoomKey, ParsedLock>,
    global_locked: u64,
) -> Vec<CenterCandidate> {
    let slots = input.levels.center.min(3) as usize;
    let c_lock = locks
        .get(&RoomKey::ControlCenter)
        .cloned()
        .unwrap_or_default();
    let other_locked = global_locked & !(c_lock.lock_a | c_lock.lock_b);
    let op_costs: Vec<f64> = ops
        .iter()
        .map(|op| center_opportunity_cost(op, input.mfg, input.grow, clue_policy))
        .collect();

    let rec_pool: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|&(i, op)| {
            let bit = 1u64 << i;
            if (other_locked & bit) != 0 {
                return false;
            }
            op.center_recovery > EPS || ((c_lock.lock_a | c_lock.lock_b) & bit) != 0
        })
        .map(|(i, _)| i)
        .collect();

    let mut subs_a = Vec::new();
    let mut subs_b = Vec::new();
    enumerate_subsets(&rec_pool, slots, c_lock.lock_a, &mut subs_a);
    enumerate_subsets(&rec_pool, slots, c_lock.lock_b, &mut subs_b);

    let by_key = collect_centers_by_key(ops, &op_costs, &c_lock, &subs_a, &subs_b);
    prune_and_stratify_centers(by_key)
}

fn collect_centers_by_key(
    ops: &[ResolvedOperator],
    op_costs: &[f64],
    c_lock: &ParsedLock,
    subs_a: &[u64],
    subs_b: &[u64],
) -> FxHashMap<(u8, i64, i64), Vec<(f64, CenterCandidate)>> {
    let mask_cost = |mut m: u64| -> f64 {
        let mut s = 0.0;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            s += op_costs[i];
        }
        s
    };
    let sum_rec = |mut m: u64| -> f64 {
        let mut s = 0.0;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            s += ops[i].center_recovery;
        }
        s
    };

    let mut by_key: FxHashMap<(u8, i64, i64), Vec<(f64, CenterCandidate)>> = FxHashMap::default();
    let symmetric_locks = c_lock.lock_a == 0 && c_lock.lock_b == 0 && c_lock.hour.is_none();

    for &ma in subs_a {
        let ua = sum_rec(ma);
        for &mb in subs_b {
            if (ma & mb) != 0 {
                continue;
            }
            let ub = sum_rec(mb);
            if symmetric_locks && ub > ua + EPS {
                continue;
            }
            let hours: &[u8] = if let Some(ref lh) = c_lock.hour {
                std::slice::from_ref(lh)
            } else if (ua - ub).abs() <= EPS {
                &[12]
            } else if ub <= EPS {
                // When one shift has 0% bonus, h=14 maximizes peak window [0, 13.89h) for short production rest windows,
                // and h=13 avoids any center red-face tail.
                &[14, 13]
            } else {
                &[13, 14, 12]
            };

            let used = ma | mb;
            let cost = mask_cost(used);
            let ua_q = (ua * 10000.0).round() as i64;
            let ub_q = (ub * 10000.0).round() as i64;

            for &h in hours {
                let entry = by_key.entry((h, ua_q, ub_q)).or_default();
                if entry.iter().any(|(_, e)| (e.used & used) == e.used) {
                    continue;
                }
                entry.retain(|(_, e)| (e.used & used) != used);
                entry.push((
                    cost,
                    CenterCandidate {
                        h_center: h,
                        rec_a: ma,
                        rec_b: mb,
                        used,
                        timeline: Timeline::build(h, ua, ub),
                    },
                ));
            }
        }
    }
    by_key
}

fn dominates_timeline(a: &Timeline, b: &Timeline) -> bool {
    for h in 1..=23 {
        if a.cum[h] + 1e-6 < b.cum[h] {
            return false;
        }
        if (a.cum[24] - a.cum[h]) + 1e-6 < (b.cum[24] - b.cum[h]) {
            return false;
        }
    }
    true
}

fn prune_and_stratify_centers(
    by_key: FxHashMap<(u8, i64, i64), Vec<(f64, CenterCandidate)>>,
) -> Vec<CenterCandidate> {
    // For each (h, uA, uB), keep the lowest opportunity-cost mask (and a 2nd alternative if it frees a high-cost op).
    let mut per_key: Vec<(f64, CenterCandidate)> = Vec::new();
    for (_, mut list) in by_key {
        list.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.used.count_ones().cmp(&b.1.used.count_ones()))
        });
        if let Some(first) = list.first().cloned() {
            per_key.push(first.clone());
            if first.0 >= 0.8
                && let Some(alt) = list
                    .iter()
                    .skip(1)
                    .find(|(c, cand)| *c <= first.0 + 2.5 && cand.used != first.1.used)
                    .cloned()
            {
                per_key.push(alt);
            }
        }
    }

    per_key.sort_by(|a, b| {
        b.1.timeline.cum[24]
            .total_cmp(&a.1.timeline.cum[24])
            .then_with(|| a.0.total_cmp(&b.0))
            .then_with(|| a.1.used.count_ones().cmp(&b.1.used.count_ones()))
            .then_with(|| {
                (a.1.h_center as i32 - 12)
                    .abs()
                    .cmp(&(b.1.h_center as i32 - 12).abs())
            })
    });

    // Pareto prune across all (h, uA, uB): preserves low-occupancy centers like A=+48%, B=+0%.
    let mut kept: Vec<(f64, CenterCandidate)> = Vec::new();
    for (cost, cand) in per_key {
        let dominated = kept.iter().any(|(_, prev)| {
            (prev.used & cand.used) == prev.used
                && dominates_timeline(&prev.timeline, &cand.timeline)
        });
        if !dominated {
            kept.push((cost, cand));
        }
    }

    // Stratify selection so top recovery tiers AND key low-cost tiers survive together.
    let mut out: Vec<CenterCandidate> = Vec::new();
    let mut seen_masks: FxHashSet<(u8, u64)> = FxHashSet::default();
    let mut push_unique = |c: CenterCandidate| {
        if seen_masks.insert((c.h_center, c.used)) {
            out.push(c);
        }
    };

    for (_, c) in kept.iter().take(14) {
        push_unique(c.clone());
    }
    for cnt in (0..=5u32).rev() {
        let mut tier: Vec<&(f64, CenterCandidate)> = kept
            .iter()
            .filter(|(_, c)| c.used.count_ones() == cnt)
            .collect();
        tier.sort_by(|a, b| {
            b.1.timeline.cum[24]
                .total_cmp(&a.1.timeline.cum[24])
                .then_with(|| a.0.total_cmp(&b.0))
        });
        for (_, c) in tier.into_iter().take(4) {
            push_unique(c.clone());
        }
    }

    out.sort_by(|a, b| {
        b.timeline.cum[24]
            .total_cmp(&a.timeline.cum[24])
            .then_with(|| a.used.count_ones().cmp(&b.used.count_ones()))
    });
    out
}
