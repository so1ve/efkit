use rustc_hash::FxHashMap;

use super::super::super::physics::{
    ASSIST_MOOD, EPS, RoomKind, RoomSpec, Timeline, crew_stats_mask, fast_clue_score_from_sigs,
    op_bonus_for_room, op_mood_down_for_room, resolve_clue_weights, shift_work_upper_bound,
};
use super::super::super::types::ResolvedOperator;
use super::super::RoomCandidate;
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
    let mut subs_a = Vec::new();
    let mut subs_b = Vec::new();
    enumerate_subsets(&rel_pool, slots, query.lock.lock_a, &mut subs_a);
    enumerate_subsets(&rel_pool, slots, query.lock.lock_b, &mut subs_b);

    let groups_a = build_sig_groups(query.ops, query.spec, &subs_a);
    let groups_b = build_sig_groups(query.ops, query.spec, &subs_b);

    let symmetric_pair = query.lock.lock_a == 0
        && query.lock.lock_b == 0
        && query.lock.hour.is_none()
        && (query.timeline.u_a - query.timeline.u_b).abs() <= EPS
        && query.timeline.h_center == 12;

    let mut sig_buckets = pair_sig_groups(query, &groups_a, &groups_b, max_assist, symmetric_pair);
    let all_non_rel = collect_non_relevant_fillers(query, forbidden);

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
                && (query.clue_policy.snipe_clues.contains(&op.clue_index)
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

fn build_sig_groups(ops: &[ResolvedOperator], spec: &RoomSpec, subs: &[u64]) -> Vec<SigGroup> {
    let slots = spec.slots as usize;
    let is_guest = spec.kind == RoomKind::Guest;
    let mut map: FxHashMap<(i64, i64, u32), usize> = FxHashMap::default();
    let mut groups: Vec<SigGroup> = Vec::new();
    for &mask in subs {
        let rel_n = mask.count_ones() as usize;
        let fill = (slots - rel_n) as u8;
        let st = crew_stats_mask(ops, mask, fill, spec);
        let uq = (st.unit * 1e6).round() as i64;
        let dq = (st.drain * 1e6).round() as i64;
        let cs = clue_sig_of(ops, mask, is_guest);
        if let Some(&gi) = map.get(&(uq, dq, cs)) {
            groups[gi].members.push(CrewMember { mask, fill });
        } else {
            let gi = groups.len();
            map.insert((uq, dq, cs), gi);
            groups.push(SigGroup {
                unit: st.unit,
                drain: st.drain,
                unit_q: uq,
                drain_q: dq,
                clue_sig: cs,
                members: vec![CrewMember { mask, fill }],
            });
        }
    }
    for g in &mut groups {
        g.members.sort_by_key(|m| (m.mask.count_ones(), m.mask));
        let mut pruned: Vec<CrewMember> = Vec::with_capacity(g.members.len());
        for m in g.members.drain(..) {
            if !pruned.iter().any(|p| (p.mask & m.mask) == p.mask) {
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
    frac_a: f64,
    assist_on_a: bool,
}

type UdCache = FxHashMap<(i64, i64, i64, i64, u8), PairHourEval>;

fn best_hour_for_sig_pair(
    ga: &SigGroup,
    gb: &SigGroup,
    hours: &[u8],
    timeline: &Timeline,
    slots: usize,
    pts: usize,
) -> PairHourEval {
    let mut best_v = -1.0f64;
    let mut best_hr = hours[0];
    let mut best_fa = 0.5f64;
    let mut best_on_a = true;
    let assist_mood_avg = if slots > 0 && pts > 0 {
        ASSIST_MOOD * (pts as f64) / (slots as f64)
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
            let v = ya + gb.unit * wb;
            if v > best_v + EPS {
                best_v = v;
                best_hr = h;
                best_fa = if v > EPS { ya / v } else { 0.5 };
                best_on_a = true;
            }
        } else {
            let (wa1, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, assist_mood_avg);
            let (wb1, _) = shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, 0.0);
            let ya1 = ga.unit * wa1;
            let v1 = ya1 + gb.unit * wb1;
            if v1 > best_v + EPS {
                best_v = v1;
                best_hr = h;
                best_fa = if v1 > EPS { ya1 / v1 } else { 0.5 };
                best_on_a = true;
            }
            let (wa2, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, 0.0);
            let (wb2, _) = shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, assist_mood_avg);
            let ya2 = ga.unit * wa2;
            let v2 = ya2 + gb.unit * wb2;
            if v2 > best_v + EPS {
                best_v = v2;
                best_hr = h;
                best_fa = if v2 > EPS { ya2 / v2 } else { 0.5 };
                best_on_a = false;
            }
        }
    }
    PairHourEval {
        best_h: best_hr,
        ub: best_v,
        frac_a: best_fa,
        assist_on_a: best_on_a,
    }
}

fn pair_sig_groups(
    query: &RoomCandidateQuery<'_>,
    groups_a: &[SigGroup],
    groups_b: &[SigGroup],
    max_assist: usize,
    symmetric_pair: bool,
) -> Vec<Vec<SigPair>> {
    let slots = query.spec.slots as usize;
    let is_guest = query.spec.kind == RoomKind::Guest;
    let hours: Vec<u8> = match query.lock.hour {
        Some(lh) => vec![lh],
        None => (1..=23).collect(),
    };

    let mut sig_buckets: Vec<Vec<SigPair>> = vec![Vec::new(); max_assist + 1];
    let mut ud_cache: UdCache = FxHashMap::default();

    for (ga_i, ga) in groups_a.iter().enumerate() {
        for (gb_i, gb) in groups_b.iter().enumerate() {
            if symmetric_pair && gb_i < ga_i {
                continue;
            }
            for (pts, bucket) in sig_buckets.iter_mut().enumerate().take(max_assist + 1) {
                let key = (ga.unit_q, ga.drain_q, gb.unit_q, gb.drain_q, pts as u8);
                let eval = *ud_cache.entry(key).or_insert_with(|| {
                    best_hour_for_sig_pair(ga, gb, &hours, query.timeline, slots, pts)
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
    sig_buckets
}
