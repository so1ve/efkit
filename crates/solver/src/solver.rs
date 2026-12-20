use rustc_hash::{FxHashMap, FxHashSet};

use crate::physics::{
    ASSIST_MOOD, AssistPlanInternal, EPS, RoomKind, RoomSpec, SimOutcome, Timeline,
    assist_to_result, build_assist_plan, build_production_summary, build_room_specs,
    crew_stats_mask, evaluate_clue_distribution, fast_clue_score_from_sigs, op_bonus_for_room,
    op_mood_down_for_room, shift_work_upper_bound, simulate_facility, trace_center_mood_curves,
    trace_facility_mood_curves,
};
use crate::types::{
    Category, CenterResult, ClueBalanceMode, ClueDistribution, CluePolicy, ClueSnipeMode,
    EvaluateInput, FacilityLevels, GrowAllocation, MfgKind, ObjectiveMode, ObjectiveWeights,
    OperatorInput, RoomLock, RoomResult, SolveInput, SolveOutput,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedLock {
    hour: Option<u8>,
    lock_a: u64,
    lock_b: u64,
}

impl Default for ParsedLock {
    fn default() -> Self {
        Self {
            hour: None,
            lock_a: 0,
            lock_b: 0,
        }
    }
}

#[derive(Debug, Clone)]
struct CenterCandidate {
    h_center: u8,
    rec_a: u64,
    rec_b: u64,
    used: u64,
    u_a: f64,
    u_b: f64,
    timeline: Timeline,
}

#[derive(Debug, Clone)]
struct RoomCandidate {
    h: u8,
    rel_a: u64,
    rel_b: u64,
    fill_a: u8,
    fill_b: u8,
    used: u64,
    assist_plan: Option<AssistPlanInternal>,
    /// True simulated daily equivalent hours
    value: f64,
    /// For Guest room: clue balance/policy score (0.0 for non-guest)
    clue_score: f64,
}

#[derive(Debug, Clone)]
struct BestSolution {
    center: CenterCandidate,
    picks: Vec<(usize, RoomCandidate)>, // (spec_idx, cand)
    cat_scores: Vec<f64>,               // aligned with priority
    weighted_score: f64,
    clue_score: f64,
}

fn mask_to_names(ops: &[OperatorInput], mask: u64) -> Vec<String> {
    let mut out = Vec::new();
    let mut m = mask;
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        out.push(ops[idx].name.clone());
    }
    out
}

fn mask_to_indices(mask: u64) -> Vec<usize> {
    let mut out = Vec::new();
    let mut m = mask;
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        out.push(idx);
    }
    out
}

fn parse_locks(
    ops: &[OperatorInput],
    locks: &[RoomLock],
    levels: FacilityLevels,
) -> Result<(FxHashMap<String, ParsedLock>, u64), String> {
    let name_to_idx: FxHashMap<&str, usize> = ops
        .iter()
        .enumerate()
        .map(|(i, o)| (o.name.as_str(), i))
        .collect();
    let mut map: FxHashMap<String, ParsedLock> = FxHashMap::default();
    let mut global_locked = 0u64;

    let max_slots = |key: &str| -> u8 {
        match key {
            "center" => levels.center.min(3),
            "guest" => levels.guest,
            "mfg1" => levels.mfg1,
            "mfg2" => levels.mfg2,
            "grow" => levels.grow,
            _ => 0,
        }
    };

    for l in locks {
        let slots = max_slots(&l.room_key);
        if slots == 0 {
            continue;
        }
        if let Some(h) = l.hour {
            if h < 1 || h > 23 {
                return Err(format!(
                    "设施 {} 锁定换班时刻 {} 无效（需 1–23）",
                    l.room_key, h
                ));
            }
        }
        let mut lock_a = 0u64;
        let mut lock_b = 0u64;
        for name in &l.locked_a {
            let Some(&idx) = name_to_idx.get(name.as_str()) else {
                continue;
            };
            let bit = 1u64 << idx;
            if (global_locked & bit) != 0 || (lock_a & bit) != 0 {
                return Err(format!("干员「{}」在锁定配置中重复出现", name));
            }
            lock_a |= bit;
            global_locked |= bit;
        }
        for name in &l.locked_b {
            let Some(&idx) = name_to_idx.get(name.as_str()) else {
                continue;
            };
            let bit = 1u64 << idx;
            if (global_locked & bit) != 0 || (lock_b & bit) != 0 {
                return Err(format!("干员「{}」在锁定配置中重复出现", name));
            }
            lock_b |= bit;
            global_locked |= bit;
        }
        if lock_a.count_ones() as u8 > slots || lock_b.count_ones() as u8 > slots {
            return Err(format!(
                "设施 {} 锁定人数超过工位上限 {}",
                l.room_key, slots
            ));
        }
        map.insert(
            l.room_key.clone(),
            ParsedLock {
                hour: l.hour,
                lock_a,
                lock_b,
            },
        );
    }
    Ok((map, global_locked))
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
                    for k in (j + 1)..n {
                        out.push(m2 | (1u64 << free[k]));
                    }
                }
            }
        }
    }
}

fn is_strong_snipe(policy: &CluePolicy) -> bool {
    !policy.snipe_clues.is_empty() && policy.snipe_mode == ClueSnipeMode::Strong
}

fn effective_clue_speed_tol(policy: &CluePolicy) -> f64 {
    if !policy.snipe_clues.is_empty() {
        match policy.snipe_mode {
            ClueSnipeMode::ZeroLoss => 0.0,
            ClueSnipeMode::Light => policy.speed_tolerance.max(0.08),
            ClueSnipeMode::Strong => 0.50,
        }
    } else {
        policy.speed_tolerance
    }
}

fn center_opportunity_cost(
    op: &OperatorInput,
    mfg: [MfgKind; 2],
    grow: GrowAllocation,
    clue_policy: &CluePolicy,
) -> f64 {
    let mut cost = 0.0;
    let has_op = mfg.contains(&MfgKind::OpExp);
    let has_wp = mfg.contains(&MfgKind::WpExp);
    if has_op {
        cost += op.mfg_op_exp * 10.0;
    }
    if has_wp {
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
    if op.clue_index >= 1 && op.clue_index <= 7 && op.clue_tier > 0 {
        if clue_policy.snipe_clues.contains(&op.clue_index) {
            // Very high opportunity cost: keep targeted clue boosters OUT of Center when another +12% can cover!
            cost += 50.0;
        } else if op.clue_index != 7 {
            cost += 0.2;
        }
    }
    cost
}

fn enumerate_centers(
    ops: &[OperatorInput],
    levels: FacilityLevels,
    mfg: [MfgKind; 2],
    grow: GrowAllocation,
    clue_policy: &CluePolicy,
    locks: &FxHashMap<String, ParsedLock>,
    global_locked: u64,
) -> Vec<CenterCandidate> {
    let slots = levels.center.min(3) as usize;
    let c_lock = locks.get("center").cloned().unwrap_or_default();
    let other_locked = global_locked & !(c_lock.lock_a | c_lock.lock_b);
    let op_costs: Vec<f64> = ops
        .iter()
        .map(|op| center_opportunity_cost(op, mfg, grow, clue_policy))
        .collect();
    let mask_cost = |mut m: u64| -> f64 {
        let mut s = 0.0;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            s += op_costs[i];
        }
        s
    };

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

    let sum_rec = |mask: u64| -> f64 {
        let mut s = 0.0;
        let mut m = mask;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            s += ops[i].center_recovery;
        }
        s
    };

    // Deduplicate identical (h_center, uA, uB) keeping lowest opportunity-cost non-dominated masks
    let mut by_key: FxHashMap<(u8, i64, i64), Vec<(f64, CenterCandidate)>> = FxHashMap::default();
    let symmetric_locks = c_lock.lock_a == 0 && c_lock.lock_b == 0 && c_lock.hour.is_none();

    for &ma in &subs_a {
        let ua = sum_rec(ma);
        for &mb in &subs_b {
            if (ma & mb) != 0 {
                continue;
            }
            let ub = sum_rec(mb);
            if symmetric_locks && ub > ua + EPS {
                continue;
            }
            let hours: Vec<u8> = if let Some(lh) = c_lock.hour {
                vec![lh]
            } else if (ua - ub).abs() <= EPS {
                vec![12]
            } else if ub <= EPS {
                // When one shift has 0% bonus, h=14 maximizes peak window [0, 13.89h) for short production rest windows,
                // and h=13 avoids any center red-face tail.
                vec![14, 13]
            } else {
                vec![13, 14, 12]
            };

            let used = ma | mb;
            let cost = mask_cost(used);
            let ua_q = (ua * 10000.0).round() as i64;
            let ub_q = (ub * 10000.0).round() as i64;

            for h in hours {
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
                        u_a: ua,
                        u_b: ub,
                        timeline: Timeline::build(h, ua, ub),
                    },
                ));
            }
        }
    }

    // For each (h, uA, uB), keep the lowest opportunity-cost mask (and a 2nd alternative if it frees a high-cost op).
    let mut per_key: Vec<(f64, CenterCandidate)> = Vec::new();
    for (_, mut list) in by_key {
        list.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.used.count_ones().cmp(&b.1.used.count_ones()))
        });
        if let Some(first) = list.first().cloned() {
            per_key.push(first.clone());
            // Keep 1 alternative mask with different operator set only if first uses a high-opportunity-cost op (>= 0.8)
            if first.0 >= 0.8 {
                if let Some(alt) = list
                    .iter()
                    .skip(1)
                    .find(|(c, cand)| *c <= first.0 + 2.5 && cand.used != first.1.used)
                    .cloned()
                {
                    per_key.push(alt);
                }
            }
        }
    }

    // Sort best recovery integral first, then lowest opportunity cost!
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

    // Pareto prune across all (h, uA, uB): keep every candidate that is NOT dominated by an earlier
    // candidate having >= recovery at EVERY hour AND using a subset of operators (or <= opportunity cost with subset).
    // Crucially, this ALWAYS preserves low-occupancy centers like A=+48%, B=+0% (freeing 大潘/萤石/黎风)!
    let mut kept: Vec<(f64, CenterCandidate)> = Vec::new();
    let dominates_timeline = |a: &Timeline, b: &Timeline| -> bool {
        // Check if `a` provides >= recovery than `b` over all canonical rest windows [0,h] and [h,24]
        for h in 1..=23 {
            if a.cum[h] + 1e-6 < b.cum[h] {
                return false;
            }
            if (a.cum[24] - a.cum[h]) + 1e-6 < (b.cum[24] - b.cum[h]) {
                return false;
            }
        }
        true
    };

    for (cost, cand) in per_key {
        let dominated = kept.iter().any(|(_, prev)| {
            (prev.used & cand.used) == prev.used
                && dominates_timeline(&prev.timeline, &cand.timeline)
        });
        if dominated {
            continue;
        }
        kept.push((cost, cand));
    }

    // Stratify selection so we keep top recovery tiers AND key low-cost tiers (uB = 0, uA = 48/44/32/16/0)
    // without letting 50 near-identical +48%/+40% variants push out A=+48%/B=+0%!
    let mut out: Vec<CenterCandidate> = Vec::new();
    let mut seen_masks: FxHashSet<(u8, u64)> = FxHashSet::default();
    let mut push_unique = |c: CenterCandidate| {
        if seen_masks.insert((c.h_center, c.used)) {
            out.push(c);
        }
    };

    // 1) Top 14 highest overall recovery timelines (best full-center options)
    for (_, c) in kept.iter().take(14) {
        push_unique(c.clone());
    }
    // 2) For each operator count 0..=5, keep top 4 lowest-cost/highest-recovery timelines (guarantees +48%/0%, +48%/+16%, etc.)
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
    // Re-sort final list by descending total recovery so ties prefer higher center recovery!
    out.sort_by(|a, b| {
        b.timeline.cum[24]
            .total_cmp(&a.timeline.cum[24])
            .then_with(|| a.used.count_ones().cmp(&b.used.count_ones()))
    });
    out
}

fn generate_room_candidates(
    ops: &[OperatorInput],
    spec: &RoomSpec,
    timeline: &Timeline,
    center_used: u64,
    lock: &ParsedLock,
    other_locked: u64,
    allow_assist: bool,
    clue_policy: &CluePolicy,
    is_paired_category: bool,
) -> Vec<Vec<RoomCandidate>> {
    // Result indexed by assist_pts (0, 1, 2)
    let max_assist = if allow_assist { 2usize } else { 0usize };
    let slots = spec.slots as usize;
    let forbidden = center_used | other_locked;
    if (lock.lock_a & forbidden) != 0 || (lock.lock_b & forbidden) != 0 {
        return vec![vec![]; max_assist + 1];
    }

    let is_guest = spec.kind == RoomKind::Guest;
    let clue_weights = match clue_policy.mode {
        ClueBalanceMode::Balanced16 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        ClueBalanceMode::Balanced17 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        ClueBalanceMode::Custom => clue_policy.weights,
    };

    // Relevant operators for this room
    let rel_pool: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|&(i, op)| {
            let bit = 1u64 << i;
            if (forbidden & bit) != 0 {
                return false;
            }
            if ((lock.lock_a | lock.lock_b) & bit) != 0 {
                return true;
            }
            if op_mood_down_for_room(op, spec) > EPS {
                return true;
            }
            for j in 0..spec.num_kinds {
                if spec.weights[j] > EPS && op_bonus_for_room(op, spec, j) > EPS {
                    return true;
                }
            }
            // For Reception Room, include operators with positively-weighted OR sniped Clue skills!
            if is_guest && op.clue_index >= 1 && op.clue_index <= 7 && op.clue_tier > 0 {
                if clue_policy.snipe_clues.contains(&op.clue_index)
                    || clue_weights[(op.clue_index - 1) as usize] > EPS
                {
                    return true;
                }
            }
            false
        })
        .map(|(i, _)| i)
        .collect();

    let mut subs_a = Vec::new();
    let mut subs_b = Vec::new();
    enumerate_subsets(&rel_pool, slots, lock.lock_a, &mut subs_a);
    enumerate_subsets(&rel_pool, slots, lock.lock_b, &mut subs_b);

    // Precompute CrewStats and group by (unit_q, drain_q, clue_sig) BEFORE pairing!
    // This reduces O(|A|*|B|) (~200k) to O(|SigA|*|SigB|) (~1k), a 100x speedup!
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

    let clue_sig_of = |mask: u64| -> u32 {
        if !is_guest {
            return 0;
        }
        let mut sig = 0u32;
        let mut m = mask;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            let op = &ops[i];
            if op.clue_index >= 1 && op.clue_index <= 7 && op.clue_tier > 0 {
                let shift = ((op.clue_index - 1) * 2) as u32;
                let cur = (sig >> shift) & 3;
                let t = (op.clue_tier as u32).min(2);
                if t > cur {
                    sig = (sig & !(3 << shift)) | (t << shift);
                }
            }
        }
        sig
    };

    let build_sig_groups = |subs: &[u64]| -> Vec<SigGroup> {
        let mut map: FxHashMap<(i64, i64, u32), usize> = FxHashMap::default();
        let mut groups: Vec<SigGroup> = Vec::new();
        for &mask in subs {
            let rel_n = mask.count_ones() as usize;
            let fill = (slots - rel_n) as u8;
            let st = crew_stats_mask(ops, mask, fill, spec);
            let uq = (st.unit * 1e6).round() as i64;
            let dq = (st.drain * 1e6).round() as i64;
            let cs = clue_sig_of(mask);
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
        // Within each signature group, sort smaller masks first (Pareto dominance!)
        for g in &mut groups {
            g.members.sort_by_key(|m| (m.mask.count_ones(), m.mask));
            // Remove supersets within the exact same signature group (strictly dominated!)
            let mut pruned: Vec<CrewMember> = Vec::with_capacity(g.members.len());
            for m in g.members.drain(..) {
                if pruned.iter().any(|p| (p.mask & m.mask) == p.mask) {
                    continue;
                }
                pruned.push(m);
            }
            g.members = pruned;
        }
        groups
    };

    let groups_a = build_sig_groups(&subs_a);
    let groups_b = build_sig_groups(&subs_b);

    let hours: Vec<u8> = if let Some(lh) = lock.hour {
        vec![lh]
    } else {
        (1..=23).collect()
    };

    let symmetric_pair = lock.lock_a == 0
        && lock.lock_b == 0
        && lock.hour.is_none()
        && (timeline.u_a - timeline.u_b).abs() <= EPS
        && timeline.h_center == 12;

    // Pair signature groups (typically 30x30 = 900 pairs instead of 220,000!)
    #[derive(Clone)]
    struct SigPair {
        ga: usize,
        gb: usize,
        ub: f64,
        quick_clue: f64,
        best_h: u8,
        assist_on_a: bool,
    }

    let mut sig_buckets: Vec<Vec<SigPair>> = vec![Vec::new(); max_assist + 1];
    let mut ud_cache: FxHashMap<(i64, i64, i64, i64, u8), (u8, f64, f64, bool)> =
        FxHashMap::default();

    for (ga_i, ga) in groups_a.iter().enumerate() {
        for (gb_i, gb) in groups_b.iter().enumerate() {
            if symmetric_pair && gb_i < ga_i {
                continue;
            }
            for pts in 0..=max_assist {
                let key = (ga.unit_q, ga.drain_q, gb.unit_q, gb.drain_q, pts as u8);
                let (best_h, ub, frac_a, assist_on_a) = *ud_cache.entry(key).or_insert_with(|| {
                    let mut best_v = -1.0f64;
                    let mut best_hr = hours[0];
                    let mut best_fa = 0.5f64;
                    let mut best_on_a = true;
                    let assist_mood_avg = if slots > 0 && pts > 0 {
                        ASSIST_MOOD * (pts as f64) / (slots as f64)
                    } else {
                        0.0
                    };

                    for &h in &hours {
                        let r_a = timeline.recovery_a_rest(h as usize);
                        let r_b = timeline.recovery_b_rest(h as usize);
                        if pts == 0 {
                            let (wa, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, 0.0);
                            let (wb, _) =
                                shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, 0.0);
                            let ya = ga.unit * wa;
                            let v = ya + gb.unit * wb;
                            if v > best_v + EPS {
                                best_v = v;
                                best_hr = h;
                                best_fa = if v > EPS { ya / v } else { 0.5 };
                                best_on_a = true;
                            }
                        } else {
                            let (wa1, _) =
                                shift_work_upper_bound(ga.drain, h as f64, r_a, assist_mood_avg);
                            let (wb1, _) =
                                shift_work_upper_bound(gb.drain, (24 - h) as f64, r_b, 0.0);
                            let ya1 = ga.unit * wa1;
                            let v1 = ya1 + gb.unit * wb1;
                            if v1 > best_v + EPS {
                                best_v = v1;
                                best_hr = h;
                                best_fa = if v1 > EPS { ya1 / v1 } else { 0.5 };
                                best_on_a = true;
                            }
                            let (wa2, _) = shift_work_upper_bound(ga.drain, h as f64, r_a, 0.0);
                            let (wb2, _) = shift_work_upper_bound(
                                gb.drain,
                                (24 - h) as f64,
                                r_b,
                                assist_mood_avg,
                            );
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
                    (best_hr, best_v, best_fa, best_on_a)
                });

                let quick_clue = if is_guest {
                    fast_clue_score_from_sigs(ga.clue_sig, gb.clue_sig, ub, frac_a, clue_policy)
                } else {
                    0.0
                };

                sig_buckets[pts].push(SigPair {
                    ga: ga_i,
                    gb: gb_i,
                    ub,
                    quick_clue,
                    best_h,
                    assist_on_a,
                });
            }
        }
    }

    let all_non_rel: Vec<usize> = (0..ops.len())
        .filter(|&i| {
            let bit = 1u64 << i;
            if ((forbidden | lock.lock_a | lock.lock_b) & bit) != 0 {
                return false;
            }
            let op = &ops[i];
            op_mood_down_for_room(op, spec) <= EPS
                && (0..spec.num_kinds).all(|j| op_bonus_for_room(op, spec, j) <= EPS)
                && (!is_guest || op.clue_index == 0)
        })
        .collect();

    let mut out_buckets: Vec<Vec<RoomCandidate>> = vec![Vec::new(); max_assist + 1];
    let strong_snipe = is_guest && is_strong_snipe(clue_policy);
    let eff_tol = effective_clue_speed_tol(clue_policy);

    // Exact simulation cache keyed by (unit_a_q, drain_a_q, unit_b_q, drain_b_q, pts, assist_on_a,
    // sorted individual bonus sigs for assist>0) -> (exact_val, best_sim_h)!
    let mut sim_cache: FxHashMap<(i64, i64, i64, i64, u8, bool, u64), (f64, u8)> =
        FxHashMap::default();

    let bonus_fingerprint = |mask: u64| -> u64 {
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
    };

    for pts in 0..=max_assist {
        let sp_list = &mut sig_buckets[pts];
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

        let mut kept: Vec<RoomCandidate> = Vec::new();
        // For paired 2-same-category rooms (2干员/2武器), allow a richer Pareto frontier + stratified low-mask retention!
        let max_keep = if is_paired_category {
            320
        } else if is_guest {
            160
        } else {
            100
        };
        let mut by_count_kept = [0usize; 7];
        let per_count_cap = if is_paired_category { 65 } else { max_keep };

        for sp in sp_list.iter() {
            if kept.len() >= max_keep {
                break;
            }
            let ga = &groups_a[sp.ga];
            let gb = &groups_b[sp.gb];

            // Fast global UB check: if even the empty-mask candidate (if any) already beats sp.ub, we're done!
            if !is_guest && !is_paired_category {
                if kept
                    .iter()
                    .any(|k| k.used == (lock.lock_a | lock.lock_b) && k.value >= sp.ub - EPS)
                {
                    break;
                }
            }

            let mut expanded_for_sp = 0usize;
            for ma in &ga.members {
                for mb in &gb.members {
                    if (ma.mask & mb.mask) != 0 {
                        continue;
                    }
                    if symmetric_pair && sp.ga == sp.gb && mb.mask < ma.mask {
                        continue;
                    }
                    let used = ma.mask | mb.mask;
                    let cnt_idx = (used.count_ones() as usize).min(6);
                    if is_paired_category && by_count_kept[cnt_idx] >= per_count_cap {
                        continue;
                    }

                    // Quick UB dominance check before simulating!
                    if !is_guest {
                        if kept
                            .iter()
                            .any(|k| (k.used & used) == k.used && k.value >= sp.ub - EPS)
                        {
                            continue;
                        }
                    }

                    // Pick concrete dummy fillers disjoint from rel_a | rel_b
                    let mut sim_a = ma.mask;
                    let mut sim_b = mb.mask;
                    let mut f_idx = 0usize;
                    for _ in 0..ma.fill {
                        while f_idx < all_non_rel.len()
                            && ((sim_a | sim_b) & (1u64 << all_non_rel[f_idx])) != 0
                        {
                            f_idx += 1;
                        }
                        if f_idx < all_non_rel.len() {
                            sim_a |= 1u64 << all_non_rel[f_idx];
                            f_idx += 1;
                        }
                    }
                    for _ in 0..mb.fill {
                        while f_idx < all_non_rel.len()
                            && ((sim_a | sim_b) & (1u64 << all_non_rel[f_idx])) != 0
                        {
                            f_idx += 1;
                        }
                        if f_idx < all_non_rel.len() {
                            sim_b |= 1u64 << all_non_rel[f_idx];
                            f_idx += 1;
                        }
                    }

                    let actual_fill_a = (sim_a & !ma.mask).count_ones() as u8;
                    let actual_fill_b = (sim_b & !mb.mask).count_ones() as u8;
                    let ap = if pts > 0 {
                        let target_crew = if sp.assist_on_a { sim_a } else { sim_b };
                        build_assist_plan(target_crew, pts as u8, sp.assist_on_a)
                    } else {
                        None
                    };

                    // Cache simulation by exact physical signature!
                    let bfp = if pts > 0 {
                        bonus_fingerprint(if sp.assist_on_a { sim_a } else { sim_b })
                    } else {
                        0
                    };
                    let cache_key = (
                        ga.unit_q,
                        ga.drain_q,
                        gb.unit_q,
                        gb.drain_q,
                        pts as u8,
                        sp.assist_on_a,
                        bfp,
                    );

                    let (best_val, best_sim_h) =
                        if actual_fill_a == ma.fill && actual_fill_b == mb.fill {
                            *sim_cache.entry(cache_key).or_insert_with(|| {
                                let (wa_chk, stable_a_chk) = shift_work_upper_bound(
                                    ga.drain,
                                    sp.best_h as f64,
                                    timeline.recovery_a_rest(sp.best_h as usize),
                                    0.0,
                                );
                                let (wb_chk, stable_b_chk) = shift_work_upper_bound(
                                    gb.drain,
                                    (24 - sp.best_h) as f64,
                                    timeline.recovery_b_rest(sp.best_h as usize),
                                    0.0,
                                );
                                if pts == 0 && stable_a_chk && stable_b_chk {
                                    return (ga.unit * wa_chk + gb.unit * wb_chk, sp.best_h);
                                }
                                let mut bv = -1.0f64;
                                let mut bh = sp.best_h;
                                let try_hours: Vec<u8> = if let Some(lh) = lock.hour {
                                    vec![lh]
                                } else if pts > 0 {
                                    let mut v = vec![sp.best_h];
                                    for delta in [-2i16, -1, 1, 2] {
                                        let nh = sp.best_h as i16 + delta;
                                        if (1..=23).contains(&nh) {
                                            v.push(nh as u8);
                                        }
                                    }
                                    v
                                } else {
                                    let mut v = vec![sp.best_h];
                                    if sp.best_h > 1 {
                                        v.push(sp.best_h - 1);
                                    }
                                    if sp.best_h < 23 {
                                        v.push(sp.best_h + 1);
                                    }
                                    v
                                };
                                for th in try_hours {
                                    let sim = simulate_facility(
                                        ops,
                                        spec,
                                        sim_a,
                                        sim_b,
                                        th,
                                        timeline,
                                        ap.as_ref(),
                                    );
                                    if sim.converged && sim.avg > bv + EPS {
                                        bv = sim.avg;
                                        bh = th;
                                    }
                                }
                                (bv, bh)
                            })
                        } else {
                            let sim = simulate_facility(
                                ops,
                                spec,
                                sim_a,
                                sim_b,
                                sp.best_h,
                                timeline,
                                ap.as_ref(),
                            );
                            if sim.converged {
                                (sim.avg, sp.best_h)
                            } else {
                                (-1.0, sp.best_h)
                            }
                        };

                    if best_val < 0.0 {
                        continue;
                    }

                    let clue_score = if is_guest {
                        let (_, cs) = evaluate_clue_distribution(
                            ops,
                            sim_a,
                            sim_b,
                            best_sim_h,
                            best_val,
                            spec,
                            timeline,
                            ap.as_ref(),
                            clue_policy,
                        );
                        cs
                    } else {
                        0.0
                    };

                    let dominated = kept.iter().any(|k| {
                        (k.used & used) == k.used
                            && k.value >= best_val - 1e-6
                            && (!is_guest || k.clue_score >= clue_score - 1e-6)
                    });
                    if dominated {
                        continue;
                    }

                    kept.retain(|k| {
                        let drop_it = (used & k.used) == used
                            && best_val >= k.value - 1e-6
                            && (!is_guest || clue_score >= k.clue_score - 1e-6)
                            && (used != k.used
                                || best_val > k.value + 1e-6
                                || (is_guest && clue_score > k.clue_score + 1e-6));
                        if drop_it {
                            let kc = (k.used.count_ones() as usize).min(6);
                            by_count_kept[kc] = by_count_kept[kc].saturating_sub(1);
                        }
                        !drop_it
                    });

                    kept.push(RoomCandidate {
                        h: best_sim_h,
                        rel_a: ma.mask,
                        rel_b: mb.mask,
                        fill_a: actual_fill_a,
                        fill_b: actual_fill_b,
                        used,
                        assist_plan: ap,
                        value: best_val,
                        clue_score,
                    });
                    by_count_kept[cnt_idx] += 1;
                    expanded_for_sp += 1;
                    if kept.len() >= max_keep || (!is_paired_category && expanded_for_sp >= 12) {
                        break;
                    }
                }
                if kept.len() >= max_keep || (!is_paired_category && expanded_for_sp >= 12) {
                    break;
                }
            }
        }

        // Always guarantee a lock-only / pure-filler fallback exists for paired categories (2干员 / 2武器)
        // so disjoint 2-room pairing can NEVER fail even if all relevant ops are busy in room 1!
        let base_mask = lock.lock_a | lock.lock_b;
        if is_paired_category && !kept.iter().any(|k| k.used == base_mask) {
            let fill_a = (slots - lock.lock_a.count_ones() as usize) as u8;
            let fill_b = (slots - lock.lock_b.count_ones() as usize) as u8;
            let mut sim_a = lock.lock_a;
            let mut sim_b = lock.lock_b;
            let mut f_idx = 0usize;
            for _ in 0..fill_a {
                while f_idx < all_non_rel.len()
                    && ((sim_a | sim_b) & (1u64 << all_non_rel[f_idx])) != 0
                {
                    f_idx += 1;
                }
                if f_idx < all_non_rel.len() {
                    sim_a |= 1u64 << all_non_rel[f_idx];
                    f_idx += 1;
                }
            }
            for _ in 0..fill_b {
                while f_idx < all_non_rel.len()
                    && ((sim_a | sim_b) & (1u64 << all_non_rel[f_idx])) != 0
                {
                    f_idx += 1;
                }
                if f_idx < all_non_rel.len() {
                    sim_b |= 1u64 << all_non_rel[f_idx];
                    f_idx += 1;
                }
            }
            let actual_fill_a = (sim_a & !lock.lock_a).count_ones() as u8;
            let actual_fill_b = (sim_b & !lock.lock_b).count_ones() as u8;
            let h_fb = lock.hour.unwrap_or(12);
            let ap = if pts > 0 {
                build_assist_plan(sim_a, pts as u8, true)
            } else {
                None
            };
            let sim = simulate_facility(ops, spec, sim_a, sim_b, h_fb, timeline, ap.as_ref());
            if sim.converged {
                kept.push(RoomCandidate {
                    h: h_fb,
                    rel_a: lock.lock_a,
                    rel_b: lock.lock_b,
                    fill_a: actual_fill_a,
                    fill_b: actual_fill_b,
                    used: base_mask,
                    assist_plan: ap,
                    value: sim.avg,
                    clue_score: 0.0,
                });
            }
        }

        // Final sort: strong snipe sorts by clue_score first; otherwise by primary value descending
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
        out_buckets[pts] = kept;
    }

    out_buckets
}

fn compare_lex_category(
    cat: Category,
    va: f64,
    a_clue: f64,
    vb: f64,
    b_clue: f64,
    clue_speed_tol: f64,
    strong_snipe: bool,
) -> std::cmp::Ordering {
    if cat == Category::Clue && strong_snipe {
        if (a_clue - b_clue).abs() > 1e-3 {
            return a_clue.total_cmp(&b_clue);
        }
        if (va - vb).abs() > 1e-5 {
            return va.total_cmp(&vb);
        }
        return std::cmp::Ordering::Equal;
    }
    let tol = if cat == Category::Clue && clue_speed_tol > EPS {
        va.max(vb) * clue_speed_tol
    } else {
        1e-5
    };
    if (va - vb).abs() > tol {
        return va.total_cmp(&vb);
    }
    // Within clue speed tolerance, prefer higher clue balance/policy score!
    if cat == Category::Clue && (a_clue - b_clue).abs() > 1e-4 {
        return a_clue.total_cmp(&b_clue);
    }
    std::cmp::Ordering::Equal
}

fn compare_lex_prefix(
    step: usize,
    step_groups: &[(Category, Vec<usize>)],
    priority: &[Category],
    cur_scores: &[f64],
    cur_clue: f64,
    inc_scores: &[f64],
    inc_clue: f64,
    clue_speed_tol: f64,
    strong_snipe: bool,
) -> std::cmp::Ordering {
    for prev in 0..step {
        let pcat = step_groups[prev].0;
        let pi = priority.iter().position(|&c| c == pcat).unwrap();
        let ord = compare_lex_category(
            pcat,
            cur_scores[pi],
            cur_clue,
            inc_scores[pi],
            inc_clue,
            clue_speed_tol,
            strong_snipe,
        );
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

fn compare_lex(
    a_scores: &[f64],
    a_clue: f64,
    b_scores: &[f64],
    b_clue: f64,
    priority: &[Category],
    clue_speed_tol: f64,
    strong_snipe: bool,
) -> std::cmp::Ordering {
    for (i, &cat) in priority.iter().enumerate() {
        let ord = compare_lex_category(
            cat,
            a_scores[i],
            a_clue,
            b_scores[i],
            b_clue,
            clue_speed_tol,
            strong_snipe,
        );
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a_clue.total_cmp(&b_clue)
}

fn weighted_value(
    cat_scores: &[f64],
    priority: &[Category],
    weights: &ObjectiveWeights,
    clue_score: f64,
) -> f64 {
    let mut total = 0.0;
    for (i, &cat) in priority.iter().enumerate() {
        let w = match cat {
            Category::Clue => weights.clue,
            Category::OpExp => weights.op_exp,
            Category::WpExp => weights.wp_exp,
            Category::Grow => weights.grow,
        };
        // Normalize clue (eq_hours ~ 50) & mfg (~ 100) & grow (~ 350) roughly onto comparable scale
        let scale = match cat {
            Category::Clue => 1.0,
            Category::OpExp => 1.0,
            Category::WpExp => 1.0,
            Category::Grow => 0.25,
        };
        total += w * scale * cat_scores[i];
    }
    // Small tie-breaker for balanced clue distribution
    total + clue_score * 0.02
}

fn room_candidate_buckets_equal(a: &[Vec<RoomCandidate>], b: &[Vec<RoomCandidate>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(ba, bb)| {
            ba.len() == bb.len()
                && ba.iter().zip(bb.iter()).all(|(ca, cb)| {
                    ca.h == cb.h
                        && ca.rel_a == cb.rel_a
                        && ca.rel_b == cb.rel_b
                        && ca.fill_a == cb.fill_a
                        && ca.fill_b == cb.fill_b
                        && ca.used == cb.used
                        && ca.value.to_bits() == cb.value.to_bits()
                        && ca.clue_score.to_bits() == cb.clue_score.to_bits()
                        && ca.assist_plan == cb.assist_plan
                })
        })
}

fn paired_specs_are_symmetric(
    a: &RoomSpec,
    b: &RoomSpec,
    lock_a: &ParsedLock,
    lock_b: &ParsedLock,
) -> bool {
    matches!(
        (a.kind, b.kind),
        (RoomKind::Mfg1, RoomKind::Mfg2) | (RoomKind::Mfg2, RoomKind::Mfg1)
    ) && a.category == b.category
        && a.level == b.level
        && a.slots == b.slots
        && a.num_kinds == b.num_kinds
        && a.weights
            .iter()
            .zip(b.weights.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits())
        && lock_a == lock_b
}

pub fn solve(input: &SolveInput) -> SolveOutput {
    if input.operators.is_empty() {
        return error_output("干员名单为空，请先选择干员或一键全精四");
    }
    if input.operators.len() > 64 {
        return error_output("干员数量超过求解器上限 64");
    }
    if input.levels.center < 1 || input.levels.center > 5 {
        return error_output("总控中枢等级需在 1–5 之间");
    }
    if input.grow.total() > u16::from(input.levels.grow) * 3 {
        return error_output("培养位总数超过培养舱等级上限");
    }

    let (locks, global_locked) = match parse_locks(&input.operators, &input.locks, input.levels) {
        Ok(v) => v,
        Err(e) => return error_output(&e),
    };

    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let priority = if input.priority.is_empty() {
        vec![
            Category::Clue,
            Category::OpExp,
            Category::WpExp,
            Category::Grow,
        ]
    } else {
        input.priority.clone()
    };

    // Group specs by category in priority order (handles 2-same-mfg jointly!)
    let mut step_groups: Vec<(Category, Vec<usize>)> = Vec::new();
    for &cat in &priority {
        let idxs: Vec<usize> = specs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.category == cat)
            .map(|(i, _)| i)
            .collect();
        if !idxs.is_empty() {
            step_groups.push((cat, idxs));
        }
    }

    let centers = enumerate_centers(
        &input.operators,
        input.levels,
        input.mfg,
        input.grow,
        &input.clue_policy,
        &locks,
        global_locked,
    );
    if centers.is_empty() {
        return error_output("找不到满足锁定约束的总控中枢排班方案");
    }

    let eff_clue_tol = effective_clue_speed_tol(&input.clue_policy);
    let strong_snipe = is_strong_snipe(&input.clue_policy);

    let n_ops = input.operators.len() as u32;
    let center_slots_total = (input.levels.center.min(3) as u32) * 2;
    let max_assist = if input.assist { 2usize } else { 0usize };

    let mut best: Option<BestSolution> = None;
    let mut nodes_visited = 0u64;
    let mut centers_evaluated = 0u32;
    let mut search_complete = true;
    let max_nodes = input.max_nodes.max(50_000);

    for center in centers {
        if nodes_visited >= max_nodes {
            search_complete = false;
            break;
        }
        centers_evaluated += 1;

        // Generate per-spec candidates under this center timeline
        let mut spec_cands: Vec<Vec<Vec<RoomCandidate>>> = Vec::with_capacity(specs.len());
        let mut feasible = true;
        for (si, spec) in specs.iter().enumerate() {
            let lock = locks.get(spec.key).cloned().unwrap_or_default();
            let other_locked = global_locked & !(lock.lock_a | lock.lock_b);
            let is_paired = step_groups
                .iter()
                .any(|(_, idxs)| idxs.len() > 1 && idxs.contains(&si));
            let cands = generate_room_candidates(
                &input.operators,
                spec,
                &center.timeline,
                center.used,
                &lock,
                other_locked,
                input.assist,
                &input.clue_policy,
                is_paired,
            );
            if cands.iter().all(|b| b.is_empty()) {
                feasible = false;
                break;
            }
            spec_cands.push(cands);
        }
        if !feasible {
            continue;
        }
        let step_symmetric: Vec<bool> = step_groups
            .iter()
            .map(|(_, idxs)| {
                if idxs.len() != 2 {
                    return false;
                }
                let s1 = idxs[0];
                let s2 = idxs[1];
                let lock1 = locks.get(specs[s1].key).cloned().unwrap_or_default();
                let lock2 = locks.get(specs[s2].key).cloned().unwrap_or_default();
                paired_specs_are_symmetric(&specs[s1], &specs[s2], &lock1, &lock2)
                    && room_candidate_buckets_equal(&spec_cands[s1], &spec_cands[s2])
            })
            .collect();

        // Precompute step-level optimistic upper bounds (for fast B&B pruning)
        let n_steps = step_groups.len();
        let mut step_ub = vec![[0.0f64; 3]; n_steps];
        let bucket_max = |bucket: &[RoomCandidate]| -> f64 {
            bucket.iter().map(|c| c.value).fold(0.0f64, f64::max)
        };
        for (si, (_, idxs)) in step_groups.iter().enumerate() {
            for a_left in 0..=max_assist {
                if idxs.len() == 1 {
                    let mut m = 0.0f64;
                    for p in 0..=a_left {
                        m = m.max(bucket_max(&spec_cands[idxs[0]][p]));
                    }
                    step_ub[si][a_left] = m;
                } else {
                    // 2 rooms of same category (e.g., 2干员 or 2武器)
                    let mut m = 0.0f64;
                    for p1 in 0..=a_left {
                        let v1 = bucket_max(&spec_cands[idxs[0]][p1]);
                        for p2 in 0..=(a_left - p1) {
                            let v2 = bucket_max(&spec_cands[idxs[1]][p2]);
                            m = m.max(v1 + v2);
                        }
                    }
                    step_ub[si][a_left] = m;
                }
            }
        }
        let clue_score_ub = specs
            .iter()
            .enumerate()
            .filter(|(_, spec)| spec.category == Category::Clue)
            .flat_map(|(si, _)| spec_cands[si].iter())
            .flat_map(|bucket| bucket.iter())
            .map(|c| c.clue_score)
            .fold(0.0f64, f64::max);

        // Quick global upper-bound check before entering DFS for this center
        if let Some(ref inc) = best {
            match input.objective {
                ObjectiveMode::Lexicographic => {
                    if !(step_groups[0].0 == Category::Clue && strong_snipe) {
                        let pi = priority
                            .iter()
                            .position(|&c| c == step_groups[0].0)
                            .unwrap();
                        let tol = if step_groups[0].0 == Category::Clue {
                            inc.cat_scores[pi] * eff_clue_tol
                        } else {
                            1e-5
                        };
                        if step_ub[0][max_assist] < inc.cat_scores[pi] - tol - 1e-5 {
                            continue;
                        }
                    }
                }
                ObjectiveMode::Weighted => {
                    let mut ub_scores = vec![0.0; priority.len()];
                    for (si, (cat, _)) in step_groups.iter().enumerate() {
                        if let Some(pi) = priority.iter().position(|&c| c == *cat) {
                            ub_scores[pi] = step_ub[si][max_assist];
                        }
                    }
                    let w_ub = weighted_value(&ub_scores, &priority, &input.weights, clue_score_ub);
                    if w_ub < inc.weighted_score - 1e-5 {
                        continue;
                    }
                }
            }
        }

        let mut cur_picks: Vec<(usize, RoomCandidate)> = Vec::with_capacity(specs.len());
        let mut cur_scores = vec![0.0f64; priority.len()];

        #[allow(clippy::too_many_arguments)]
        fn dfs(
            step: usize,
            used: u64,
            fillers_used: u32,
            assist_left: usize,
            cur_clue: f64,
            step_groups: &[(Category, Vec<usize>)],
            spec_cands: &[Vec<Vec<RoomCandidate>>],
            step_ub: &[[f64; 3]],
            step_symmetric: &[bool],
            priority: &[Category],
            objective: ObjectiveMode,
            weights: &ObjectiveWeights,
            clue_speed_tol: f64,
            strong_snipe: bool,
            clue_score_ub: f64,
            n_ops: u32,
            center: &CenterCandidate,
            cur_picks: &mut Vec<(usize, RoomCandidate)>,
            cur_scores: &mut [f64],
            best: &mut Option<BestSolution>,
            nodes: &mut u64,
            max_nodes: u64,
            complete: &mut bool,
        ) {
            if *nodes >= max_nodes {
                *complete = false;
                return;
            }
            *nodes += 1;

            if step == step_groups.len() {
                let w_score = weighted_value(cur_scores, priority, weights, cur_clue);
                let is_better = match best {
                    None => true,
                    Some(inc) => match objective {
                        ObjectiveMode::Lexicographic => {
                            compare_lex(
                                cur_scores,
                                cur_clue,
                                &inc.cat_scores,
                                inc.clue_score,
                                priority,
                                clue_speed_tol,
                                strong_snipe,
                            ) == std::cmp::Ordering::Greater
                        }
                        ObjectiveMode::Weighted => w_score > inc.weighted_score + 1e-6,
                    },
                };
                if is_better {
                    *best = Some(BestSolution {
                        center: center.clone(),
                        picks: cur_picks.clone(),
                        cat_scores: cur_scores.to_vec(),
                        weighted_score: w_score,
                        clue_score: cur_clue,
                    });
                }
                return;
            }

            // Branch-and-bound pruning
            if let Some(inc) = best.as_ref() {
                match objective {
                    ObjectiveMode::Lexicographic => {
                        match compare_lex_prefix(
                            step,
                            step_groups,
                            priority,
                            cur_scores,
                            cur_clue,
                            &inc.cat_scores,
                            inc.clue_score,
                            clue_speed_tol,
                            strong_snipe,
                        ) {
                            std::cmp::Ordering::Less => return,
                            std::cmp::Ordering::Greater => {}
                            std::cmp::Ordering::Equal => {
                                let cur_cat = step_groups[step].0;
                                let ci = priority.iter().position(|&c| c == cur_cat).unwrap();
                                let ub_ord = compare_lex_category(
                                    cur_cat,
                                    step_ub[step][assist_left],
                                    clue_score_ub,
                                    inc.cat_scores[ci],
                                    inc.clue_score,
                                    clue_speed_tol,
                                    strong_snipe,
                                );
                                if ub_ord == std::cmp::Ordering::Less {
                                    return;
                                }
                            }
                        }
                    }
                    ObjectiveMode::Weighted => {
                        let mut rem_scores = cur_scores.to_vec();
                        for s in step..step_groups.len() {
                            let sc = step_groups[s].0;
                            if let Some(pi) = priority.iter().position(|&c| c == sc) {
                                rem_scores[pi] = step_ub[s][assist_left];
                            }
                        }
                        let ub_w = weighted_value(
                            &rem_scores,
                            priority,
                            weights,
                            clue_score_ub.max(cur_clue),
                        );
                        if ub_w <= inc.weighted_score + 1e-6 {
                            return;
                        }
                    }
                }
            }

            let (cat, ref idxs) = step_groups[step];
            let pi = priority.iter().position(|&c| c == cat).unwrap();

            if idxs.len() == 1 {
                let s_idx = idxs[0];
                // Try assist allocations in descending order of best candidate value
                let mut assist_order: Vec<usize> = (0..=assist_left).collect();
                assist_order.sort_by(|&a, &b| {
                    let va = spec_cands[s_idx][a]
                        .first()
                        .map(|c| c.value)
                        .unwrap_or(-1.0);
                    let vb = spec_cands[s_idx][b]
                        .first()
                        .map(|c| c.value)
                        .unwrap_or(-1.0);
                    vb.total_cmp(&va)
                });

                for p in assist_order {
                    for cand in &spec_cands[s_idx][p] {
                        if (used & cand.used) != 0 {
                            continue;
                        }
                        let new_used = used | cand.used;
                        let new_fill = fillers_used + cand.fill_a as u32 + cand.fill_b as u32;
                        if new_used.count_ones() + new_fill > n_ops {
                            continue;
                        }

                        // Step-level immediate prune
                        if let Some(inc) = best.as_ref() {
                            if objective == ObjectiveMode::Lexicographic {
                                let pref_ord = compare_lex_prefix(
                                    step,
                                    step_groups,
                                    priority,
                                    cur_scores,
                                    cur_clue,
                                    &inc.cat_scores,
                                    inc.clue_score,
                                    clue_speed_tol,
                                    strong_snipe,
                                );
                                if pref_ord == std::cmp::Ordering::Equal {
                                    let cand_clue = if cat == Category::Clue {
                                        cand.clue_score
                                    } else {
                                        cur_clue
                                    };
                                    if compare_lex_category(
                                        cat,
                                        cand.value,
                                        cand_clue,
                                        inc.cat_scores[pi],
                                        inc.clue_score,
                                        clue_speed_tol,
                                        strong_snipe,
                                    ) == std::cmp::Ordering::Less
                                    {
                                        continue;
                                    }
                                }
                            }
                        }

                        cur_scores[pi] = cand.value;
                        cur_picks.push((s_idx, cand.clone()));
                        let next_clue = if cat == Category::Clue {
                            cand.clue_score
                        } else {
                            cur_clue
                        };
                        dfs(
                            step + 1,
                            new_used,
                            new_fill,
                            assist_left - p,
                            next_clue,
                            step_groups,
                            spec_cands,
                            step_ub,
                            step_symmetric,
                            priority,
                            objective,
                            weights,
                            clue_speed_tol,
                            strong_snipe,
                            clue_score_ub,
                            n_ops,
                            center,
                            cur_picks,
                            cur_scores,
                            best,
                            nodes,
                            max_nodes,
                            complete,
                        );
                        cur_picks.pop();
                        cur_scores[pi] = 0.0;
                    }
                }
            } else {
                // Exact disjoint joint search over 2 rooms of the same category (mfg1 + mfg2)
                let s1 = idxs[0];
                let s2 = idxs[1];
                let use_symmetry = step_symmetric[step];
                let mut pairs: Vec<(f64, usize, usize, u32, &RoomCandidate, &RoomCandidate)> =
                    Vec::new();
                let mut best_sum_seen = -1.0f64;
                for p1 in 0..=assist_left {
                    for p2 in 0..=(assist_left - p1) {
                        let list1 = &spec_cands[s1][p1];
                        let list2 = &spec_cands[s2][p2];
                        if list1.is_empty() || list2.is_empty() {
                            continue;
                        }
                        let max2 = list2[0].value;
                        for (i1, c1) in list1.iter().enumerate() {
                            // Upper-bound break (keep margin so Pareto non-dominated lower-mask pairs survive)
                            if best_sum_seen > 0.0 && c1.value + max2 < best_sum_seen - 12.0 {
                                break;
                            }
                            if (used & c1.used) != 0 {
                                continue;
                            }
                            let u1 = used | c1.used;
                            let start2 = if use_symmetry && p1 == p2 { i1 } else { 0 };
                            for c2 in &list2[start2..] {
                                let sum = c1.value + c2.value;
                                if best_sum_seen > 0.0 && sum < best_sum_seen - 12.0 {
                                    break;
                                }
                                if (u1 & c2.used) != 0 {
                                    continue;
                                }
                                let u2 = u1 | c2.used;
                                let f2 = fillers_used
                                    + c1.fill_a as u32
                                    + c1.fill_b as u32
                                    + c2.fill_a as u32
                                    + c2.fill_b as u32;
                                if u2.count_ones() + f2 > n_ops {
                                    continue;
                                }
                                if sum > best_sum_seen {
                                    best_sum_seen = sum;
                                }
                                pairs.push((sum, p1, p2, f2, c1, c2));
                            }
                        }
                    }
                }
                pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
                // Keep Pareto non-dominated pairs over combined mask + assist + fillers
                let mut kept_pairs = Vec::new();
                for item in pairs {
                    let comb_mask = item.4.used | item.5.used;
                    let comb_pts = item.1 + item.2;
                    let comb_fill = item.3;
                    if kept_pairs.iter().any(
                        |k: &(f64, usize, usize, u32, &RoomCandidate, &RoomCandidate)| {
                            let km = k.4.used | k.5.used;
                            (km & comb_mask) == km
                                && (k.1 + k.2) <= comb_pts
                                && k.3 <= comb_fill
                                && k.0 >= item.0 - 1e-5
                        },
                    ) {
                        continue;
                    }
                    kept_pairs.push(item);
                    if kept_pairs.len() >= 80 {
                        break;
                    }
                }

                for (sum_val, p1, p2, f2, c1, c2) in kept_pairs {
                    if let Some(inc) = best.as_ref() {
                        if objective == ObjectiveMode::Lexicographic {
                            let pref_ord = compare_lex_prefix(
                                step,
                                step_groups,
                                priority,
                                cur_scores,
                                cur_clue,
                                &inc.cat_scores,
                                inc.clue_score,
                                clue_speed_tol,
                                strong_snipe,
                            );
                            if pref_ord == std::cmp::Ordering::Equal
                                && compare_lex_category(
                                    cat,
                                    sum_val,
                                    cur_clue,
                                    inc.cat_scores[pi],
                                    inc.clue_score,
                                    clue_speed_tol,
                                    strong_snipe,
                                ) == std::cmp::Ordering::Less
                            {
                                continue;
                            }
                        }
                    }
                    let u2 = used | c1.used | c2.used;
                    cur_scores[pi] = sum_val;
                    cur_picks.push((s1, c1.clone()));
                    cur_picks.push((s2, c2.clone()));
                    dfs(
                        step + 1,
                        u2,
                        f2,
                        assist_left - p1 - p2,
                        cur_clue,
                        step_groups,
                        spec_cands,
                        step_ub,
                        step_symmetric,
                        priority,
                        objective,
                        weights,
                        clue_speed_tol,
                        strong_snipe,
                        clue_score_ub,
                        n_ops,
                        center,
                        cur_picks,
                        cur_scores,
                        best,
                        nodes,
                        max_nodes,
                        complete,
                    );
                    cur_picks.pop();
                    cur_picks.pop();
                    cur_scores[pi] = 0.0;
                }
            }
        }

        let center_fillers = center_slots_total.saturating_sub(center.used.count_ones());
        dfs(
            0,
            center.used,
            center_fillers.min(n_ops.saturating_sub(center.used.count_ones())),
            max_assist,
            0.0,
            &step_groups,
            &spec_cands,
            &step_ub,
            &step_symmetric,
            &priority,
            input.objective,
            &input.weights,
            eff_clue_tol,
            strong_snipe,
            clue_score_ub,
            n_ops,
            &center,
            &mut cur_picks,
            &mut cur_scores,
            &mut best,
            &mut nodes_visited,
            max_nodes,
            &mut search_complete,
        );
    }

    let Some(sol) = best else {
        return error_output("未能找到可行排班方案，请检查干员数量或锁定约束");
    };

    finalize_solution(
        &input.operators,
        &specs,
        input.levels,
        input.grow,
        &input.clue_policy,
        sol,
        nodes_visited,
        centers_evaluated,
        search_complete,
    )
}

#[allow(clippy::too_many_arguments)]
fn finalize_solution(
    ops: &[OperatorInput],
    specs: &[RoomSpec],
    levels: FacilityLevels,
    grow: GrowAllocation,
    clue_policy: &CluePolicy,
    sol: BestSolution,
    nodes_visited: u64,
    centers_evaluated: u32,
    search_complete: bool,
) -> SolveOutput {
    // 1. Collect all explicitly assigned operators
    let mut used = sol.center.used;
    let mut pick_map: FxHashMap<usize, (u64, u64, u8, Option<AssistPlanInternal>)> =
        FxHashMap::default();
    for (s_idx, cand) in &sol.picks {
        used |= cand.used;
        pick_map.insert(
            *s_idx,
            (cand.rel_a, cand.rel_b, cand.h, cand.assist_plan.clone()),
        );
    }

    let mut unused: Vec<usize> = (0..ops.len())
        .filter(|&i| (used & (1u64 << i)) == 0)
        .collect();

    let clue_weights = match clue_policy.mode {
        ClueBalanceMode::Balanced16 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        ClueBalanceMode::Balanced17 => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        ClueBalanceMode::Custom => clue_policy.weights,
    };

    // 2. Smart fill Reception Room FIRST: prefer Clue 1..6 (distinct!) > whiteboard > Clue 7 (avoid!)
    if let Some((g_idx, g_spec)) = specs
        .iter()
        .enumerate()
        .find(|(_, s)| s.kind == RoomKind::Guest)
    {
        if let Some((crew_a, crew_b, _, _)) = pick_map.get_mut(&g_idx) {
            let slots = g_spec.slots as u32;
            let mut already_clues = [false; 7];
            for mask in [*crew_a, *crew_b] {
                let mut m = mask;
                while m != 0 {
                    let i = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let c = ops[i].clue_index;
                    if (1..=7).contains(&c) {
                        already_clues[(c - 1) as usize] = true;
                    }
                }
            }
            let pick_best_guest_filler =
                |pool: &mut Vec<usize>, covered: &mut [bool; 7]| -> Option<usize> {
                    if pool.is_empty() {
                        return None;
                    }
                    let mut best_pos = 0;
                    let mut best_rank = f64::NEG_INFINITY;
                    for (pos, &op_idx) in pool.iter().enumerate() {
                        let op = &ops[op_idx];
                        let rank = if (1..=7).contains(&op.clue_index) && op.clue_tier > 0 {
                            let c = (op.clue_index - 1) as usize;
                            if clue_policy.snipe_clues.contains(&op.clue_index) {
                                if !covered[c] {
                                    100.0 + (op.clue_tier as f64)
                                } else {
                                    15.0 + (op.clue_tier as f64) * 0.1
                                }
                            } else {
                                let w = clue_weights[c];
                                if w <= EPS {
                                    -100.0
                                } else if !covered[c] {
                                    10.0 * w + (op.clue_tier as f64)
                                } else {
                                    2.0 * w + (op.clue_tier as f64) * 0.1
                                }
                            }
                        } else {
                            0.0
                        };
                        if rank > best_rank {
                            best_rank = rank;
                            best_pos = pos;
                        }
                    }
                    let chosen = pool.remove(best_pos);
                    let c = ops[chosen].clue_index;
                    if (1..=7).contains(&c) {
                        covered[(c - 1) as usize] = true;
                    }
                    Some(chosen)
                };

            while crew_a.count_ones() < slots {
                let Some(idx) = pick_best_guest_filler(&mut unused, &mut already_clues) else {
                    break;
                };
                *crew_a |= 1u64 << idx;
            }
            while crew_b.count_ones() < slots {
                let Some(idx) = pick_best_guest_filler(&mut unused, &mut already_clues) else {
                    break;
                };
                *crew_b |= 1u64 << idx;
            }
        }
    }

    // 3. Fill remaining Mfg / Grow slots
    for (s_idx, spec) in specs.iter().enumerate() {
        if spec.kind == RoomKind::Guest {
            continue;
        }
        if let Some((crew_a, crew_b, _, _)) = pick_map.get_mut(&s_idx) {
            let slots = spec.slots as u32;
            while crew_a.count_ones() < slots {
                let Some(idx) = unused.pop() else { break };
                *crew_a |= 1u64 << idx;
            }
            while crew_b.count_ones() < slots {
                let Some(idx) = unused.pop() else { break };
                *crew_b |= 1u64 << idx;
            }
        }
    }

    // 4. Fill remaining Control Center slots (cosmetic / full staffing)
    let mut center_a = sol.center.rec_a;
    let mut center_b = sol.center.rec_b;
    let c_slots = levels.center.min(3) as u32;
    while center_a.count_ones() < c_slots {
        let Some(idx) = unused.pop() else { break };
        center_a |= 1u64 << idx;
    }
    while center_b.count_ones() < c_slots {
        let Some(idx) = unused.pop() else { break };
        center_b |= 1u64 << idx;
    }

    // 5. Re-build concrete AssistPlans mapped to the FINAL full crews & independently verify!
    let mut room_results = Vec::with_capacity(specs.len());
    let mut clue_dist: Option<ClueDistribution> = None;

    for (s_idx, spec) in specs.iter().enumerate() {
        let (crew_a, crew_b, h, old_ap) = pick_map.get(&s_idx).cloned().unwrap_or((0, 0, 12, None));
        let concrete_ap = old_ap.and_then(|ap| {
            let target_crew = if ap.on_shift_a { crew_a } else { crew_b };
            build_assist_plan(target_crew, ap.points, ap.on_shift_a)
        });
        let (rr, maybe_clue) = build_verified_room_result(
            ops,
            spec,
            crew_a,
            crew_b,
            h,
            &sol.center.timeline,
            concrete_ap.as_ref(),
            clue_policy,
        );
        if maybe_clue.is_some() {
            clue_dist = maybe_clue;
        }
        room_results.push(rr);
    }

    let c_idx_a = mask_to_indices(center_a);
    let c_idx_b = mask_to_indices(center_b);
    let center_curves = trace_center_mood_curves(
        ops,
        &c_idx_a,
        &c_idx_b,
        sol.center.h_center,
        &sol.center.timeline,
    );
    let center_result = CenterResult {
        hour: sol.center.h_center,
        a: mask_to_names(ops, center_a),
        b: mask_to_names(ops, center_b),
        recovery_a: (sol.center.u_a * 10000.0).round() / 10000.0,
        recovery_b: (sol.center.u_b * 10000.0).round() / 10000.0,
        timeline: sol.center.timeline.segs.clone(),
        mood_curves: center_curves,
    };

    let (verified, verification_notes) = verify_concrete_output(&center_result, &room_results);
    let production = build_production_summary(&room_results, levels, grow);

    SolveOutput {
        ok: true,
        error: None,
        nodes_visited,
        centers_evaluated,
        search_complete,
        verified,
        verification_notes,
        center: Some(center_result),
        rooms: room_results,
        clue_distribution: clue_dist,
        production,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_verified_room_result(
    ops: &[OperatorInput],
    spec: &RoomSpec,
    crew_a: u64,
    crew_b: u64,
    h: u8,
    timeline: &Timeline,
    assist: Option<&AssistPlanInternal>,
    clue_policy: &CluePolicy,
) -> (RoomResult, Option<ClueDistribution>) {
    let sim: SimOutcome = simulate_facility(ops, spec, crew_a, crew_b, h, timeline, assist);
    let st_a = crew_stats_mask(ops, crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, crew_b, 0, spec);
    let base_rate = spec.total_weight().max(EPS);
    let bonus_a = if st_a.count > 0 {
        st_a.unit / base_rate - 1.0
    } else {
        0.0
    };
    let bonus_b = if st_b.count > 0 {
        st_b.unit / base_rate - 1.0
    } else {
        0.0
    };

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
    let (_, stable_a) = shift_work_upper_bound(
        st_a.drain,
        h as f64,
        timeline.recovery_a_rest(h as usize),
        assist_a_avg,
    );
    let (_, stable_b) = shift_work_upper_bound(
        st_b.drain,
        (24 - h) as f64,
        timeline.recovery_b_rest(h as usize),
        assist_b_avg,
    );

    let mood_curves =
        trace_facility_mood_curves(ops, spec, crew_a, crew_b, h, timeline, assist, &sim);

    let kind_names: &[&str] = match spec.kind {
        RoomKind::Guest => &["线索"],
        RoomKind::Mfg1 | RoomKind::Mfg2 => match spec.category {
            Category::OpExp => &["干员经验"],
            _ => &["武器经验"],
        },
        RoomKind::Grow => &["晶植", "菌类", "矿物"],
    };
    let avg_by_kind: Vec<(String, f64)> = (0..spec.num_kinds)
        .filter(|&j| spec.weights[j] > EPS)
        .map(|j| {
            (
                kind_names[j].to_string(),
                (sim.avg_by_kind[j] * 1000.0).round() / 1000.0,
            )
        })
        .collect();

    let clue_dist = if spec.kind == RoomKind::Guest {
        let (cd, _) = evaluate_clue_distribution(
            ops,
            crew_a,
            crew_b,
            h,
            sim.avg,
            spec,
            timeline,
            assist,
            clue_policy,
        );
        Some(cd)
    } else {
        None
    };

    let rr = RoomResult {
        room_key: spec.key.to_string(),
        label: spec.label.to_string(),
        category: spec.category,
        level: spec.level,
        slots: spec.slots,
        hour: h,
        a: mask_to_names(ops, crew_a),
        b: mask_to_names(ops, crew_b),
        bonus_a: (bonus_a * 10000.0).round() / 10000.0,
        bonus_b: (bonus_b * 10000.0).round() / 10000.0,
        drain_a: (st_a.drain * 100000.0).round() / 100000.0,
        drain_b: (st_b.drain * 100000.0).round() / 100000.0,
        stable_a,
        stable_b,
        daily_eq_hours: (sim.avg * 1000.0).round() / 1000.0,
        avg_by_kind,
        converged: sim.converged,
        cycle_len: sim.cycle_len,
        sim_days: sim.sim_days,
        assist: assist.map(|ap| assist_to_result(ops, ap)),
        mood_curves,
    };
    (rr, clue_dist)
}

fn verify_concrete_output(center: &CenterResult, rooms: &[RoomResult]) -> (bool, Vec<String>) {
    let mut notes = Vec::new();
    let mut seen: FxHashSet<&str> = FxHashSet::default();
    let mut ok = true;

    for name in center.a.iter().chain(center.b.iter()) {
        if !seen.insert(name.as_str()) {
            ok = false;
            notes.push(format!("总控中枢存在重复排班干员：{}", name));
        }
    }
    for r in rooms {
        if r.a.len() as u8 > r.slots || r.b.len() as u8 > r.slots {
            ok = false;
            notes.push(format!("{} 排班人数超过工位上限 {}", r.label, r.slots));
        }
        for name in r.a.iter().chain(r.b.iter()) {
            if !seen.insert(name.as_str()) {
                ok = false;
                notes.push(format!("干员「{}」在多个班次重复上岗", name));
            }
        }
        if !r.converged {
            ok = false;
            notes.push(format!("{} 长期模拟未完全收敛", r.label));
        }
    }
    if ok {
        notes.push("全舱室无重复上岗，逐日心情模拟已精确收敛".to_string());
    }
    (ok, notes)
}

/// Evaluate a manually edited schedule (live re-simulation when user tweaks hours or swaps operators).
pub fn evaluate_manual(input: &EvaluateInput) -> SolveOutput {
    let name_to_idx: FxHashMap<&str, usize> = input
        .operators
        .iter()
        .enumerate()
        .map(|(i, o)| (o.name.as_str(), i))
        .collect();

    let Some(center_asgn) = input.assignments.iter().find(|a| a.room_key == "center") else {
        return error_output("缺少总控中枢排班配置");
    };
    if center_asgn.hour < 1 || center_asgn.hour > 23 {
        return error_output("总控中枢换班时刻需在 1–23 之间");
    }

    let names_to_mask = |names: &[String]| -> Result<u64, String> {
        let mut mask = 0u64;
        for name in names {
            let Some(&idx) = name_to_idx.get(name.as_str()) else {
                return Err(format!("干员「{}」不在当前名册中", name));
            };
            mask |= 1u64 << idx;
        }
        Ok(mask)
    };

    let c_mask_a = match names_to_mask(&center_asgn.a) {
        Ok(m) => m,
        Err(e) => return error_output(&e),
    };
    let c_mask_b = match names_to_mask(&center_asgn.b) {
        Ok(m) => m,
        Err(e) => return error_output(&e),
    };

    let sum_rec = |mask: u64| -> f64 {
        let mut s = 0.0;
        let mut m = mask;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            s += input.operators[i].center_recovery;
        }
        s
    };

    let u_a = sum_rec(c_mask_a);
    let u_b = sum_rec(c_mask_b);
    let timeline = Timeline::build(center_asgn.hour, u_a, u_b);

    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let mut room_results = Vec::with_capacity(specs.len());
    let mut clue_dist = None;

    for spec in &specs {
        let asgn = input.assignments.iter().find(|a| a.room_key == spec.key);
        let (crew_a, crew_b, h, ap) = if let Some(a) = asgn {
            let ma = match names_to_mask(&a.a) {
                Ok(m) => m,
                Err(e) => return error_output(&e),
            };
            let mb = match names_to_mask(&a.b) {
                Ok(m) => m,
                Err(e) => return error_output(&e),
            };
            let assist_internal = if input.assist {
                a.assist.as_ref().and_then(|ar| {
                    let on_a = ar.shift == "A";
                    let target = if on_a { ma } else { mb };
                    build_assist_plan(target, ar.points, on_a)
                })
            } else {
                None
            };
            (ma, mb, a.hour.clamp(1, 23), assist_internal)
        } else {
            (0, 0, 12, None)
        };
        let (rr, maybe_clue) = build_verified_room_result(
            &input.operators,
            spec,
            crew_a,
            crew_b,
            h,
            &timeline,
            ap.as_ref(),
            &input.clue_policy,
        );
        if maybe_clue.is_some() {
            clue_dist = maybe_clue;
        }
        room_results.push(rr);
    }

    let c_idx_a = mask_to_indices(c_mask_a);
    let c_idx_b = mask_to_indices(c_mask_b);
    let center_curves = trace_center_mood_curves(
        &input.operators,
        &c_idx_a,
        &c_idx_b,
        center_asgn.hour,
        &timeline,
    );
    let center_result = CenterResult {
        hour: center_asgn.hour,
        a: mask_to_names(&input.operators, c_mask_a),
        b: mask_to_names(&input.operators, c_mask_b),
        recovery_a: (u_a * 10000.0).round() / 10000.0,
        recovery_b: (u_b * 10000.0).round() / 10000.0,
        timeline: timeline.segs.clone(),
        mood_curves: center_curves,
    };

    let (verified, verification_notes) = verify_concrete_output(&center_result, &room_results);
    let production = build_production_summary(&room_results, input.levels, input.grow);

    SolveOutput {
        ok: true,
        error: None,
        nodes_visited: 0,
        centers_evaluated: 1,
        search_complete: true,
        verified,
        verification_notes,
        center: Some(center_result),
        rooms: room_results,
        clue_distribution: clue_dist,
        production,
    }
}

fn error_output(msg: &str) -> SolveOutput {
    SolveOutput::err(msg)
}
