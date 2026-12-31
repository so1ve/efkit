mod candidates;
mod evaluate;
mod finalize;
mod search;

use endfield_operators::OperatorId;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::catalog::DIJIANG_CATALOG;
use crate::mask::OpMask;
use crate::physics::{
    AssistPlanInternal, RoomSpec, Timeline, build_room_specs, mfg_exp_per_eq_hour,
};
use crate::types::{
    Category, CluePolicy, ClueSnipeMode, DijiangError, DijiangErrorCode, FacilityLevels,
    GrowAllocation, ResolvedOperator, RoomKey, RoomLock, SolveInput, SolveOutput,
};
use candidates::{RoomCandidateQuery, enumerate_centers, generate_room_candidates};
use finalize::finalize_solution;
use search::{
    ClueCompareConfig, DfsContext, SearchProgress, compute_step_bounds, compute_step_symmetry,
    search_center,
};

pub use evaluate::evaluate_manual;

const DEFAULT_PRIORITY: [Category; 4] = [
    Category::Clue,
    Category::OpExp,
    Category::WpExp,
    Category::Grow,
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ParsedLock {
    pub hour: Option<u8>,
    pub lock_a: OpMask,
    pub lock_b: OpMask,
}

#[derive(Debug, Clone)]
pub(super) struct CenterCandidate {
    pub h_center: u8,
    pub rec_a: OpMask,
    pub rec_b: OpMask,
    pub used: OpMask,
    pub timeline: Timeline,
}

#[derive(Debug, Clone)]
pub(super) struct RoomCandidate {
    pub h: u8,
    pub rel_a: OpMask,
    pub rel_b: OpMask,
    pub fill_a: u8,
    pub fill_b: u8,
    pub used: OpMask,
    pub assist_plan: Option<AssistPlanInternal>,
    /// True simulated daily equivalent hours
    pub value: f64,
    /// For Guest room: clue balance/policy score (0.0 for non-guest)
    pub clue_score: f64,
}

impl RoomCandidate {
    #[inline]
    pub(super) fn total_ops(&self) -> u32 {
        self.used.len() + u32::from(self.fill_a) + u32::from(self.fill_b)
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

pub(super) struct DijiangProblem<'a> {
    pub ops: &'a [ResolvedOperator],
    pub input: &'a SolveInput,
    pub specs: &'a [RoomSpec],
    pub priority: [Category; 4],
    pub step_groups: &'a [StepGroup],
    pub locks: &'a FxHashMap<RoomKey, ParsedLock>,
    pub global_locked: OpMask,
}

pub(super) struct SearchPass<'a> {
    pub problem: &'a DijiangProblem<'a>,
    pub clue_policy: &'a CluePolicy,
    pub extra_center: Option<&'a CenterCandidate>,
    pub min_cat_scores: [f64; 4],
    pub min_mfg_daily: Option<(f64, f64)>,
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

pub(super) fn build_op_index_map(ops: &[ResolvedOperator]) -> [Option<usize>; OperatorId::COUNT] {
    let mut map = [None; OperatorId::COUNT];
    for (i, o) in ops.iter().enumerate() {
        map[o.id as usize] = Some(i);
    }
    map
}

pub(super) fn sum_center_recovery(ops: &[ResolvedOperator], mask: OpMask) -> f64 {
    mask.iter().map(|i| ops[i].center_recovery).sum()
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
    input.levels.validate(input.grow)
}

pub(super) fn parse_shift_operator_mask(
    ops: &[ResolvedOperator],
    id_to_idx: &[Option<usize>; OperatorId::COUNT],
    room: RoomKey,
    ids: &[OperatorId],
    global_locked: &mut OpMask,
) -> Result<OpMask, DijiangError> {
    let mut shift_mask = OpMask::EMPTY;
    for &op_id in ids {
        let Some(idx) = id_to_idx[op_id as usize] else {
            return Err(DijiangError {
                room: Some(room),
                operator_id: Some(op_id),
                ..DijiangError::simple(DijiangErrorCode::UnknownRosterOperator)
            });
        };
        if global_locked.contains(idx) || shift_mask.contains(idx) {
            return Err(DijiangError {
                room: Some(room),
                operator_id: Some(ops[idx].id),
                ..DijiangError::simple(DijiangErrorCode::DuplicateLockedOperator)
            });
        }
        shift_mask.insert(idx);
        global_locked.insert(idx);
    }
    Ok(shift_mask)
}

fn parse_locks(
    ops: &[ResolvedOperator],
    locks: &[RoomLock],
    levels: FacilityLevels,
    grow: GrowAllocation,
) -> Result<(FxHashMap<RoomKey, ParsedLock>, OpMask), DijiangError> {
    let id_to_idx = build_op_index_map(ops);
    let mut map: FxHashMap<RoomKey, ParsedLock> = FxHashMap::default();
    let mut seen_rooms: FxHashSet<RoomKey> = FxHashSet::default();
    let mut global_locked = OpMask::EMPTY;

    for l in locks {
        if !seen_rooms.insert(l.room_key) {
            return Err(DijiangError {
                room: Some(l.room_key),
                detail: Some("duplicate room lock".to_string()),
                ..DijiangError::simple(DijiangErrorCode::InvalidInput)
            });
        }
        let slots = levels.slots_for(l.room_key, grow);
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
        let lock_a = parse_shift_operator_mask(
            ops,
            &id_to_idx,
            l.room_key,
            &l.locked_a,
            &mut global_locked,
        )?;
        let lock_b = parse_shift_operator_mask(
            ops,
            &id_to_idx,
            l.room_key,
            &l.locked_b,
            &mut global_locked,
        )?;
        if lock_a.len() as u8 > slots || lock_b.len() as u8 > slots {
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
    pass: &SearchPass<'_>,
    center: &CenterCandidate,
    allow_underfill: bool,
) -> Option<Vec<Vec<Vec<RoomCandidate>>>> {
    let problem = pass.problem;
    let mut spec_cands = Vec::with_capacity(problem.specs.len());
    for (si, spec) in problem.specs.iter().enumerate() {
        let lock = problem.locks.get(&spec.key).cloned().unwrap_or_default();
        let is_paired = problem
            .step_groups
            .iter()
            .any(|g| g.rooms.contains_pair_member(si));
        let query = RoomCandidateQuery {
            pass,
            spec,
            center,
            lock: &lock,
            allow_underfill,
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

fn run_search_pass(pass: &SearchPass<'_>) -> Result<(BestSolution, SearchProgress), DijiangError> {
    let problem = pass.problem;
    let mut centers = enumerate_centers(pass);
    if let Some(extra) = pass.extra_center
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

    let clue_cfg = ClueCompareConfig {
        speed_tol: effective_clue_speed_tol(pass.clue_policy),
        strong_snipe: is_strong_snipe(pass.clue_policy),
    };
    let n_ops = problem.ops.len() as u32;
    let total_prod_slots: u32 = problem.specs.iter().map(|s| u32::from(s.slots) * 2).sum();
    let max_assist = if problem.input.assist { 2usize } else { 0usize };

    let mut progress = SearchProgress {
        best: None,
        nodes_visited: 0,
        centers_evaluated: 0,
        search_complete: true,
        max_nodes: problem.input.max_nodes.max(50_000),
    };

    for center in centers {
        if progress.nodes_visited >= progress.max_nodes {
            progress.search_complete = false;
            break;
        }
        progress.centers_evaluated += 1;

        let allow_underfill = n_ops.saturating_sub(center.used.len()) < total_prod_slots;
        let Some(spec_cands) = build_center_spec_candidates(pass, &center, allow_underfill) else {
            continue;
        };

        let step_symmetric = compute_step_symmetry(
            problem.step_groups,
            problem.specs,
            problem.locks,
            &spec_cands,
        );
        let (step_ub, clue_score_ub) =
            compute_step_bounds(problem.step_groups, &spec_cands, problem.specs, max_assist);

        let ctx = DfsContext {
            pass,
            center: &center,
            spec_cands: &spec_cands,
            step_ub: &step_ub,
            step_symmetric: &step_symmetric,
            clue_cfg,
            clue_score_ub,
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
    let problem = DijiangProblem {
        ops: &ops,
        input,
        specs: &specs,
        priority,
        step_groups: &step_groups,
        locks: &locks,
        global_locked,
    };

    let is_zero_loss_snipe = !input.clue_policy.snipe_clues.is_empty()
        && input.clue_policy.snipe_mode == ClueSnipeMode::ZeroLoss;

    if is_zero_loss_snipe {
        // Solve the daily baseline first so zero-loss snipe strictly preserves daily clue & factory output,
        // and return the finalized baseline alongside the snipe output so callers never solve daily twice.
        let daily_policy = CluePolicy {
            snipe_clues: Vec::new(),
            ..input.clue_policy.clone()
        };
        let (base_sol, base_progress) = match run_search_pass(&SearchPass {
            problem: &problem,
            clue_policy: &daily_policy,
            extra_center: None,
            min_cat_scores: [0.0; 4],
            min_mfg_daily: None,
        }) {
            Ok(res) => res,
            Err(err) => return SolveOutput::err(err),
        };
        let daily_input = SolveInput {
            clue_policy: daily_policy,
            ..input.clone()
        };
        let daily_out =
            finalize_solution(&ops, &daily_input, &specs, base_sol.clone(), &base_progress);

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

        let (sol, progress) = match run_search_pass(&SearchPass {
            problem: &problem,
            clue_policy: &input.clue_policy,
            extra_center: Some(&base_sol.center),
            min_cat_scores,
            min_mfg_daily,
        }) {
            Ok(res) => res,
            Err(_) => (base_sol, base_progress),
        };
        let mut out = finalize_solution(&ops, input, &specs, sol, &progress);
        out.baseline = Some(Box::new(daily_out));
        out
    } else {
        let (sol, progress) = match run_search_pass(&SearchPass {
            problem: &problem,
            clue_policy: &input.clue_policy,
            extra_center: None,
            min_cat_scores: [0.0; 4],
            min_mfg_daily: None,
        }) {
            Ok(res) => res,
            Err(err) => return SolveOutput::err(err),
        };
        finalize_solution(&ops, input, &specs, sol, &progress)
    }
}
