use rustc_hash::FxHashMap;

use super::super::super::physics::{
    ASSIST_MOOD, EPS, RoomKind, RoomSpec, Timeline, crew_stats_mask, fast_clue_score_from_sigs,
    op_bonus_for_room, op_mood_down_for_room, resolve_clue_weights, shift_work_upper_bound,
};
use super::super::super::types::ResolvedOperator;
use super::super::{RoomCandidate, effective_clue_speed_tol, is_strong_snipe};
use super::expand::expand_assist_bucket;
use super::{CrewMember, RoomCandidateQuery, SigGroup, SigPair, enumerate_subsets};

pub(in super::super) fn generate_room_candidates(
    query: &RoomCandidateQuery<'_>,
) -> Vec<Vec<RoomCandidate>> {
    let max_assist = if query.allow_assist { 2usize } else { 0usize };
    let slots = query.spec.slots as usize;
    let forbidden = query.center_used | query.other_locked;
    if (query.lock.lock_a & forbidden) != 0 || (query.lock.lock_b & forbidden) != 0 {
        return vec![vec![]; max_assist + 1];
    }

    let rel_pool = collect_relevant_pool(query, forbidden);
    let all_non_rel = collect_non_relevant_fillers(query, forbidden);
    let mut subs_a = Vec::new();
    let mut subs_b = Vec::new();
    enumerate_subsets(&rel_pool, slots, query.lock.lock_a, &mut subs_a);
    enumerate_subsets(&rel_pool, slots, query.lock.lock_b, &mut subs_b);

    let groups_a = build_sig_groups(
        query.ops,
        query.spec,
        &subs_a,
        query.allow_underfill,
        all_non_rel.len(),
    );
    let groups_b = build_sig_groups(
        query.ops,
        query.spec,
        &subs_b,
        query.allow_underfill,
        all_non_rel.len(),
    );

    let symmetric_pair = query.lock.lock_a == 0
        && query.lock.lock_b == 0
        && query.lock.hour.is_none()
        && (query.timeline.u_a - query.timeline.u_b).abs() <= EPS
        && query.timeline.h_center == 12;

    let mut sig_buckets = pair_sig_groups(query, &groups_a, &groups_b, max_assist, symmetric_pair);

    let mut out_buckets = Vec::with_capacity(max_assist + 1);
    for (pts, sp_list) in sig_buckets.iter_mut().enumerate() {
        out_buckets.push(expand_assist_bucket(
            query,
            pts,
            sp_list,
            &groups_a,
            &groups_b,
            &all_non_rel,
            symmetric_pair,
        ));
    }
    out_buckets
}

fn collect_relevant_pool(query: &RoomCandidateQuery<'_>, forbidden: u64) -> Vec<usize> {
    let is_guest = query.spec.kind == RoomKind::Guest;
    let clue_weights = resolve_clue_weights(query.clue_policy);
    query
        .ops
        .iter()
        .enumerate()
        .filter(|&(i, op)| {
            let bit = 1u64 << i;
            if (forbidden & bit) != 0 {
                return false;
            }
            if ((query.lock.lock_a | query.lock.lock_b) & bit) != 0 {
                return true;
            }
            if op_mood_down_for_room(op, query.spec) > EPS {
                return true;
            }
            for j in 0..query.spec.num_kinds {
                if query.spec.weights[j] > EPS && op_bonus_for_room(op, query.spec, j) > EPS {
                    return true;
                }
            }
            is_guest
                && (1..=7).contains(&op.clue_index)
                && op.clue_tier > 0
                && (query.allow_underfill
                    || query.clue_policy.snipe_clues.contains(&op.clue_index)
                    || clue_weights[(op.clue_index - 1) as usize] > EPS)
        })
        .map(|(i, _)| i)
        .collect()
}

fn collect_non_relevant_fillers(query: &RoomCandidateQuery<'_>, forbidden: u64) -> Vec<usize> {
    let is_guest = query.spec.kind == RoomKind::Guest;
    (0..query.ops.len())
        .filter(|&i| {
            let bit = 1u64 << i;
            if ((forbidden | query.lock.lock_a | query.lock.lock_b) & bit) != 0 {
                return false;
            }
            let op = &query.ops[i];
            op_mood_down_for_room(op, query.spec) <= EPS
                && (0..query.spec.num_kinds).all(|j| op_bonus_for_room(op, query.spec, j) <= EPS)
                && (!is_guest || op.clue_index == 0)
        })
        .collect()
}

fn clue_sig_of(ops: &[ResolvedOperator], mask: u64, is_guest: bool) -> u32 {
    if !is_guest {
        return 0;
    }
    let mut sig = 0u32;
    let mut m = mask;
    while m != 0 {
        let i = m.trailing_zeros() as usize;
        m &= m - 1;
        let op = &ops[i];
        if (1..=7).contains(&op.clue_index) && op.clue_tier > 0 {
            let shift = ((op.clue_index - 1) * 2) as u32;
            let cur = (sig >> shift) & 3;
            let t = (op.clue_tier as u32).min(2);
            if t > cur {
                sig = (sig & !(3 << shift)) | (t << shift);
            }
        }
    }
    sig
}

fn build_sig_groups(
    ops: &[ResolvedOperator],
    spec: &RoomSpec,
    subs: &[u64],
    allow_underfill: bool,
    max_non_rel: usize,
) -> Vec<SigGroup> {
    let slots = spec.slots as usize;
    let is_guest = spec.kind == RoomKind::Guest;
    let mut map: FxHashMap<(i64, i64, u8, u32), usize> = FxHashMap::default();
    let mut groups: Vec<SigGroup> = Vec::new();
    for &mask in subs {
        let rel_n = mask.count_ones() as usize;
        let full_fill = slots - rel_n;
        let fill_start = if allow_underfill { 0 } else { full_fill };
        let fill_end = if allow_underfill {
            full_fill.min(max_non_rel)
        } else {
            full_fill
        };
        let cs = clue_sig_of(ops, mask, is_guest);
        for fill_usize in fill_start..=fill_end {
            let fill = fill_usize as u8;
            let st = crew_stats_mask(ops, mask, fill, spec);
            let uq = (st.unit * 1e6).round() as i64;
            let dq = (st.drain * 1e6).round() as i64;
            let key = (uq, dq, st.count, cs);
            if let Some(&gi) = map.get(&key) {
                groups[gi].members.push(CrewMember { mask, fill });
            } else {
                let gi = groups.len();
                map.insert(key, gi);
                groups.push(SigGroup {
                    unit: st.unit,
                    drain: st.drain,
                    count: st.count,
                    unit_q: uq,
                    drain_q: dq,
                    clue_sig: cs,
                    members: vec![CrewMember { mask, fill }],
                });
            }
        }
    }
    for g in &mut groups {
        g.members.sort_by_key(|m| {
            (
                m.mask.count_ones() + u32::from(m.fill),
                m.mask.count_ones(),
                m.mask,
            )
        });
        let mut pruned: Vec<CrewMember> = Vec::with_capacity(g.members.len());
        for m in g.members.drain(..) {
            let m_total = m.mask.count_ones() + u32::from(m.fill);
            if !pruned.iter().any(|p| {
                (p.mask & m.mask) == p.mask && p.mask.count_ones() + u32::from(p.fill) <= m_total
            }) {
                pruned.push(m);
            }
        }
        g.members = pruned;
    }
    groups
}

#[derive(Clone, Copy)]
struct PairHourEval {
    best_h: u8,
    ub: f64,
    ya: f64,
    yb: f64,
    frac_a: f64,
    assist_on_a: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct UdKey {
    unit_a: i64,
    drain_a: i64,
    count_a: u8,
    unit_b: i64,
    drain_b: i64,
    count_b: u8,
    pts: u8,
}

type UdBestCache = FxHashMap<UdKey, PairHourEval>;
type UdAllCache = FxHashMap<UdKey, Vec<PairHourEval>>;

/// Return only (ya, yb)-Pareto-nondominated shift hour evaluations.
/// Since every clue's daily output is a non-negative linear combination of (ya, yb),
/// any hour dominated in both ya and yb can never beat the dominating hour under any clue policy.
fn evaluate_nondominated_hours_for_sig_pair(
    ga: &SigGroup,
    gb: &SigGroup,
    hours: &[u8],
    timeline: &Timeline,
    pts: usize,
) -> Vec<PairHourEval> {
    let mut raw = Vec::with_capacity(hours.len() * if pts > 0 { 2 } else { 1 });
    let assist_a_avg = if ga.count > 0 && pts > 0 {
        ASSIST_MOOD * (pts.min(ga.count as usize) as f64) / (ga.count as f64)
    } else {
        0.0
    };
    let assist_b_avg = if gb.count > 0 && pts > 0 {
        ASSIST_MOOD * (pts.min(gb.count as usize) as f64) / (gb.count as f64)
    } else {
        0.0
    };

    for &h in hours {
        let r_a = timeline.recovery_a_rest(h as usize);
        let r_b = timeline.recovery_b_rest(h as usize);
        if pts == 0 {
            let (wa, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, 0.0);
            let (wb, _) = shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, 0.0);
            let ya = ga.unit * wa;
            let yb = gb.unit * wb;
            let v = ya + yb;
            raw.push(PairHourEval {
                best_h: h,
                ub: v,
                ya,
                yb,
                frac_a: if v > EPS { ya / v } else { 0.5 },
                assist_on_a: true,
            });
        } else {
            if ga.count > 0 {
                let (wa1, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, assist_a_avg);
                let (wb1, _) = shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, 0.0);
                let ya1 = ga.unit * wa1;
                let yb1 = gb.unit * wb1;
                let v1 = ya1 + yb1;
                raw.push(PairHourEval {
                    best_h: h,
                    ub: v1,
                    ya: ya1,
                    yb: yb1,
                    frac_a: if v1 > EPS { ya1 / v1 } else { 0.5 },
                    assist_on_a: true,
                });
            }
            if gb.count > 0 {
                let (wa2, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, 0.0);
                let (wb2, _) = shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, assist_b_avg);
                let ya2 = ga.unit * wa2;
                let yb2 = gb.unit * wb2;
                let v2 = ya2 + yb2;
                raw.push(PairHourEval {
                    best_h: h,
                    ub: v2,
                    ya: ya2,
                    yb: yb2,
                    frac_a: if v2 > EPS { ya2 / v2 } else { 0.5 },
                    assist_on_a: false,
                });
            }
        }
    }

    // 2D Pareto prune on (ya, yb): sort by ya DESC, yb DESC, |h-12| ASC and sweep.
    raw.sort_by(|a, b| {
        let ya_a = (a.ya * 1e6).round() as i64;
        let ya_b = (b.ya * 1e6).round() as i64;
        let yb_a = (a.yb * 1e6).round() as i64;
        let yb_b = (b.yb * 1e6).round() as i64;
        ya_b.cmp(&ya_a).then_with(|| yb_b.cmp(&yb_a)).then_with(|| {
            (a.best_h as i32 - 12)
                .abs()
                .cmp(&(b.best_h as i32 - 12).abs())
        })
    });
    let mut frontier = Vec::with_capacity(raw.len());
    let mut max_yb = -1.0f64;
    for ev in raw {
        if ev.yb > max_yb + 1e-6 {
            max_yb = ev.yb;
            frontier.push(ev);
        }
    }
    frontier
}

fn best_hour_from_evals(evals: &[PairHourEval], fallback_h: u8) -> PairHourEval {
    let mut best = PairHourEval {
        best_h: fallback_h,
        ub: -1.0,
        ya: 0.0,
        yb: 0.0,
        frac_a: 0.5,
        assist_on_a: true,
    };
    for &ev in evals {
        let better_ub = ev.ub > best.ub + 1e-6;
        let tied_closer_12 = (ev.ub - best.ub).abs() <= 1e-6
            && (ev.best_h as i32 - 12).abs() < (best.best_h as i32 - 12).abs();
        if better_ub || tied_closer_12 {
            best = ev;
        }
    }
    if best.ub < 0.0 {
        best.ub = 0.0;
    }
    best
}

fn pair_sig_groups(
    query: &RoomCandidateQuery<'_>,
    groups_a: &[SigGroup],
    groups_b: &[SigGroup],
    max_assist: usize,
    symmetric_pair: bool,
) -> Vec<Vec<SigPair>> {
    let is_guest = query.spec.kind == RoomKind::Guest;
    let strong_snipe = is_guest && is_strong_snipe(query.clue_policy);
    let eff_tol = if is_guest {
        effective_clue_speed_tol(query.clue_policy)
    } else {
        0.0
    };
    let hours: Vec<u8> = match query.lock.hour {
        Some(lh) => vec![lh],
        None => (1..=23).collect(),
    };

    let mut sig_buckets: Vec<Vec<SigPair>> = vec![Vec::new(); max_assist + 1];
    let mut ud_best_cache: UdBestCache = FxHashMap::default();
    let mut ud_all_cache: UdAllCache = FxHashMap::default();
    let mut scored_buf: Vec<(PairHourEval, f64)> = Vec::with_capacity(48);

    for (ga_i, ga) in groups_a.iter().enumerate() {
        for (gb_i, gb) in groups_b.iter().enumerate() {
            if symmetric_pair && gb_i < ga_i {
                continue;
            }
            for (pts, bucket) in sig_buckets.iter_mut().enumerate().take(max_assist + 1) {
                if pts > 0 && ga.count == 0 && gb.count == 0 {
                    continue;
                }
                let key = UdKey {
                    unit_a: ga.unit_q,
                    drain_a: ga.drain_q,
                    count_a: ga.count,
                    unit_b: gb.unit_q,
                    drain_b: gb.drain_q,
                    count_b: gb.count,
                    pts: pts as u8,
                };

                if is_guest && ga.clue_sig != gb.clue_sig && hours.len() > 1 {
                    // Retain the 2D Pareto frontier of (total_output_ub, clue_score) over feasible
                    // shift hours within the active speed tolerance, so snipe & balance modes never
                    // discard a better shift hour tied or within tolerance on total output.
                    let evals = ud_all_cache.entry(key).or_insert_with(|| {
                        evaluate_nondominated_hours_for_sig_pair(
                            ga,
                            gb,
                            &hours,
                            query.timeline,
                            pts,
                        )
                    });
                    let max_ub = evals.iter().map(|e| e.ub).fold(0.0f64, f64::max);
                    let min_ub = if strong_snipe {
                        0.0
                    } else if eff_tol > EPS {
                        let margin = if pts > 0 { 1.0 } else { 1e-4 };
                        max_ub * (1.0 - eff_tol) - margin
                    } else {
                        let margin = if pts > 0 { 1.0 } else { 1e-4 };
                        max_ub - margin
                    };

                    scored_buf.clear();
                    for &ev in evals.iter() {
                        if ev.ub < min_ub {
                            continue;
                        }
                        let qc = fast_clue_score_from_sigs(
                            ga.clue_sig,
                            gb.clue_sig,
                            ev.ub,
                            ev.frac_a,
                            query.clue_policy,
                        );
                        scored_buf.push((ev, qc));
                    }
                    scored_buf.sort_by(|a, b| {
                        let ua = (a.0.ub * 1e6).round() as i64;
                        let ub = (b.0.ub * 1e6).round() as i64;
                        ub.cmp(&ua).then_with(|| b.1.total_cmp(&a.1)).then_with(|| {
                            (a.0.best_h as i32 - 12)
                                .abs()
                                .cmp(&(b.0.best_h as i32 - 12).abs())
                        })
                    });
                    let mut best_qc = f64::NEG_INFINITY;
                    let mut pushed = 0usize;
                    let max_frontier = if strong_snipe || eff_tol > EPS { 4 } else { 2 };
                    for &(ev, qc) in &scored_buf {
                        if qc > best_qc + 1e-6 {
                            best_qc = qc;
                            bucket.push(SigPair {
                                ga: ga_i,
                                gb: gb_i,
                                ub: ev.ub,
                                quick_clue: qc,
                                best_h: ev.best_h,
                                assist_on_a: ev.assist_on_a,
                            });
                            pushed += 1;
                            if pushed >= max_frontier {
                                break;
                            }
                        }
                    }
                } else {
                    let eval = *ud_best_cache.entry(key).or_insert_with(|| {
                        let evals = evaluate_nondominated_hours_for_sig_pair(
                            ga,
                            gb,
                            &hours,
                            query.timeline,
                            pts,
                        );
                        best_hour_from_evals(&evals, hours[0])
                    });
                    let quick_clue = if is_guest {
                        fast_clue_score_from_sigs(
                            ga.clue_sig,
                            gb.clue_sig,
                            eval.ub,
                            eval.frac_a,
                            query.clue_policy,
                        )
                    } else {
                        0.0
                    };
                    bucket.push(SigPair {
                        ga: ga_i,
                        gb: gb_i,
                        ub: eval.ub,
                        quick_clue,
                        best_h: eval.best_h,
                        assist_on_a: eval.assist_on_a,
                    });
                }
            }
        }
    }
    sig_buckets
}
