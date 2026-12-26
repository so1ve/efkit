mod candidates;
mod finalize;
mod search;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::operators::OperatorId;

use super::catalog::DIJIANG_CATALOG;
use super::physics::{
    AssistPlanInternal, RoomSpec, Timeline, build_room_specs, mfg_exp_per_eq_hour,
};
use super::types::{
    Category, CluePolicy, ClueSnipeMode, DijiangError, DijiangErrorCode, FacilityLevels,
    GrowAllocation, ResolvedOperator, RoomKey, RoomLock, SolveInput, SolveOutput,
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

impl RoomCandidate {
    #[inline]
    pub(super) fn total_ops(&self) -> u32 {
        self.used.count_ones() + u32::from(self.fill_a) + u32::from(self.fill_b)
    }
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

pub(super) fn validate_facilities(
    levels: FacilityLevels,
    grow: GrowAllocation,
) -> Result<(), DijiangError> {
    if !(1..=5).contains(&levels.center) {
        return Err(DijiangError::simple(
            DijiangErrorCode::InvalidControlCenterLevel,
        ));
    }
    if !(1..=3).contains(&levels.mfg1) {
        return Err(DijiangError {
            room: Some(RoomKey::Manufacture1),
            value: Some(u32::from(levels.mfg1)),
            limit: Some(3),
            ..DijiangError::simple(DijiangErrorCode::InvalidFacilityConfig)
        });
    }
    if !(1..=3).contains(&levels.mfg2) {
        return Err(DijiangError {
            room: Some(RoomKey::Manufacture2),
            value: Some(u32::from(levels.mfg2)),
            limit: Some(3),
            ..DijiangError::simple(DijiangErrorCode::InvalidFacilityConfig)
        });
    }
    if levels.grow > 3 {
        return Err(DijiangError {
            room: Some(RoomKey::GrowthChamber),
            value: Some(u32::from(levels.grow)),
            limit: Some(3),
            ..DijiangError::simple(DijiangErrorCode::InvalidFacilityConfig)
        });
    }
    if levels.guest > 3 {
        return Err(DijiangError {
            room: Some(RoomKey::Reception),
            value: Some(u32::from(levels.guest)),
            limit: Some(3),
            ..DijiangError::simple(DijiangErrorCode::InvalidFacilityConfig)
        });
    }
    let max_grow_slots = u32::from(levels.grow) * 3;
    if u32::from(grow.total()) > max_grow_slots {
        return Err(DijiangError {
            room: Some(RoomKey::GrowthChamber),
            value: Some(u32::from(grow.total())),
            limit: Some(max_grow_slots),
            ..DijiangError::simple(DijiangErrorCode::InvalidFacilityConfig)
        });
    }
    Ok(())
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
    validate_facilities(input.levels, input.grow)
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
    grow: GrowAllocation,
) -> Result<(FxHashMap<RoomKey, ParsedLock>, u64), DijiangError> {
    let id_to_idx = build_op_index_map(ops);
    let mut map: FxHashMap<RoomKey, ParsedLock> = FxHashMap::default();
    let mut seen_rooms: FxHashSet<RoomKey> = FxHashSet::default();
    let mut global_locked = 0u64;

    let max_slots = |key: RoomKey| -> u8 {
        match key {
            RoomKey::ControlCenter => levels.center.min(3),
            RoomKey::Reception => levels.guest,
            RoomKey::Manufacture1 => levels.mfg1,
            RoomKey::Manufacture2 => levels.mfg2,
            RoomKey::GrowthChamber => {
                if levels.grow == 0 || grow.total() == 0 {
                    0
                } else {
                    levels.grow
                }
            }
        }
    };

    for l in locks {
        if !seen_rooms.insert(l.room_key) {
            return Err(DijiangError {
                room: Some(l.room_key),
                detail: Some("duplicate room lock".to_string()),
                ..DijiangError::simple(DijiangErrorCode::InvalidInput)
            });
        }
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
                return Err(DijiangError {
                    room: Some(l.room_key),
                    operator_id: Some(raw_id.clone()),
                    ..DijiangError::simple(DijiangErrorCode::UnknownRosterOperator)
                });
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
                return Err(DijiangError {
                    room: Some(l.room_key),
                    operator_id: Some(raw_id.clone()),
                    ..DijiangError::simple(DijiangErrorCode::UnknownRosterOperator)
                });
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
    cfg: &SearchPassConfig<'_>,
    center: &CenterCandidate,
    allow_underfill: bool,
) -> Option<Vec<Vec<Vec<RoomCandidate>>>> {
    let mut spec_cands = Vec::with_capacity(cfg.specs.len());
    for (si, spec) in cfg.specs.iter().enumerate() {
        let lock = cfg.locks.get(&spec.key).cloned().unwrap_or_default();
        let other_locked = cfg.global_locked & !(lock.lock_a | lock.lock_b);
        let is_paired = cfg
            .step_groups
            .iter()
            .any(|g| g.rooms.contains_pair_member(si));
        let query = RoomCandidateQuery {
            ops: cfg.ops,
            spec,
            timeline: &center.timeline,
            center_used: center.used,
            lock: &lock,
            other_locked,
            allow_assist: cfg.input.assist,
            allow_underfill,
            clue_policy: cfg.clue_policy,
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

fn mfg_daily_from_picks(specs: &[RoomSpec], picks: &[(usize, RoomCandidate)]) -> (f64, f64) {
    let mut op_daily = 0.0;
    let mut wp_daily = 0.0;
    for (si, cand) in picks {
        let spec = &specs[*si];
        match spec.category {
            Category::OpExp => op_daily += cand.value * mfg_exp_per_eq_hour(spec.level),
            Category::WpExp => wp_daily += cand.value * mfg_exp_per_eq_hour(spec.level),
            _ => {}
        }
    }
    (op_daily, wp_daily)
}

struct SearchPassConfig<'a> {
    ops: &'a [ResolvedOperator],
    input: &'a SolveInput,
    clue_policy: &'a CluePolicy,
    specs: &'a [RoomSpec],
    priority: [Category; 4],
    step_groups: &'a [StepGroup],
    locks: &'a FxHashMap<RoomKey, ParsedLock>,
    global_locked: u64,
    extra_center: Option<&'a CenterCandidate>,
    min_cat_scores: [f64; 4],
    min_mfg_daily: Option<(f64, f64)>,
}

fn run_search_pass(
    cfg: &SearchPassConfig<'_>,
) -> Result<(BestSolution, SearchProgress), DijiangError> {
    let mut centers = enumerate_centers(
        cfg.ops,
        cfg.input,
        cfg.clue_policy,
        cfg.locks,
        cfg.global_locked,
    );
    if let Some(extra) = cfg.extra_center
        && !centers.iter().any(|c| {
            c.h_center == extra.h_center && c.rec_a == extra.rec_a && c.rec_b == extra.rec_b
        })
    {
        centers.push(extra.clone());
    }
    if centers.is_empty() {
        return Err(DijiangError::simple(
            DijiangErrorCode::NoFeasibleCenterSchedule,
        ));
    }

    let eff_clue_tol = effective_clue_speed_tol(cfg.clue_policy);
    let strong_snipe = is_strong_snipe(cfg.clue_policy);
    let n_ops = cfg.ops.len() as u32;
    let total_prod_slots: u32 = cfg.specs.iter().map(|s| u32::from(s.slots) * 2).sum();
    let max_assist = if cfg.input.assist { 2usize } else { 0usize };

    let mut progress = SearchProgress {
        best: None,
        nodes_visited: 0,
        centers_evaluated: 0,
        search_complete: true,
        max_nodes: cfg.input.max_nodes.max(50_000),
    };

    for center in centers {
        if progress.nodes_visited >= progress.max_nodes {
            progress.search_complete = false;
            break;
        }
        progress.centers_evaluated += 1;

        let allow_underfill = n_ops.saturating_sub(center.used.count_ones()) < total_prod_slots;
        let Some(spec_cands) = build_center_spec_candidates(cfg, &center, allow_underfill) else {
            continue;
        };

        let step_symmetric =
            compute_step_symmetry(cfg.step_groups, cfg.specs, cfg.locks, &spec_cands);
        let (step_ub, clue_score_ub) =
            compute_step_bounds(cfg.step_groups, &spec_cands, cfg.specs, max_assist);

        let ctx = DfsContext {
            specs: cfg.specs,
            step_groups: cfg.step_groups,
            spec_cands: &spec_cands,
            step_ub: &step_ub,
            step_symmetric: &step_symmetric,
            priority: cfg.priority,
            objective: cfg.input.objective,
            weights: &cfg.input.weights,
            clue_speed_tol: eff_clue_tol,
            strong_snipe,
            clue_score_ub,
            min_cat_scores: cfg.min_cat_scores,
            min_mfg_daily: cfg.min_mfg_daily,
            n_ops,
            center: &center,
        };

        search_center(&ctx, &mut progress, max_assist);
    }

    let Some(sol) = progress.best.take() else {
        return Err(DijiangError::simple(DijiangErrorCode::NoFeasibleSchedule));
    };
    Ok((sol, progress))
}

pub fn solve(input: &SolveInput) -> SolveOutput {
    let ops = DIJIANG_CATALOG.resolve_roster(&input.operators);
    if let Err(err) = validate_solve_input(&ops, input) {
        return SolveOutput::err(err);
    }

    let (locks, global_locked) = match parse_locks(&ops, &input.locks, input.levels, input.grow) {
        Ok(v) => v,
        Err(e) => return SolveOutput::err(e),
    };

    let specs = build_room_specs(input.levels, input.mfg, input.grow);
    let priority = normalize_priority(&input.priority);
    let step_groups = build_step_groups(&specs, &priority);

    let is_zero_loss_snipe = !input.clue_policy.snipe_clues.is_empty()
        && input.clue_policy.snipe_mode == ClueSnipeMode::ZeroLoss;

    let (sol, progress) = if is_zero_loss_snipe {
        // Solve the daily baseline first so zero-loss snipe strictly preserves daily clue & factory output.
        let daily_policy = CluePolicy {
            snipe_clues: Vec::new(),
            ..input.clue_policy.clone()
        };
        let (base_sol, base_progress) = match run_search_pass(&SearchPassConfig {
            ops: &ops,
            input,
            clue_policy: &daily_policy,
            specs: &specs,
            priority,
            step_groups: &step_groups,
            locks: &locks,
            global_locked,
            extra_center: None,
            min_cat_scores: [0.0; 4],
            min_mfg_daily: None,
        }) {
            Ok(res) => res,
            Err(err) => return SolveOutput::err(err),
        };

        let mut min_cat_scores = [0.0f64; 4];
        for (pi, &cat) in priority.iter().enumerate() {
            if matches!(cat, Category::Clue | Category::OpExp | Category::WpExp) {
                min_cat_scores[pi] = (base_sol.cat_scores[pi] - 1e-4).max(0.0);
            }
        }
        let (base_op_daily, base_wp_daily) = mfg_daily_from_picks(&specs, &base_sol.picks);
        let min_mfg_daily = Some((
            (base_op_daily - 1e-2).max(0.0),
            (base_wp_daily - 1e-2).max(0.0),
        ));

        match run_search_pass(&SearchPassConfig {
            ops: &ops,
            input,
            clue_policy: &input.clue_policy,
            specs: &specs,
            priority,
            step_groups: &step_groups,
            locks: &locks,
            global_locked,
            extra_center: Some(&base_sol.center),
            min_cat_scores,
            min_mfg_daily,
        }) {
            Ok(res) => res,
            Err(_) => (base_sol, base_progress),
        }
    } else {
        match run_search_pass(&SearchPassConfig {
            ops: &ops,
            input,
            clue_policy: &input.clue_policy,
            specs: &specs,
            priority,
            step_groups: &step_groups,
            locks: &locks,
            global_locked,
            extra_center: None,
            min_cat_scores: [0.0; 4],
            min_mfg_daily: None,
        }) {
            Ok(res) => res,
            Err(err) => return SolveOutput::err(err),
        }
    };

    finalize_solution(&ops, input, &specs, sol, &progress)
}
