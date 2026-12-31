use endfield_operators::OperatorId;
use rustc_hash::FxHashMap;

use crate::mask::{OpMask, round_scaled};
use crate::physics::{
    AssistPlanInternal, EPS, RoomKind, RoomSchedule, RoomSpec, SimOutcome, Timeline,
    assist_to_result, build_assist_plan, build_production_summary, crew_stats_mask,
    evaluate_clue_distribution, resolve_clue_weights, shift_assist_avg_mood,
    shift_work_upper_bound, simulate_facility, trace_center_mood_curves,
    trace_facility_mood_curves,
};
use crate::types::{
    Category, CenterResult, ClueDistribution, CluePolicy, DijiangGoalKey, DijiangNote,
    DijiangNoteCode, FacilityLevels, GrowAllocation, ResolvedOperator, RoomKey, RoomResult, Shift,
    SolveInput, SolveOutput,
};

use super::search::SearchProgress;
use super::{BestSolution, sum_center_recovery};

struct RoomPickEntry {
    crew_a: OpMask,
    crew_b: OpMask,
    planned_fill_a: u8,
    planned_fill_b: u8,
    hour: u8,
    assist_plan: Option<AssistPlanInternal>,
}

pub(super) struct ConcreteRoomSchedule {
    pub crew_a: OpMask,
    pub crew_b: OpMask,
    pub hour: u8,
    pub assist: Option<AssistPlanInternal>,
}

pub(super) struct OutputStats {
    pub nodes_visited: u64,
    pub centers_evaluated: u32,
    pub search_complete: bool,
}

pub(super) struct OutputAssembleContext<'a> {
    pub ops: &'a [ResolvedOperator],
    pub levels: FacilityLevels,
    pub grow: GrowAllocation,
    pub clue_policy: &'a CluePolicy,
    pub specs: &'a [RoomSpec],
    pub center_a: OpMask,
    pub center_b: OpMask,
    pub timeline: &'a Timeline,
    pub stats: OutputStats,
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

    let mut unused: Vec<usize> = (0..ops.len()).filter(|&i| !used.contains(i)).collect();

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
    let center_slots = input.levels.slots_for(RoomKey::ControlCenter, input.grow);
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

    let room_schedules: Vec<ConcreteRoomSchedule> = (0..specs.len())
        .map(|s_idx| {
            let (crew_a, crew_b, hour, old_ap) = match pick_map.get(&s_idx) {
                Some(entry) => (
                    entry.crew_a,
                    entry.crew_b,
                    entry.hour,
                    entry.assist_plan.clone(),
                ),
                None => (OpMask::EMPTY, OpMask::EMPTY, 12, None),
            };
            let assist = old_ap.and_then(|ap| {
                let target_crew = if ap.shift.is_a() { crew_a } else { crew_b };
                build_assist_plan(target_crew, ap.points, ap.shift)
            });
            ConcreteRoomSchedule {
                crew_a,
                crew_b,
                hour,
                assist,
            }
        })
        .collect();

    assemble_output(
        OutputAssembleContext {
            ops,
            levels: input.levels,
            grow: input.grow,
            clue_policy: &input.clue_policy,
            specs,
            center_a,
            center_b,
            timeline: &final_timeline,
            stats: OutputStats {
                nodes_visited: progress.nodes_visited,
                centers_evaluated: progress.centers_evaluated,
                search_complete: progress.search_complete,
            },
        },
        &room_schedules,
    )
}

pub(super) fn assemble_output(
    ctx: OutputAssembleContext<'_>,
    room_schedules: &[ConcreteRoomSchedule],
) -> SolveOutput {
    let mut room_results = Vec::with_capacity(ctx.specs.len());
    let mut clue_dist: Option<ClueDistribution> = None;

    for (spec, sched) in ctx.specs.iter().zip(room_schedules.iter()) {
        let (rr, maybe_clue) = build_verified_room_result(
            ctx.ops,
            spec,
            RoomSchedule {
                crew_a: sched.crew_a,
                crew_b: sched.crew_b,
                hour: sched.hour,
                assist: sched.assist.as_ref(),
            },
            ctx.timeline,
            ctx.clue_policy,
        );
        if maybe_clue.is_some() {
            clue_dist = maybe_clue;
        }
        room_results.push(rr);
    }

    let center_slots = ctx.levels.slots_for(RoomKey::ControlCenter, ctx.grow);
    let center_result = build_center_result(ctx.ops, ctx.center_a, ctx.center_b, ctx.timeline);
    let (verified, verification_notes) =
        verify_concrete_output(&center_result, &room_results, center_slots);
    let production = build_production_summary(&room_results, ctx.levels, ctx.grow);

    SolveOutput {
        ok: true,
        error: None,
        nodes_visited: ctx.stats.nodes_visited,
        centers_evaluated: ctx.stats.centers_evaluated,
        search_complete: ctx.stats.search_complete,
        verified,
        verification_notes,
        center: Some(center_result),
        rooms: room_results,
        clue_distribution: clue_dist,
        production,
        baseline: None,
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
        for i in mask {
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

    let (target_a, target_b) = if planned_only {
        (
            (entry.crew_a.len() + u32::from(entry.planned_fill_a)).min(slots),
            (entry.crew_b.len() + u32::from(entry.planned_fill_b)).min(slots),
        )
    } else {
        (slots, slots)
    };
    while entry.crew_a.len() < target_a {
        let Some(idx) = pick_best(unused, &mut already_clues) else {
            break;
        };
        entry.crew_a.insert(idx);
    }
    while entry.crew_b.len() < target_b {
        let Some(idx) = pick_best(unused, &mut already_clues) else {
            break;
        };
        entry.crew_b.insert(idx);
    }
}

fn pop_by_center_recovery(
    ops: &[ResolvedOperator],
    unused: &mut Vec<usize>,
    prefer_highest: bool,
) -> Option<usize> {
    if unused.is_empty() {
        return None;
    }
    let mut best_pos = unused.len() - 1;
    let mut best_rec = ops[unused[best_pos]].center_recovery;
    for (pos, &idx) in unused.iter().enumerate() {
        let rec = ops[idx].center_recovery;
        let better = if prefer_highest {
            rec > best_rec + EPS
        } else {
            rec < best_rec - EPS
        };
        if better {
            best_rec = rec;
            best_pos = pos;
            if !prefer_highest && best_rec <= EPS {
                break;
            }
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
                    (entry.crew_a.len() + u32::from(entry.planned_fill_a)).min(slots),
                    (entry.crew_b.len() + u32::from(entry.planned_fill_b)).min(slots),
                )
            } else {
                (slots, slots)
            };
            // Prefer consuming center-recovery idle ops in standard rooms so zero-recovery fillers stay for center.
            while entry.crew_a.len() < target_a {
                let Some(idx) = pop_by_center_recovery(ops, unused, true) else {
                    break;
                };
                entry.crew_a.insert(idx);
            }
            while entry.crew_b.len() < target_b {
                let Some(idx) = pop_by_center_recovery(ops, unused, true) else {
                    break;
                };
                entry.crew_b.insert(idx);
            }
        }
    }
}

fn fill_center_slots(
    ops: &[ResolvedOperator],
    mut center_a: OpMask,
    mut center_b: OpMask,
    c_slots: u32,
    unused: &mut Vec<usize>,
) -> (OpMask, OpMask) {
    // Prefer zero center_recovery fillers so filling empty center slots does not alter solved recovery when avoidable.
    while center_a.len() < c_slots {
        let Some(idx) = pop_by_center_recovery(ops, unused, false) else {
            break;
        };
        center_a.insert(idx);
    }
    while center_b.len() < c_slots {
        let Some(idx) = pop_by_center_recovery(ops, unused, false) else {
            break;
        };
        center_b.insert(idx);
    }
    (center_a, center_b)
}

fn build_center_result(
    ops: &[ResolvedOperator],
    center_a: OpMask,
    center_b: OpMask,
    timeline: &Timeline,
) -> CenterResult {
    let mood_curves =
        trace_center_mood_curves(ops, center_a, center_b, timeline.h_center, timeline);
    CenterResult {
        hour: timeline.h_center,
        a: center_a.to_ids(ops),
        b: center_b.to_ids(ops),
        recovery_a: round_scaled(timeline.u_a, 10000.0),
        recovery_b: round_scaled(timeline.u_b, 10000.0),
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

    let assist_a_avg = shift_assist_avg_mood(schedule.assist, Shift::A, st_a.count);
    let assist_b_avg = shift_assist_avg_mood(schedule.assist, Shift::B, st_b.count);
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
        .map(|j| (goal_keys[j], round_scaled(sim.avg_by_kind[j], 1000.0)))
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
        a: schedule.crew_a.to_ids(ops),
        b: schedule.crew_b.to_ids(ops),
        bonus_a: round_scaled(bonus_a, 10000.0),
        bonus_b: round_scaled(bonus_b, 10000.0),
        drain_a: round_scaled(st_a.drain, 100000.0),
        drain_b: round_scaled(st_b.drain, 100000.0),
        stable_a,
        stable_b,
        daily_eq_hours: round_scaled(sim.avg, 1000.0),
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
    let mut seen = [false; OperatorId::COUNT];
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
    for &op_id in center.a.iter().chain(center.b.iter()) {
        let slot = op_id as usize;
        if seen[slot] {
            ok = false;
            notes.push(DijiangNote {
                code: DijiangNoteCode::DuplicateOperatorInCenter,
                room: Some(RoomKey::ControlCenter),
                operator_id: Some(op_id),
                limit: None,
            });
        } else {
            seen[slot] = true;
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
        for &op_id in r.a.iter().chain(r.b.iter()) {
            let slot = op_id as usize;
            if seen[slot] {
                ok = false;
                notes.push(DijiangNote {
                    code: DijiangNoteCode::DuplicateOperatorAcrossShifts,
                    room: Some(r.room_key),
                    operator_id: Some(op_id),
                    limit: None,
                });
            } else {
                seen[slot] = true;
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
