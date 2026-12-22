use rustc_hash::{FxHashMap, FxHashSet};

use super::super::physics::{
    AssistPlanInternal, EPS, RoomKind, RoomSchedule, RoomSpec, SimOutcome, Timeline,
    assist_to_result, build_assist_plan, build_production_summary, build_room_specs,
    crew_stats_mask, evaluate_clue_distribution, resolve_clue_weights, shift_assist_avg_mood,
    shift_work_upper_bound, simulate_facility, trace_center_mood_curves,
    trace_facility_mood_curves,
};
use super::super::types::{
    Category, CenterResult, ClueDistribution, CluePolicy, EvaluateInput, OperatorInput, RoomResult,
    SolveInput, SolveOutput,
};
use super::BestSolution;
use super::search::SearchProgress;

type RoomPickEntry = (u64, u64, u8, Option<AssistPlanInternal>);

fn mask_to_names(ops: &[OperatorInput], mut m: u64) -> Vec<String> {
    let mut out = Vec::new();
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        out.push(ops[idx].name.clone());
    }
    out
}

fn mask_to_indices(mut m: u64) -> Vec<usize> {
    let mut out = Vec::new();
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        out.push(idx);
    }
    out
}

pub(super) fn finalize_solution(
    input: &SolveInput,
    specs: &[RoomSpec],
    sol: BestSolution,
    progress: &SearchProgress,
) -> SolveOutput {
    let ops = &input.operators;

    // 1. Collect all explicitly assigned operators
    let mut used = sol.center.used;
    let mut pick_map: FxHashMap<usize, RoomPickEntry> = FxHashMap::default();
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

    // 2. Smart fill Reception Room FIRST: prefer Clue 1..6 (distinct!) > whiteboard > Clue 7 (avoid!)
    fill_guest_room_slots(ops, specs, &input.clue_policy, &mut pick_map, &mut unused);

    // 3. Fill remaining Mfg / Grow slots
    fill_standard_room_slots(specs, &mut pick_map, &mut unused);

    // 4. Fill remaining Control Center slots (cosmetic / full staffing)
    let (center_a, center_b) = fill_center_slots(
        sol.center.rec_a,
        sol.center.rec_b,
        input.levels.center.min(3) as u32,
        &mut unused,
    );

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
            RoomSchedule {
                crew_a,
                crew_b,
                hour: h,
                assist: concrete_ap.as_ref(),
            },
            &sol.center.timeline,
            &input.clue_policy,
        );
        if maybe_clue.is_some() {
            clue_dist = maybe_clue;
        }
        room_results.push(rr);
    }

    let center_result = build_center_result(ops, center_a, center_b, &sol.center.timeline);
    let (verified, verification_notes) = verify_concrete_output(&center_result, &room_results);
    let production = build_production_summary(&room_results, input.levels, input.grow);

    SolveOutput {
        ok: true,
        error: None,
        nodes_visited: progress.nodes_visited,
        centers_evaluated: progress.centers_evaluated,
        search_complete: progress.search_complete,
        verified,
        verification_notes,
        center: Some(center_result),
        rooms: room_results,
        clue_distribution: clue_dist,
        production,
    }
}

fn fill_guest_room_slots(
    ops: &[OperatorInput],
    specs: &[RoomSpec],
    clue_policy: &CluePolicy,
    pick_map: &mut FxHashMap<usize, RoomPickEntry>,
    unused: &mut Vec<usize>,
) {
    let Some((g_idx, g_spec)) = specs
        .iter()
        .enumerate()
        .find(|(_, s)| s.kind == RoomKind::Guest)
    else {
        return;
    };
    let Some((crew_a, crew_b, _, _)) = pick_map.get_mut(&g_idx) else {
        return;
    };

    let clue_weights = resolve_clue_weights(clue_policy);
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

    let pick_best = |pool: &mut Vec<usize>, covered: &mut [bool; 7]| -> Option<usize> {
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
        let Some(idx) = pick_best(unused, &mut already_clues) else {
            break;
        };
        *crew_a |= 1u64 << idx;
    }
    while crew_b.count_ones() < slots {
        let Some(idx) = pick_best(unused, &mut already_clues) else {
            break;
        };
        *crew_b |= 1u64 << idx;
    }
}

fn fill_standard_room_slots(
    specs: &[RoomSpec],
    pick_map: &mut FxHashMap<usize, RoomPickEntry>,
    unused: &mut Vec<usize>,
) {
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
}

fn fill_center_slots(
    mut center_a: u64,
    mut center_b: u64,
    c_slots: u32,
    unused: &mut Vec<usize>,
) -> (u64, u64) {
    while center_a.count_ones() < c_slots {
        let Some(idx) = unused.pop() else { break };
        center_a |= 1u64 << idx;
    }
    while center_b.count_ones() < c_slots {
        let Some(idx) = unused.pop() else { break };
        center_b |= 1u64 << idx;
    }
    (center_a, center_b)
}

fn build_center_result(
    ops: &[OperatorInput],
    center_a: u64,
    center_b: u64,
    timeline: &Timeline,
) -> CenterResult {
    let c_idx_a = mask_to_indices(center_a);
    let c_idx_b = mask_to_indices(center_b);
    let mood_curves =
        trace_center_mood_curves(ops, &c_idx_a, &c_idx_b, timeline.h_center, timeline);
    CenterResult {
        hour: timeline.h_center,
        a: mask_to_names(ops, center_a),
        b: mask_to_names(ops, center_b),
        recovery_a: (timeline.u_a * 10000.0).round() / 10000.0,
        recovery_b: (timeline.u_b * 10000.0).round() / 10000.0,
        timeline: timeline.segs.clone(),
        mood_curves,
    }
}

fn build_verified_room_result(
    ops: &[OperatorInput],
    spec: &RoomSpec,
    schedule: RoomSchedule<'_>,
    timeline: &Timeline,
    clue_policy: &CluePolicy,
) -> (RoomResult, Option<ClueDistribution>) {
    let sim: SimOutcome = simulate_facility(ops, spec, schedule, timeline);
    let st_a = crew_stats_mask(ops, schedule.crew_a, 0, spec);
    let st_b = crew_stats_mask(ops, schedule.crew_b, 0, spec);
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

    let assist_a_avg = shift_assist_avg_mood(schedule.assist, true, st_a.count);
    let assist_b_avg = shift_assist_avg_mood(schedule.assist, false, st_b.count);
    let (_, stable_a) = shift_work_upper_bound(
        st_a.drain,
        schedule.hour as f64,
        timeline.recovery_a_rest(schedule.hour as usize),
        assist_a_avg,
    );
    let (_, stable_b) = shift_work_upper_bound(
        st_b.drain,
        (24 - schedule.hour) as f64,
        timeline.recovery_b_rest(schedule.hour as usize),
        assist_b_avg,
    );

    let mood_curves = trace_facility_mood_curves(ops, spec, schedule, timeline, &sim);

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
        let (cd, _) =
            evaluate_clue_distribution(ops, spec, schedule, sim.avg, timeline, clue_policy);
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
        hour: schedule.hour,
        a: mask_to_names(ops, schedule.crew_a),
        b: mask_to_names(ops, schedule.crew_b),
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
        assist: schedule.assist.map(|ap| assist_to_result(ops, ap)),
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
    if input.operators.len() > 64 {
        return SolveOutput::err("干员数量超过求解器上限 64");
    }

    let name_to_idx: FxHashMap<&str, usize> = input
        .operators
        .iter()
        .enumerate()
        .map(|(i, o)| (o.name.as_str(), i))
        .collect();

    let Some(center_asgn) = input.assignments.iter().find(|a| a.room_key == "center") else {
        return SolveOutput::err("缺少总控中枢排班配置");
    };
    if !(1..=23).contains(&center_asgn.hour) {
        return SolveOutput::err("总控中枢换班时刻需在 1–23 之间");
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
        Err(e) => return SolveOutput::err(e),
    };
    let c_mask_b = match names_to_mask(&center_asgn.b) {
        Ok(m) => m,
        Err(e) => return SolveOutput::err(e),
    };

    let sum_rec = |mut m: u64| -> f64 {
        let mut s = 0.0;
        while m != 0 {
            let i = m.trailing_zeros() as usize;
            m &= m - 1;
            s += input.operators[i].center_recovery;
        }
        s
    };

    let timeline = Timeline::build(center_asgn.hour, sum_rec(c_mask_a), sum_rec(c_mask_b));
    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let mut room_results = Vec::with_capacity(specs.len());
    let mut clue_dist = None;

    for spec in &specs {
        let asgn = input.assignments.iter().find(|a| a.room_key == spec.key);
        let (crew_a, crew_b, h, ap) = if let Some(a) = asgn {
            let ma = match names_to_mask(&a.a) {
                Ok(m) => m,
                Err(e) => return SolveOutput::err(e),
            };
            let mb = match names_to_mask(&a.b) {
                Ok(m) => m,
                Err(e) => return SolveOutput::err(e),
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
            RoomSchedule {
                crew_a,
                crew_b,
                hour: h,
                assist: ap.as_ref(),
            },
            &timeline,
            &input.clue_policy,
        );
        if maybe_clue.is_some() {
            clue_dist = maybe_clue;
        }
        room_results.push(rr);
    }

    let center_result = build_center_result(&input.operators, c_mask_a, c_mask_b, &timeline);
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
