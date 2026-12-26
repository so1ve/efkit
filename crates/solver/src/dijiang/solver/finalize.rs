use rustc_hash::{FxHashMap, FxHashSet};

use super::super::catalog::DIJIANG_CATALOG;
use super::super::physics::{
    AssistPlanInternal, EPS, RoomKind, RoomSchedule, RoomSpec, SimOutcome, Timeline,
    assist_to_result, build_assist_plan, build_production_summary, build_room_specs,
    crew_stats_mask, evaluate_clue_distribution, resolve_clue_weights, shift_assist_avg_mood,
    shift_work_upper_bound, simulate_facility, trace_center_mood_curves,
    trace_facility_mood_curves,
};
use super::super::types::{
    Category, CenterResult, ClueDistribution, CluePolicy, DijiangError, DijiangErrorCode,
    DijiangGoalKey, DijiangNote, DijiangNoteCode, EvaluateInput, ResolvedOperator, RoomKey,
    RoomResult, SolveInput, SolveOutput,
};
use super::search::SearchProgress;
use super::{BestSolution, build_op_index_map, lookup_op_idx, validate_facilities};

struct RoomPickEntry {
    crew_a: u64,
    crew_b: u64,
    planned_fill_a: u8,
    planned_fill_b: u8,
    hour: u8,
    assist_plan: Option<AssistPlanInternal>,
}

fn mask_to_ids(ops: &[ResolvedOperator], mut m: u64) -> Vec<String> {
    let mut out = Vec::new();
    while m != 0 {
        let idx = m.trailing_zeros() as usize;
        m &= m - 1;
        out.push(ops[idx].id.clone());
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

fn sum_center_recovery(ops: &[ResolvedOperator], mut mask: u64) -> f64 {
    let mut sum = 0.0;
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        sum += ops[i].center_recovery;
    }
    sum
}

pub(super) fn finalize_solution(
    ops: &[ResolvedOperator],
    input: &SolveInput,
    specs: &[RoomSpec],
    sol: BestSolution,
    progress: &SearchProgress,
) -> SolveOutput {
    let mut used = sol.center.used;
    let mut pick_map: FxHashMap<usize, RoomPickEntry> = FxHashMap::default();
    for (s_idx, cand) in &sol.picks {
        used |= cand.used;
        pick_map.insert(
            *s_idx,
            RoomPickEntry {
                crew_a: cand.rel_a,
                crew_b: cand.rel_b,
                planned_fill_a: cand.fill_a,
                planned_fill_b: cand.fill_b,
                hour: cand.h,
                assist_plan: cand.assist_plan.clone(),
            },
        );
    }

    let mut unused: Vec<usize> = (0..ops.len())
        .filter(|&i| (used & (1u64 << i)) == 0)
        .collect();

    // Pass 1: honor exact DFS-planned per-shift filler counts so small rosters preserve A/B balance across rooms.
    fill_guest_room_slots(
        ops,
        specs,
        &input.clue_policy,
        &mut pick_map,
        &mut unused,
        true,
    );
    fill_standard_room_slots(ops, specs, &mut pick_map, &mut unused, true);

    // Pass 2: if idle operators remain, top up any open production slots, then fill control center.
    fill_guest_room_slots(
        ops,
        specs,
        &input.clue_policy,
        &mut pick_map,
        &mut unused,
        false,
    );
    fill_standard_room_slots(ops, specs, &mut pick_map, &mut unused, false);
    let center_slots = input.levels.center.min(3);
    let (center_a, center_b) = fill_center_slots(
        ops,
        sol.center.rec_a,
        sol.center.rec_b,
        u32::from(center_slots),
        &mut unused,
    );

    // Rebuild Timeline from final center slots whenever recovery changed so solve and evaluate_manual match 100%.
    let final_u_a = sum_center_recovery(ops, center_a);
    let final_u_b = sum_center_recovery(ops, center_b);
    let final_timeline = if (final_u_a - sol.center.timeline.u_a).abs() > EPS
        || (final_u_b - sol.center.timeline.u_b).abs() > EPS
    {
        Timeline::build(sol.center.h_center, final_u_a, final_u_b)
    } else {
        sol.center.timeline
    };

    let mut room_results = Vec::with_capacity(specs.len());
    let mut clue_dist: Option<ClueDistribution> = None;

    for (s_idx, spec) in specs.iter().enumerate() {
        let (crew_a, crew_b, h, old_ap) = match pick_map.get(&s_idx) {
            Some(entry) => (
                entry.crew_a,
                entry.crew_b,
                entry.hour,
                entry.assist_plan.clone(),
            ),
            None => (0, 0, 12, None),
        };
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
            &final_timeline,
            &input.clue_policy,
        );
        if maybe_clue.is_some() {
            clue_dist = maybe_clue;
        }
        room_results.push(rr);
    }

    let center_result = build_center_result(ops, center_a, center_b, &final_timeline);
    let (verified, verification_notes) =
        verify_concrete_output(&center_result, &room_results, center_slots);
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
    ops: &[ResolvedOperator],
    specs: &[RoomSpec],
    clue_policy: &CluePolicy,
    pick_map: &mut FxHashMap<usize, RoomPickEntry>,
    unused: &mut Vec<usize>,
    planned_only: bool,
) {
    let Some((g_idx, g_spec)) = specs
        .iter()
        .enumerate()
        .find(|(_, s)| s.kind == RoomKind::Guest)
    else {
        return;
    };
    let Some(entry) = pick_map.get_mut(&g_idx) else {
        return;
    };

    let clue_weights = resolve_clue_weights(clue_policy);
    let slots = u32::from(g_spec.slots);
    let mut already_clues = [false; 7];
    for mask in [entry.crew_a, entry.crew_b] {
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

    if planned_only {
        let target_a = (entry.crew_a.count_ones() + u32::from(entry.planned_fill_a)).min(slots);
        let target_b = (entry.crew_b.count_ones() + u32::from(entry.planned_fill_b)).min(slots);
        while entry.crew_a.count_ones() < target_a {
            let Some(idx) = pick_best(unused, &mut already_clues) else {
                break;
            };
            entry.crew_a |= 1u64 << idx;
        }
        while entry.crew_b.count_ones() < target_b {
            let Some(idx) = pick_best(unused, &mut already_clues) else {
                break;
            };
            entry.crew_b |= 1u64 << idx;
        }
    } else {
        while entry.crew_a.count_ones() < slots {
            let Some(idx) = pick_best(unused, &mut already_clues) else {
                break;
            };
            entry.crew_a |= 1u64 << idx;
        }
        while entry.crew_b.count_ones() < slots {
            let Some(idx) = pick_best(unused, &mut already_clues) else {
                break;
            };
            entry.crew_b |= 1u64 << idx;
        }
    }
}

fn pop_highest_center_recovery(ops: &[ResolvedOperator], unused: &mut Vec<usize>) -> Option<usize> {
    if unused.is_empty() {
        return None;
    }
    // Prefer using center-recovery idle ops in standard rooms so zero-recovery fillers remain available for center.
    let mut best_pos = unused.len() - 1;
    let mut best_rec = ops[unused[best_pos]].center_recovery;
    for (pos, &idx) in unused.iter().enumerate() {
        let rec = ops[idx].center_recovery;
        if rec > best_rec + EPS {
            best_rec = rec;
            best_pos = pos;
        }
    }
    Some(unused.remove(best_pos))
}

fn fill_standard_room_slots(
    ops: &[ResolvedOperator],
    specs: &[RoomSpec],
    pick_map: &mut FxHashMap<usize, RoomPickEntry>,
    unused: &mut Vec<usize>,
    planned_only: bool,
) {
    for (s_idx, spec) in specs.iter().enumerate() {
        if spec.kind == RoomKind::Guest {
            continue;
        }
        if let Some(entry) = pick_map.get_mut(&s_idx) {
            let slots = u32::from(spec.slots);
            let (target_a, target_b) = if planned_only {
                (
                    (entry.crew_a.count_ones() + u32::from(entry.planned_fill_a)).min(slots),
                    (entry.crew_b.count_ones() + u32::from(entry.planned_fill_b)).min(slots),
                )
            } else {
                (slots, slots)
            };
            while entry.crew_a.count_ones() < target_a {
                let Some(idx) = pop_highest_center_recovery(ops, unused) else {
                    break;
                };
                entry.crew_a |= 1u64 << idx;
            }
            while entry.crew_b.count_ones() < target_b {
                let Some(idx) = pop_highest_center_recovery(ops, unused) else {
                    break;
                };
                entry.crew_b |= 1u64 << idx;
            }
        }
    }
}

fn pop_lowest_center_recovery(ops: &[ResolvedOperator], unused: &mut Vec<usize>) -> Option<usize> {
    if unused.is_empty() {
        return None;
    }
    // Prefer zero center_recovery fillers so filling empty center slots does not alter solved recovery when avoidable.
    let mut best_pos = unused.len() - 1;
    let mut best_rec = ops[unused[best_pos]].center_recovery;
    for (pos, &idx) in unused.iter().enumerate() {
        let rec = ops[idx].center_recovery;
        if rec < best_rec - EPS {
            best_rec = rec;
            best_pos = pos;
            if best_rec <= EPS {
                break;
            }
        }
    }
    Some(unused.remove(best_pos))
}

fn fill_center_slots(
    ops: &[ResolvedOperator],
    mut center_a: u64,
    mut center_b: u64,
    c_slots: u32,
    unused: &mut Vec<usize>,
) -> (u64, u64) {
    while center_a.count_ones() < c_slots {
        let Some(idx) = pop_lowest_center_recovery(ops, unused) else {
            break;
        };
        center_a |= 1u64 << idx;
    }
    while center_b.count_ones() < c_slots {
        let Some(idx) = pop_lowest_center_recovery(ops, unused) else {
            break;
        };
        center_b |= 1u64 << idx;
    }
    (center_a, center_b)
}

fn build_center_result(
    ops: &[ResolvedOperator],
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
        a: mask_to_ids(ops, center_a),
        b: mask_to_ids(ops, center_b),
        recovery_a: (timeline.u_a * 10000.0).round() / 10000.0,
        recovery_b: (timeline.u_b * 10000.0).round() / 10000.0,
        timeline: timeline.segs.clone(),
        mood_curves,
    }
}

fn build_verified_room_result(
    ops: &[ResolvedOperator],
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

    let goal_keys: &[DijiangGoalKey] = match spec.kind {
        RoomKind::Guest => &[DijiangGoalKey::Clue],
        RoomKind::Mfg1 | RoomKind::Mfg2 => match spec.category {
            Category::OpExp => &[DijiangGoalKey::OpExp],
            _ => &[DijiangGoalKey::WpExp],
        },
        RoomKind::Grow => &[
            DijiangGoalKey::Crystal,
            DijiangGoalKey::Fungus,
            DijiangGoalKey::Mineral,
        ],
    };
    let avg_by_kind: Vec<(DijiangGoalKey, f64)> = (0..spec.num_kinds)
        .filter(|&j| spec.weights[j] > EPS)
        .map(|j| (goal_keys[j], (sim.avg_by_kind[j] * 1000.0).round() / 1000.0))
        .collect();

    let clue_dist = if spec.kind == RoomKind::Guest {
        let (cd, _) = evaluate_clue_distribution(
            ops,
            schedule.crew_a,
            schedule.crew_b,
            sim.avg_shift_a,
            sim.avg_shift_b,
            clue_policy,
        );
        Some(cd)
    } else {
        None
    };

    let rr = RoomResult {
        room_key: spec.key,
        category: spec.category,
        level: spec.level,
        slots: spec.slots,
        hour: schedule.hour,
        a: mask_to_ids(ops, schedule.crew_a),
        b: mask_to_ids(ops, schedule.crew_b),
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

fn verify_concrete_output(
    center: &CenterResult,
    rooms: &[RoomResult],
    center_slots: u8,
) -> (bool, Vec<DijiangNote>) {
    let mut notes = Vec::new();
    let mut seen: FxHashSet<&str> = FxHashSet::default();
    let mut ok = true;

    if center.a.len() as u8 > center_slots || center.b.len() as u8 > center_slots {
        ok = false;
        notes.push(DijiangNote {
            code: DijiangNoteCode::RoomExceedsSlots,
            room: Some(RoomKey::ControlCenter),
            operator_id: None,
            limit: Some(u32::from(center_slots)),
        });
    }
    for op_id in center.a.iter().chain(center.b.iter()) {
        if !seen.insert(op_id.as_str()) {
            ok = false;
            notes.push(DijiangNote {
                code: DijiangNoteCode::DuplicateOperatorInCenter,
                room: Some(RoomKey::ControlCenter),
                operator_id: Some(op_id.clone()),
                limit: None,
            });
        }
    }
    for r in rooms {
        if r.a.len() as u8 > r.slots || r.b.len() as u8 > r.slots {
            ok = false;
            notes.push(DijiangNote {
                code: DijiangNoteCode::RoomExceedsSlots,
                room: Some(r.room_key),
                operator_id: None,
                limit: Some(u32::from(r.slots)),
            });
        }
        for op_id in r.a.iter().chain(r.b.iter()) {
            if !seen.insert(op_id.as_str()) {
                ok = false;
                notes.push(DijiangNote {
                    code: DijiangNoteCode::DuplicateOperatorAcrossShifts,
                    room: Some(r.room_key),
                    operator_id: Some(op_id.clone()),
                    limit: None,
                });
            }
        }
        if !r.converged {
            ok = false;
            notes.push(DijiangNote {
                code: DijiangNoteCode::RoomNotConverged,
                room: Some(r.room_key),
                operator_id: None,
                limit: None,
            });
        }
    }
    if ok {
        notes.push(DijiangNote {
            code: DijiangNoteCode::VerifiedClean,
            room: None,
            operator_id: None,
            limit: None,
        });
    }
    (ok, notes)
}

/// Evaluate a manually edited schedule (live re-simulation when user tweaks hours or swaps operators).
pub fn evaluate_manual(input: &EvaluateInput) -> SolveOutput {
    let ops = DIJIANG_CATALOG.resolve_roster(&input.operators);
    if ops.len() > 64 {
        return SolveOutput::err(DijiangError::with_limit(
            DijiangErrorCode::TooManyOperators,
            64,
        ));
    }
    if let Err(err) = validate_facilities(input.levels, input.grow) {
        return SolveOutput::err(err);
    }

    let mut seen_rooms = FxHashSet::default();
    for asgn in &input.assignments {
        if !seen_rooms.insert(asgn.room_key) {
            return SolveOutput::err(DijiangError {
                room: Some(asgn.room_key),
                detail: Some("duplicate room assignment".to_string()),
                ..DijiangError::simple(DijiangErrorCode::InvalidInput)
            });
        }
    }

    let id_to_idx = build_op_index_map(&ops);

    let Some(center_asgn) = input
        .assignments
        .iter()
        .find(|a| a.room_key == RoomKey::ControlCenter)
    else {
        return SolveOutput::err(DijiangError::simple(
            DijiangErrorCode::MissingCenterAssignment,
        ));
    };
    if !(1..=23).contains(&center_asgn.hour) {
        return SolveOutput::err(DijiangError {
            room: Some(RoomKey::ControlCenter),
            value: Some(u32::from(center_asgn.hour)),
            ..DijiangError::simple(DijiangErrorCode::InvalidCenterHour)
        });
    }

    let center_slots = input.levels.center.min(3);
    if center_asgn.a.len() > usize::from(center_slots)
        || center_asgn.b.len() > usize::from(center_slots)
        || center_asgn.a.len() + center_asgn.b.len() > 6
    {
        return SolveOutput::err(DijiangError {
            room: Some(RoomKey::ControlCenter),
            value: Some(center_asgn.a.len().max(center_asgn.b.len()) as u32),
            limit: Some(u32::from(center_slots)),
            ..DijiangError::simple(DijiangErrorCode::LockExceedsSlots)
        });
    }

    let mut global_mask = 0u64;
    let mut ids_to_mask = |room: RoomKey, ids: &[String]| -> Result<u64, DijiangError> {
        let mut mask = 0u64;
        for raw_id in ids {
            let Some(idx) = lookup_op_idx(&id_to_idx, raw_id) else {
                return Err(DijiangError {
                    room: Some(room),
                    operator_id: Some(raw_id.clone()),
                    ..DijiangError::simple(DijiangErrorCode::UnknownRosterOperator)
                });
            };
            let bit = 1u64 << idx;
            if (mask & bit) != 0 || (global_mask & bit) != 0 {
                return Err(DijiangError {
                    room: Some(room),
                    operator_id: Some(ops[idx].id.clone()),
                    ..DijiangError::simple(DijiangErrorCode::DuplicateLockedOperator)
                });
            }
            mask |= bit;
            global_mask |= bit;
        }
        Ok(mask)
    };

    let c_mask_a = match ids_to_mask(RoomKey::ControlCenter, &center_asgn.a) {
        Ok(m) => m,
        Err(e) => return SolveOutput::err(e),
    };
    let c_mask_b = match ids_to_mask(RoomKey::ControlCenter, &center_asgn.b) {
        Ok(m) => m,
        Err(e) => return SolveOutput::err(e),
    };

    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let mut parsed_rooms: Vec<(u64, u64, u8, Option<AssistPlanInternal>)> =
        Vec::with_capacity(specs.len());

    // Validate all room assignments and slot capacities BEFORE simulating.
    for spec in &specs {
        let asgn = input.assignments.iter().find(|a| a.room_key == spec.key);
        let parsed = if let Some(a) = asgn {
            if !(1..=23).contains(&a.hour) {
                return SolveOutput::err(DijiangError {
                    room: Some(spec.key),
                    value: Some(u32::from(a.hour)),
                    ..DijiangError::simple(DijiangErrorCode::InvalidLockHour)
                });
            }
            let max_slots = usize::from(spec.slots);
            if a.a.len() > max_slots || a.b.len() > max_slots || a.a.len() + a.b.len() > 6 {
                return SolveOutput::err(DijiangError {
                    room: Some(spec.key),
                    value: Some(a.a.len().max(a.b.len()) as u32),
                    limit: Some(u32::from(spec.slots)),
                    ..DijiangError::simple(DijiangErrorCode::LockExceedsSlots)
                });
            }
            let ma = match ids_to_mask(spec.key, &a.a) {
                Ok(m) => m,
                Err(e) => return SolveOutput::err(e),
            };
            let mb = match ids_to_mask(spec.key, &a.b) {
                Ok(m) => m,
                Err(e) => return SolveOutput::err(e),
            };
            if ma.count_ones() as usize > max_slots
                || mb.count_ones() as usize > max_slots
                || (ma.count_ones() + mb.count_ones()) as usize > 6
            {
                return SolveOutput::err(DijiangError {
                    room: Some(spec.key),
                    value: Some(ma.count_ones().max(mb.count_ones())),
                    limit: Some(u32::from(spec.slots)),
                    ..DijiangError::simple(DijiangErrorCode::LockExceedsSlots)
                });
            }
            let assist_internal = if input.assist {
                a.assist.as_ref().and_then(|ar| {
                    let on_a = ar.shift == "A";
                    let target = if on_a { ma } else { mb };
                    build_assist_plan(target, ar.points, on_a)
                })
            } else {
                None
            };
            (ma, mb, a.hour, assist_internal)
        } else {
            (0, 0, 12, None)
        };
        parsed_rooms.push(parsed);
    }

    let timeline = Timeline::build(
        center_asgn.hour,
        sum_center_recovery(&ops, c_mask_a),
        sum_center_recovery(&ops, c_mask_b),
    );
    let mut room_results = Vec::with_capacity(specs.len());
    let mut clue_dist = None;

    for (spec, (crew_a, crew_b, h, ap)) in specs.iter().zip(parsed_rooms) {
        let (rr, maybe_clue) = build_verified_room_result(
            &ops,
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

    let center_result = build_center_result(&ops, c_mask_a, c_mask_b, &timeline);
    let (verified, verification_notes) =
        verify_concrete_output(&center_result, &room_results, center_slots);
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
