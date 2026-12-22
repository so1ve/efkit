use rustc_hash::{FxHashMap, FxHashSet};

use super::super::physics::{
    ASSIST_MOOD, EPS, RoomKind, RoomSchedule, RoomSpec, Timeline, build_assist_plan,
    crew_stats_mask, evaluate_clue_distribution, fast_clue_score_from_sigs, op_bonus_for_room,
    op_mood_down_for_room, resolve_clue_weights, shift_work_upper_bound, simulate_facility,
};
use super::super::types::{CluePolicy, GrowAllocation, MfgKind, OperatorInput, SolveInput};
use super::{
    CenterCandidate, ParsedLock, RoomCandidate, effective_clue_speed_tol, is_strong_snipe,
};

pub(super) struct RoomCandidateQuery<'a> {
    pub ops: &'a [OperatorInput],
    pub spec: &'a RoomSpec,
    pub timeline: &'a Timeline,
    pub center_used: u64,
    pub lock: &'a ParsedLock,
    pub other_locked: u64,
    pub allow_assist: bool,
    pub clue_policy: &'a CluePolicy,
    pub is_paired_category: bool,
}

#[derive(Clone)]
struct CrewMember {
    mask: u64,
    fill: u8,
}

struct SigGroup {
    unit: f64,
    drain: f64,
    unit_q: i64,
    drain_q: i64,
    clue_sig: u32,
    members: Vec<CrewMember>,
}

#[derive(Clone)]
struct SigPair {
    ga: usize,
    gb: usize,
    ub: f64,
    quick_clue: f64,
    best_h: u8,
    assist_on_a: bool,
}

fn enumerate_subsets(pool: &[usize], max_size: usize, required: u64, out: &mut Vec<u64>) {
    let req_cnt = required.count_ones() as usize;
    if req_cnt > max_size {
        return;
    }
    let free: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| (required & (1u64 << i)) == 0)
        .collect();
    let max_add = max_size - req_cnt;
    let n = free.len();

    out.push(required);
    if max_add == 0 || n == 0 {
        return;
    }
    for i in 0..n {
        let m1 = required | (1u64 << free[i]);
        out.push(m1);
        if max_add >= 2 {
            for j in (i + 1)..n {
                let m2 = m1 | (1u64 << free[j]);
                out.push(m2);
                if max_add >= 3 {
                    for &fk in &free[(j + 1)..n] {
                        out.push(m2 | (1u64 << fk));
                    }
                }
            }
        }
    }
}

fn center_opportunity_cost(
    op: &OperatorInput,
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

pub(super) fn enumerate_centers(
    input: &SolveInput,
    locks: &FxHashMap<String, ParsedLock>,
    global_locked: u64,
) -> Vec<CenterCandidate> {
    let ops = &input.operators;
    let slots = input.levels.center.min(3) as usize;
    let c_lock = locks.get("center").cloned().unwrap_or_default();
    let other_locked = global_locked & !(c_lock.lock_a | c_lock.lock_b);
    let op_costs: Vec<f64> = ops
        .iter()
        .map(|op| center_opportunity_cost(op, input.mfg, input.grow, &input.clue_policy))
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
    ops: &[OperatorInput],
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

pub(super) fn generate_room_candidates(query: &RoomCandidateQuery<'_>) -> Vec<Vec<RoomCandidate>> {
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

fn clue_sig_of(ops: &[OperatorInput], mask: u64, is_guest: bool) -> u32 {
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

fn build_sig_groups(ops: &[OperatorInput], spec: &RoomSpec, subs: &[u64]) -> Vec<SigGroup> {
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

fn bonus_fingerprint(ops: &[OperatorInput], spec: &RoomSpec, mask: u64) -> u64 {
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

fn expand_assist_bucket(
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
