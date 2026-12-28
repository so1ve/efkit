use endfield_operators::OperatorId;
use rustc_hash::FxHashSet;

use crate::catalog::DIJIANG_CATALOG;
use crate::mask::OpMask;
use crate::physics::{Timeline, build_assist_plan, build_room_specs};
use crate::types::{
    DijiangError, DijiangErrorCode, EvaluateInput, ResolvedOperator, RoomKey, SolveOutput,
};

use super::finalize::{ConcreteRoomSchedule, OutputAssembleContext, OutputStats, assemble_output};
use super::{build_op_index_map, sum_center_recovery};

fn ids_to_mask(
    ops: &[ResolvedOperator],
    id_to_idx: &[Option<usize>; OperatorId::COUNT],
    room: RoomKey,
    ids: &[OperatorId],
    global_mask: &mut OpMask,
) -> Result<OpMask, DijiangError> {
    let mut mask = OpMask::EMPTY;
    for &op_id in ids {
        let Some(idx) = id_to_idx[op_id as usize] else {
            return Err(DijiangError {
                room: Some(room),
                operator_id: Some(op_id),
                ..DijiangError::simple(DijiangErrorCode::UnknownRosterOperator)
            });
        };
        if mask.contains(idx) || global_mask.contains(idx) {
            return Err(DijiangError {
                room: Some(room),
                operator_id: Some(ops[idx].id),
                ..DijiangError::simple(DijiangErrorCode::DuplicateLockedOperator)
            });
        }
        mask.insert(idx);
        global_mask.insert(idx);
    }
    Ok(mask)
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
    if let Err(err) = input.levels.validate(input.grow) {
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

    let center_slots = input.levels.slots_for(RoomKey::ControlCenter, input.grow);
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

    let mut global_mask = OpMask::EMPTY;
    let c_mask_a = match ids_to_mask(
        &ops,
        &id_to_idx,
        RoomKey::ControlCenter,
        &center_asgn.a,
        &mut global_mask,
    ) {
        Ok(m) => m,
        Err(e) => return SolveOutput::err(e),
    };
    let c_mask_b = match ids_to_mask(
        &ops,
        &id_to_idx,
        RoomKey::ControlCenter,
        &center_asgn.b,
        &mut global_mask,
    ) {
        Ok(m) => m,
        Err(e) => return SolveOutput::err(e),
    };

    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let mut parsed_rooms: Vec<ConcreteRoomSchedule> = Vec::with_capacity(specs.len());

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
            let crew_a = match ids_to_mask(&ops, &id_to_idx, spec.key, &a.a, &mut global_mask) {
                Ok(m) => m,
                Err(e) => return SolveOutput::err(e),
            };
            let crew_b = match ids_to_mask(&ops, &id_to_idx, spec.key, &a.b, &mut global_mask) {
                Ok(m) => m,
                Err(e) => return SolveOutput::err(e),
            };
            if crew_a.len() as usize > max_slots
                || crew_b.len() as usize > max_slots
                || (crew_a.len() + crew_b.len()) as usize > 6
            {
                return SolveOutput::err(DijiangError {
                    room: Some(spec.key),
                    value: Some(crew_a.len().max(crew_b.len())),
                    limit: Some(u32::from(spec.slots)),
                    ..DijiangError::simple(DijiangErrorCode::LockExceedsSlots)
                });
            }
            let assist = if input.assist {
                a.assist.as_ref().and_then(|ar| {
                    let target = if ar.shift.is_a() { crew_a } else { crew_b };
                    build_assist_plan(target, ar.points, ar.shift)
                })
            } else {
                None
            };
            ConcreteRoomSchedule {
                crew_a,
                crew_b,
                hour: a.hour,
                assist,
            }
        } else {
            ConcreteRoomSchedule {
                crew_a: OpMask::EMPTY,
                crew_b: OpMask::EMPTY,
                hour: 12,
                assist: None,
            }
        };
        parsed_rooms.push(parsed);
    }

    let timeline = Timeline::build(
        center_asgn.hour,
        sum_center_recovery(&ops, c_mask_a),
        sum_center_recovery(&ops, c_mask_b),
    );

    assemble_output(
        OutputAssembleContext {
            ops: &ops,
            levels: input.levels,
            grow: input.grow,
            clue_policy: &input.clue_policy,
            specs: &specs,
            center_a: c_mask_a,
            center_b: c_mask_b,
            timeline: &timeline,
            stats: OutputStats {
                nodes_visited: 0,
                centers_evaluated: 1,
                search_complete: true,
            },
        },
        &parsed_rooms,
    )
}
