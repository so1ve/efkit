mod candidates;
mod finalize;
mod search;

use rustc_hash::FxHashMap;

use crate::combat::operators::OperatorId;

use super::catalog::DIJIANG_CATALOG;
use super::physics::{AssistPlanInternal, RoomSpec, Timeline, build_room_specs};
use super::types::{
    Category, CluePolicy, ClueSnipeMode, DijiangError, DijiangErrorCode, FacilityLevels,
    ResolvedOperator, RoomKey, RoomLock, SolveInput, SolveOutput,
};
use candidates::{RoomCandidateQuery, enumerate_centers, generate_room_candidates};
use finalize::finalize_solution;
use search::{
    DfsContext, SearchProgress, compute_step_bounds, compute_step_symmetry, search_center,
};

pub use finalize::evaluate_manual;

const DEFAULT_PRIORITY: [Category; 4] = [
    Category::Clue,
    Category::OpExp,
    Category::WpExp,
    Category::Grow,
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ParsedLock {
    pub hour: Option<u8>,
    pub lock_a: u64,
    pub lock_b: u64,
}

#[derive(Debug, Clone)]
pub(super) struct CenterCandidate {
    pub h_center: u8,
    pub rec_a: u64,
    pub rec_b: u64,
    pub used: u64,
    pub timeline: Timeline,
}

#[derive(Debug, Clone)]
pub(super) struct RoomCandidate {
    pub h: u8,
    pub rel_a: u64,
    pub rel_b: u64,
    pub fill_a: u8,
    pub fill_b: u8,
    pub used: u64,
    pub assist_plan: Option<AssistPlanInternal>,
    /// True simulated daily equivalent hours
    pub value: f64,
    /// For Guest room: clue balance/policy score (0.0 for non-guest)
    pub clue_score: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum StepRooms {
    Single(usize),
    Pair(usize, usize),
}

impl StepRooms {
    pub(super) fn contains_pair_member(self, spec_idx: usize) -> bool {
        matches!(self, Self::Pair(a, b) if a == spec_idx || b == spec_idx)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct StepGroup {
    pub category: Category,
    pub priority_idx: usize,
    pub rooms: StepRooms,
}

#[derive(Debug, Clone)]
pub(super) struct BestSolution {
    pub center: CenterCandidate,
    pub picks: Vec<(usize, RoomCandidate)>,
    pub cat_scores: [f64; 4],
    pub weighted_score: f64,
    pub clue_score: f64,
}

pub(super) fn normalize_priority(input: &[Category]) -> [Category; 4] {
    let mut out = [Category::Clue; 4];
    let mut len = 0usize;
    for &cat in input.iter().chain(DEFAULT_PRIORITY.iter()) {
        if !out[..len].contains(&cat) {
            out[len] = cat;
            len += 1;
            if len == 4 {
                break;
            }
        }
    }
    out
}

pub(super) fn is_strong_snipe(policy: &CluePolicy) -> bool {
    !policy.snipe_clues.is_empty() && policy.snipe_mode == ClueSnipeMode::Strong
}

pub(super) fn effective_clue_speed_tol(policy: &CluePolicy) -> f64 {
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

fn validate_solve_input(ops: &[ResolvedOperator], input: &SolveInput) -> Result<(), DijiangError> {
    if ops.is_empty() {
        return Err(DijiangError::simple(DijiangErrorCode::EmptyRoster));
    }
    if ops.len() > 64 {
        return Err(DijiangError::with_limit(
            DijiangErrorCode::TooManyOperators,
            64,
        ));
    }
    if !(1..=5).contains(&input.levels.center) {
        return Err(DijiangError::simple(
            DijiangErrorCode::InvalidControlCenterLevel,
        ));
    }
    let max_grow_slots = u32::from(input.levels.grow) * 3;
    if u32::from(input.grow.total()) > max_grow_slots {
        return Err(DijiangError {
            room: Some(RoomKey::GrowthChamber),
            value: Some(u32::from(input.grow.total())),
            limit: Some(max_grow_slots),
            ..DijiangError::simple(DijiangErrorCode::InvalidFacilityConfig)
        });
    }
    Ok(())
}

pub(super) fn build_op_index_map(ops: &[ResolvedOperator]) -> FxHashMap<&str, usize> {
    let mut map = FxHashMap::default();
    for (i, o) in ops.iter().enumerate() {
        map.insert(o.id.as_str(), i);
    }
    map
}

pub(super) fn lookup_op_idx(map: &FxHashMap<&str, usize>, raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    if let Some(&idx) = map.get(trimmed) {
        return Some(idx);
    }
    OperatorId::from_id_or_alias(trimmed).and_then(|op| map.get(op.as_char_id()).copied())
}

fn parse_locks(
    ops: &[ResolvedOperator],
    locks: &[RoomLock],
    levels: FacilityLevels,
) -> Result<(FxHashMap<RoomKey, ParsedLock>, u64), DijiangError> {
    let id_to_idx = build_op_index_map(ops);
    let mut map: FxHashMap<RoomKey, ParsedLock> = FxHashMap::default();
    let mut global_locked = 0u64;

    let max_slots = |key: RoomKey| -> u8 {
        match key {
            RoomKey::ControlCenter => levels.center.min(3),
            RoomKey::Reception => levels.guest,
            RoomKey::Manufacture1 => levels.mfg1,
            RoomKey::Manufacture2 => levels.mfg2,
            RoomKey::GrowthChamber => levels.grow,
        }
    };

    for l in locks {
        let slots = max_slots(l.room_key);
        if slots == 0 {
            continue;
        }
        if let Some(h) = l.hour
            && !(1..=23).contains(&h)
        {
            return Err(DijiangError {
                room: Some(l.room_key),
                value: Some(u32::from(h)),
                ..DijiangError::simple(DijiangErrorCode::InvalidLockHour)
            });
        }
        let mut lock_a = 0u64;
        let mut lock_b = 0u64;
        for raw_id in &l.locked_a {
            let Some(idx) = lookup_op_idx(&id_to_idx, raw_id) else {
                continue;
            };
            let bit = 1u64 << idx;
            if (global_locked & bit) != 0 || (lock_a & bit) != 0 {
                return Err(DijiangError {
                    room: Some(l.room_key),
                    operator_id: Some(ops[idx].id.clone()),
                    ..DijiangError::simple(DijiangErrorCode::DuplicateLockedOperator)
                });
            }
            lock_a |= bit;
            global_locked |= bit;
        }
        for raw_id in &l.locked_b {
            let Some(idx) = lookup_op_idx(&id_to_idx, raw_id) else {
                continue;
            };
            let bit = 1u64 << idx;
            if (global_locked & bit) != 0 || (lock_b & bit) != 0 {
                return Err(DijiangError {
                    room: Some(l.room_key),
                    operator_id: Some(ops[idx].id.clone()),
                    ..DijiangError::simple(DijiangErrorCode::DuplicateLockedOperator)
                });
            }
            lock_b |= bit;
            global_locked |= bit;
        }
        if lock_a.count_ones() as u8 > slots || lock_b.count_ones() as u8 > slots {
            return Err(DijiangError {
                room: Some(l.room_key),
                limit: Some(u32::from(slots)),
                ..DijiangError::simple(DijiangErrorCode::LockExceedsSlots)
            });
        }
        map.insert(
            l.room_key,
            ParsedLock {
                hour: l.hour,
                lock_a,
                lock_b,
            },
        );
    }
    Ok((map, global_locked))
}

fn build_step_groups(specs: &[RoomSpec], priority: &[Category; 4]) -> Vec<StepGroup> {
    let mut step_groups = Vec::with_capacity(4);
    for (priority_idx, &category) in priority.iter().enumerate() {
        let mut matching = specs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.category == category)
            .map(|(i, _)| i);
        let Some(first) = matching.next() else {
            continue;
        };
        let rooms = match matching.next() {
            Some(second) => StepRooms::Pair(first, second),
            None => StepRooms::Single(first),
        };
        step_groups.push(StepGroup {
            category,
            priority_idx,
            rooms,
        });
    }
    step_groups
}

fn build_center_spec_candidates(
    ops: &[ResolvedOperator],
    input: &SolveInput,
    specs: &[RoomSpec],
    step_groups: &[StepGroup],
    locks: &FxHashMap<RoomKey, ParsedLock>,
    global_locked: u64,
    center: &CenterCandidate,
) -> Option<Vec<Vec<Vec<RoomCandidate>>>> {
    let mut spec_cands = Vec::with_capacity(specs.len());
    for (si, spec) in specs.iter().enumerate() {
        let lock = locks.get(&spec.key).cloned().unwrap_or_default();
        let other_locked = global_locked & !(lock.lock_a | lock.lock_b);
        let is_paired = step_groups.iter().any(|g| g.rooms.contains_pair_member(si));
        let query = RoomCandidateQuery {
            ops,
            spec,
            timeline: &center.timeline,
            center_used: center.used,
            lock: &lock,
            other_locked,
            allow_assist: input.assist,
            clue_policy: &input.clue_policy,
            is_paired_category: is_paired,
        };
        let cands = generate_room_candidates(&query);
        if cands.iter().all(|b| b.is_empty()) {
            return None;
        }
        spec_cands.push(cands);
    }
    Some(spec_cands)
}

pub fn solve(input: &SolveInput) -> SolveOutput {
    let ops = DIJIANG_CATALOG.resolve_roster(&input.operators);
    if let Err(err) = validate_solve_input(&ops, input) {
        return SolveOutput::err(err);
    }

    let (locks, global_locked) = match parse_locks(&ops, &input.locks, input.levels) {
        Ok(v) => v,
        Err(e) => return SolveOutput::err(e),
    };

    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let priority = normalize_priority(&input.priority);
    let step_groups = build_step_groups(&specs, &priority);

    let centers = enumerate_centers(&ops, input, &locks, global_locked);
    if centers.is_empty() {
        return SolveOutput::err(DijiangError::simple(
            DijiangErrorCode::NoFeasibleCenterSchedule,
        ));
    }

    let eff_clue_tol = effective_clue_speed_tol(&input.clue_policy);
    let strong_snipe = is_strong_snipe(&input.clue_policy);
    let n_ops = ops.len() as u32;
    let center_slots_total = (input.levels.center.min(3) as u32) * 2;
    let max_assist = if input.assist { 2usize } else { 0usize };

    let mut progress = SearchProgress {
        best: None,
        nodes_visited: 0,
        centers_evaluated: 0,
        search_complete: true,
        max_nodes: input.max_nodes.max(50_000),
    };

    for center in centers {
        if progress.nodes_visited >= progress.max_nodes {
            progress.search_complete = false;
            break;
        }
        progress.centers_evaluated += 1;

        let Some(spec_cands) = build_center_spec_candidates(
            &ops,
            input,
            &specs,
            &step_groups,
            &locks,
            global_locked,
            &center,
        ) else {
            continue;
        };

        let step_symmetric = compute_step_symmetry(&step_groups, &specs, &locks, &spec_cands);
        let (step_ub, clue_score_ub) =
            compute_step_bounds(&step_groups, &spec_cands, &specs, max_assist);

        let ctx = DfsContext {
            step_groups: &step_groups,
            spec_cands: &spec_cands,
            step_ub: &step_ub,
            step_symmetric: &step_symmetric,
            priority,
            objective: input.objective,
            weights: &input.weights,
            clue_speed_tol: eff_clue_tol,
            strong_snipe,
            clue_score_ub,
            n_ops,
            center: &center,
        };

        let center_fillers = center_slots_total
            .saturating_sub(center.used.count_ones())
            .min(n_ops.saturating_sub(center.used.count_ones()));
        search_center(&ctx, &mut progress, center_fillers, max_assist);
    }

    let Some(sol) = progress.best.take() else {
        return SolveOutput::err(DijiangError::simple(DijiangErrorCode::NoFeasibleSchedule));
    };

    finalize_solution(&ops, input, &specs, sol, &progress)
}
