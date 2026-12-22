use rustc_hash::FxHashMap;

use super::super::super::physics::{
    EPS, RoomKind, RoomSchedule, RoomSpec, build_assist_plan, evaluate_clue_distribution,
    op_bonus_for_room, shift_work_upper_bound, simulate_facility,
};
use super::super::super::types::ResolvedOperator;
use super::super::{RoomCandidate, effective_clue_speed_tol, is_strong_snipe};
use super::{RoomCandidateQuery, SigGroup, SigPair};

fn fill_concrete_crews(
    rel_a: u64,
    rel_b: u64,
    fill_a: u8,
    fill_b: u8,
    all_non_rel: &[usize],
) -> (u64, u64, u8, u8) {
    let mut sim_a = rel_a;
    let mut sim_b = rel_b;
    let mut f_idx = 0usize;
    for _ in 0..fill_a {
        while f_idx < all_non_rel.len() && ((sim_a | sim_b) & (1u64 << all_non_rel[f_idx])) != 0 {
            f_idx += 1;
        }
        if f_idx < all_non_rel.len() {
            sim_a |= 1u64 << all_non_rel[f_idx];
            f_idx += 1;
        }
    }
    for _ in 0..fill_b {
        while f_idx < all_non_rel.len() && ((sim_a | sim_b) & (1u64 << all_non_rel[f_idx])) != 0 {
            f_idx += 1;
        }
        if f_idx < all_non_rel.len() {
            sim_b |= 1u64 << all_non_rel[f_idx];
            f_idx += 1;
        }
    }
    let actual_fill_a = (sim_a & !rel_a).count_ones() as u8;
    let actual_fill_b = (sim_b & !rel_b).count_ones() as u8;
    (sim_a, sim_b, actual_fill_a, actual_fill_b)
}

fn bonus_fingerprint(ops: &[ResolvedOperator], spec: &RoomSpec, mask: u64) -> u64 {
    let mut vals = [0u16; 3];
    let mut cnt = 0usize;
    let mut m = mask;
    while m != 0 && cnt < 3 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        let op = &ops[idx];
        let mut b = 0.0;
        for j in 0..spec.num_kinds {
            b += spec.weights[j] * op_bonus_for_room(op, spec, j);
        }
        vals[cnt] = (b * 100.0).round().clamp(0.0, 65535.0) as u16;
        cnt += 1;
    }
    vals.sort_unstable();
    (vals[0] as u64) | ((vals[1] as u64) << 16) | ((vals[2] as u64) << 32)
}

type SimCache = FxHashMap<(i64, i64, i64, i64, bool, u64), (f64, u8)>;

fn simulate_sig_pair_cached(
    query: &RoomCandidateQuery<'_>,
    ga: &SigGroup,
    gb: &SigGroup,
    sp: &SigPair,
    schedule: RoomSchedule<'_>,
    full_fill: bool,
    sim_cache: &mut SimCache,
) -> (f64, u8) {
    let pts = schedule.assist.map(|a| a.points as usize).unwrap_or(0);
    if !full_fill {
        let sim = simulate_facility(query.ops, query.spec, schedule, query.timeline);
        return if sim.converged {
            (sim.avg, sp.best_h)
        } else {
            (-1.0, sp.best_h)
        };
    }

    let bfp = if pts > 0 {
        let target_mask = if sp.assist_on_a {
            schedule.crew_a
        } else {
            schedule.crew_b
        };
        bonus_fingerprint(query.ops, query.spec, target_mask)
    } else {
        0
    };
    let cache_key = (
        ga.unit_q,
        ga.drain_q,
        gb.unit_q,
        gb.drain_q,
        sp.assist_on_a,
        bfp,
    );

    *sim_cache.entry(cache_key).or_insert_with(|| {
        let (wa_chk, stable_a_chk) = shift_work_upper_bound(
            ga.drain,
            sp.best_h as f64,
            query.timeline.recovery_a_rest(sp.best_h as usize),
            0.0,
        );
        let (wb_chk, stable_b_chk) = shift_work_upper_bound(
            gb.drain,
            (24 - sp.best_h) as f64,
            query.timeline.recovery_b_rest(sp.best_h as usize),
            0.0,
        );
        if pts == 0 && stable_a_chk && stable_b_chk {
            return (ga.unit * wa_chk + gb.unit * wb_chk, sp.best_h);
        }

        let mut try_hours = [0u8; 5];
        let mut n_try = 1usize;
        if let Some(lh) = query.lock.hour {
            try_hours[0] = lh;
        } else {
            try_hours[0] = sp.best_h;
            let deltas: &[i16] = if pts > 0 { &[-2, -1, 1, 2] } else { &[-1, 1] };
            for &delta in deltas {
                let nh = sp.best_h as i16 + delta;
                if (1..=23).contains(&nh) {
                    try_hours[n_try] = nh as u8;
                    n_try += 1;
                }
            }
        }

        let mut bv = -1.0f64;
        let mut bh = sp.best_h;
        for &th in &try_hours[..n_try] {
            let sim = simulate_facility(
                query.ops,
                query.spec,
                RoomSchedule {
                    hour: th,
                    ..schedule
                },
                query.timeline,
            );
            if sim.converged && sim.avg > bv + EPS {
                bv = sim.avg;
                bh = th;
            }
        }
        (bv, bh)
    })
}

fn build_paired_fallback_candidate(
    query: &RoomCandidateQuery<'_>,
    pts: usize,
    all_non_rel: &[usize],
) -> Option<RoomCandidate> {
    let slots = query.spec.slots as usize;
    let fill_a = (slots - query.lock.lock_a.count_ones() as usize) as u8;
    let fill_b = (slots - query.lock.lock_b.count_ones() as usize) as u8;
    let (sim_a, sim_b, actual_fill_a, actual_fill_b) = fill_concrete_crews(
        query.lock.lock_a,
        query.lock.lock_b,
        fill_a,
        fill_b,
        all_non_rel,
    );
    let h_fb = query.lock.hour.unwrap_or(12);
    let ap = if pts > 0 {
        build_assist_plan(sim_a, pts as u8, true)
    } else {
        None
    };
    let sim = simulate_facility(
        query.ops,
        query.spec,
        RoomSchedule {
            crew_a: sim_a,
            crew_b: sim_b,
            hour: h_fb,
            assist: ap.as_ref(),
        },
        query.timeline,
    );
    sim.converged.then_some(RoomCandidate {
        h: h_fb,
        rel_a: query.lock.lock_a,
        rel_b: query.lock.lock_b,
        fill_a: actual_fill_a,
        fill_b: actual_fill_b,
        used: query.lock.lock_a | query.lock.lock_b,
        assist_plan: ap,
        value: sim.avg,
        clue_score: 0.0,
    })
}

fn sort_sig_pairs(sp_list: &mut [SigPair], is_guest: bool, strong_snipe: bool, eff_tol: f64) {
    let max_ub = sp_list.iter().map(|x| x.ub).fold(0.0f64, f64::max);
    sp_list.sort_by(|a, b| {
        if strong_snipe {
            b.quick_clue
                .total_cmp(&a.quick_clue)
                .then_with(|| b.ub.total_cmp(&a.ub))
        } else if is_guest && eff_tol > EPS {
            let a_in = a.ub >= max_ub * (1.0 - eff_tol) - 1e-4;
            let b_in = b.ub >= max_ub * (1.0 - eff_tol) - 1e-4;
            b_in.cmp(&a_in)
                .then_with(|| b.quick_clue.total_cmp(&a.quick_clue))
                .then_with(|| b.ub.total_cmp(&a.ub))
        } else {
            b.ub.total_cmp(&a.ub)
                .then_with(|| b.quick_clue.total_cmp(&a.quick_clue))
        }
    });
}

fn insert_pareto_candidate(
    kept: &mut Vec<RoomCandidate>,
    by_count_kept: &mut [usize; 7],
    cand: RoomCandidate,
    is_guest: bool,
) -> bool {
    let dominated = kept.iter().any(|k| {
        (k.used & cand.used) == k.used
            && k.value >= cand.value - 1e-6
            && (!is_guest || k.clue_score >= cand.clue_score - 1e-6)
    });
    if dominated {
        return false;
    }

    kept.retain(|k| {
        let drop_it = (cand.used & k.used) == cand.used
            && cand.value >= k.value - 1e-6
            && (!is_guest || cand.clue_score >= k.clue_score - 1e-6)
            && (cand.used != k.used
                || cand.value > k.value + 1e-6
                || (is_guest && cand.clue_score > k.clue_score + 1e-6));
        if drop_it {
            let kc = (k.used.count_ones() as usize).min(6);
            by_count_kept[kc] = by_count_kept[kc].saturating_sub(1);
        }
        !drop_it
    });

    let cnt_idx = (cand.used.count_ones() as usize).min(6);
    kept.push(cand);
    by_count_kept[cnt_idx] += 1;
    true
}

pub(super) fn expand_assist_bucket(
    query: &RoomCandidateQuery<'_>,
    pts: usize,
    sp_list: &mut [SigPair],
    groups_a: &[SigGroup],
    groups_b: &[SigGroup],
    all_non_rel: &[usize],
    symmetric_pair: bool,
) -> Vec<RoomCandidate> {
    let is_guest = query.spec.kind == RoomKind::Guest;
    let strong_snipe = is_guest && is_strong_snipe(query.clue_policy);
    let eff_tol = effective_clue_speed_tol(query.clue_policy);
    sort_sig_pairs(sp_list, is_guest, strong_snipe, eff_tol);

    let max_keep = if query.is_paired_category {
        320
    } else if is_guest {
        160
    } else {
        100
    };
    let per_count_cap = if query.is_paired_category {
        65
    } else {
        max_keep
    };
    let mut kept: Vec<RoomCandidate> = Vec::new();
    let mut by_count_kept = [0usize; 7];
    let mut sim_cache: SimCache = FxHashMap::default();
    let base_mask = query.lock.lock_a | query.lock.lock_b;

    for sp in sp_list.iter() {
        if kept.len() >= max_keep {
            break;
        }
        let ga = &groups_a[sp.ga];
        let gb = &groups_b[sp.gb];

        if !is_guest
            && !query.is_paired_category
            && kept
                .iter()
                .any(|k| k.used == base_mask && k.value >= sp.ub - EPS)
        {
            break;
        }

        let mut expanded_for_sp = 0usize;
        'pair_expand: for ma in &ga.members {
            for mb in &gb.members {
                if (ma.mask & mb.mask) != 0
                    || (symmetric_pair && sp.ga == sp.gb && mb.mask < ma.mask)
                {
                    continue;
                }
                let used = ma.mask | mb.mask;
                let cnt_idx = (used.count_ones() as usize).min(6);
                if query.is_paired_category && by_count_kept[cnt_idx] >= per_count_cap {
                    continue;
                }
                if !is_guest
                    && kept
                        .iter()
                        .any(|k| (k.used & used) == k.used && k.value >= sp.ub - EPS)
                {
                    continue;
                }

                let (sim_a, sim_b, actual_fill_a, actual_fill_b) =
                    fill_concrete_crews(ma.mask, mb.mask, ma.fill, mb.fill, all_non_rel);
                let ap = if pts > 0 {
                    let target_crew = if sp.assist_on_a { sim_a } else { sim_b };
                    build_assist_plan(target_crew, pts as u8, sp.assist_on_a)
                } else {
                    None
                };

                let schedule = RoomSchedule {
                    crew_a: sim_a,
                    crew_b: sim_b,
                    hour: sp.best_h,
                    assist: ap.as_ref(),
                };
                let full_fill = actual_fill_a == ma.fill && actual_fill_b == mb.fill;
                let (best_val, best_sim_h) = simulate_sig_pair_cached(
                    query,
                    ga,
                    gb,
                    sp,
                    schedule,
                    full_fill,
                    &mut sim_cache,
                );
                if best_val < 0.0 {
                    continue;
                }

                let clue_score = if is_guest {
                    evaluate_clue_distribution(
                        query.ops,
                        query.spec,
                        RoomSchedule {
                            hour: best_sim_h,
                            ..schedule
                        },
                        best_val,
                        query.timeline,
                        query.clue_policy,
                    )
                    .1
                } else {
                    0.0
                };

                let cand = RoomCandidate {
                    h: best_sim_h,
                    rel_a: ma.mask,
                    rel_b: mb.mask,
                    fill_a: actual_fill_a,
                    fill_b: actual_fill_b,
                    used,
                    assist_plan: ap,
                    value: best_val,
                    clue_score,
                };
                if insert_pareto_candidate(&mut kept, &mut by_count_kept, cand, is_guest) {
                    expanded_for_sp += 1;
                    if kept.len() >= max_keep
                        || (!query.is_paired_category && expanded_for_sp >= 12)
                    {
                        break 'pair_expand;
                    }
                }
            }
        }
    }

    // Guarantee a lock-only / pure-filler fallback for paired categories (2干员 / 2武器).
    if query.is_paired_category
        && !kept.iter().any(|k| k.used == base_mask)
        && let Some(fallback) = build_paired_fallback_candidate(query, pts, all_non_rel)
    {
        kept.push(fallback);
    }

    kept.sort_by(|a, b| {
        if strong_snipe {
            b.clue_score
                .total_cmp(&a.clue_score)
                .then_with(|| b.value.total_cmp(&a.value))
        } else {
            b.value
                .total_cmp(&a.value)
                .then_with(|| b.clue_score.total_cmp(&a.clue_score))
        }
    });
    kept
}
