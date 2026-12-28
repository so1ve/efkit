use std::cmp::Ordering;

use rustc_hash::FxHashMap;

use crate::mask::OpMask;
use crate::physics::{EPS, RoomKind, RoomSpec, mfg_exp_per_eq_hour};
use crate::types::{Category, ObjectiveMode, ObjectiveWeights, RoomKey};

use super::{
    BestSolution, CenterCandidate, DijiangProblem, ParsedLock, RoomCandidate, SearchPass,
    StepGroup, StepRooms,
};

pub(super) struct SearchProgress {
    pub best: Option<BestSolution>,
    pub nodes_visited: u64,
    pub centers_evaluated: u32,
    pub search_complete: bool,
    pub max_nodes: u64,
}

#[derive(Clone, Copy)]
pub(super) struct ClueCompareConfig {
    pub speed_tol: f64,
    pub strong_snipe: bool,
}

pub(super) struct DfsContext<'a> {
    pub pass: &'a SearchPass<'a>,
    pub center: &'a CenterCandidate,
    pub spec_cands: &'a [Vec<Vec<RoomCandidate>>],
    pub step_ub: &'a [[f64; 3]],
    pub step_symmetric: &'a [bool],
    pub clue_cfg: ClueCompareConfig,
    pub clue_score_ub: f64,
}

impl<'a> DfsContext<'a> {
    #[inline]
    fn problem(&self) -> &'a DijiangProblem<'a> {
        self.pass.problem
    }

    #[inline]
    fn n_ops(&self) -> u32 {
        self.problem().ops.len() as u32
    }
}

struct DfsState<'a> {
    /// Stack of chosen (spec_idx, assist_pts, cand_idx) avoiding RoomCandidate clones in hot loop
    cur_picks: Vec<(usize, usize, usize)>,
    cur_scores: [f64; 4],
    progress: &'a mut SearchProgress,
}

#[derive(Clone, Copy)]
struct StepCursor {
    step: usize,
    used: OpMask,
    fillers_used: u32,
    assist_left: usize,
    cur_clue: f64,
}

#[derive(Clone, Copy)]
struct PairedChoice {
    sum_val: f64,
    p1: usize,
    p2: usize,
    fillers: u32,
    i1: usize,
    i2: usize,
    comb_mask: OpMask,
}

pub(super) fn compute_step_symmetry(
    step_groups: &[StepGroup],
    specs: &[RoomSpec],
    locks: &FxHashMap<RoomKey, ParsedLock>,
    spec_cands: &[Vec<Vec<RoomCandidate>>],
) -> Vec<bool> {
    step_groups
        .iter()
        .map(|group| {
            let StepRooms::Pair(s1, s2) = group.rooms else {
                return false;
            };
            let lock1 = locks.get(&specs[s1].key).cloned().unwrap_or_default();
            let lock2 = locks.get(&specs[s2].key).cloned().unwrap_or_default();
            paired_specs_are_symmetric(&specs[s1], &specs[s2], &lock1, &lock2)
                && room_candidate_buckets_equal(&spec_cands[s1], &spec_cands[s2])
        })
        .collect()
}

pub(super) fn compute_step_bounds(
    step_groups: &[StepGroup],
    spec_cands: &[Vec<Vec<RoomCandidate>>],
    specs: &[RoomSpec],
    max_assist: usize,
) -> (Vec<[f64; 3]>, f64) {
    let bucket_max =
        |bucket: &[RoomCandidate]| -> f64 { bucket.iter().map(|c| c.value).fold(0.0f64, f64::max) };
    let mut step_ub = vec![[0.0f64; 3]; step_groups.len()];
    for (ub_row, group) in step_ub.iter_mut().zip(step_groups.iter()) {
        for (a_left, ub_slot) in ub_row.iter_mut().enumerate().take(max_assist + 1) {
            *ub_slot = match group.rooms {
                StepRooms::Single(s_idx) => spec_cands[s_idx]
                    .iter()
                    .take(a_left + 1)
                    .map(|bucket| bucket_max(bucket))
                    .fold(0.0f64, f64::max),
                StepRooms::Pair(s1, s2) => {
                    let mut m = 0.0f64;
                    for (p1, b1) in spec_cands[s1].iter().enumerate().take(a_left + 1) {
                        let v1 = bucket_max(b1);
                        for b2 in spec_cands[s2].iter().take(a_left - p1 + 1) {
                            m = m.max(v1 + bucket_max(b2));
                        }
                    }
                    m
                }
            };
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

    (step_ub, clue_score_ub)
}

pub(super) fn search_center(
    ctx: &DfsContext<'_>,
    progress: &mut SearchProgress,
    max_assist: usize,
) {
    for (si, group) in ctx.problem().step_groups.iter().enumerate() {
        if ctx.step_ub[si][max_assist] < ctx.pass.min_cat_scores[group.priority_idx] {
            return;
        }
    }
    if let Some(inc) = progress.best.as_ref()
        && !can_beat_incumbent_for_center(ctx, inc, max_assist)
    {
        return;
    }

    let mut state = DfsState {
        cur_picks: Vec::with_capacity(ctx.spec_cands.len()),
        cur_scores: [0.0f64; 4],
        progress,
    };
    dfs(
        ctx,
        &mut state,
        StepCursor {
            step: 0,
            used: ctx.center.used,
            fillers_used: 0,
            assist_left: max_assist,
            cur_clue: 0.0,
        },
    );
}

fn can_beat_incumbent_for_center(
    ctx: &DfsContext<'_>,
    inc: &BestSolution,
    max_assist: usize,
) -> bool {
    let problem = ctx.problem();
    match problem.input.objective {
        ObjectiveMode::Lexicographic => {
            let Some(first) = problem.step_groups.first() else {
                return true;
            };
            if first.category == Category::Clue && ctx.clue_cfg.strong_snipe {
                return true;
            }
            let pi = first.priority_idx;
            let tol = if first.category == Category::Clue {
                inc.cat_scores[pi] * ctx.clue_cfg.speed_tol
            } else {
                1e-5
            };
            ctx.step_ub[0][max_assist] >= inc.cat_scores[pi] - tol - 1e-5
        }
        ObjectiveMode::Weighted => {
            let mut ub_scores = [0.0f64; 4];
            for (si, group) in problem.step_groups.iter().enumerate() {
                ub_scores[group.priority_idx] = ctx.step_ub[si][max_assist];
            }
            let w_ub = weighted_value(
                &ub_scores,
                &problem.priority,
                &problem.input.weights,
                ctx.clue_score_ub,
            );
            w_ub >= inc.weighted_score - 1e-5
        }
    }
}

fn dfs(ctx: &DfsContext<'_>, state: &mut DfsState<'_>, cur: StepCursor) {
    if state.progress.nodes_visited >= state.progress.max_nodes {
        state.progress.search_complete = false;
        return;
    }
    state.progress.nodes_visited += 1;

    let step_groups = ctx.problem().step_groups;
    if cur.step == step_groups.len() {
        maybe_update_best(ctx, state, cur.cur_clue);
        return;
    }

    if is_pruned_at_step(ctx, state, cur) {
        return;
    }

    let group = step_groups[cur.step];
    match group.rooms {
        StepRooms::Single(s_idx) => branch_single_room(ctx, state, cur, group, s_idx),
        StepRooms::Pair(s1, s2) => branch_paired_rooms(ctx, state, cur, group, s1, s2),
    }
}

fn maybe_update_best(ctx: &DfsContext<'_>, state: &mut DfsState<'_>, cur_clue: f64) {
    let problem = ctx.problem();
    for (i, &floor) in ctx.pass.min_cat_scores.iter().enumerate() {
        if state.cur_scores[i] < floor {
            return;
        }
    }
    if let Some((min_op, min_wp)) = ctx.pass.min_mfg_daily {
        let mut op_daily = 0.0;
        let mut wp_daily = 0.0;
        for &(si, pts, ci) in &state.cur_picks {
            let spec = &problem.specs[si];
            let val = ctx.spec_cands[si][pts][ci].value;
            match spec.category {
                Category::OpExp => op_daily += val * mfg_exp_per_eq_hour(spec.level),
                Category::WpExp => wp_daily += val * mfg_exp_per_eq_hour(spec.level),
                _ => {}
            }
        }
        if op_daily < min_op || wp_daily < min_wp {
            return;
        }
    }
    let w_score = weighted_value(
        &state.cur_scores,
        &problem.priority,
        &problem.input.weights,
        cur_clue,
    );
    let is_better = match state.progress.best.as_ref() {
        None => true,
        Some(inc) => match problem.input.objective {
            ObjectiveMode::Lexicographic => {
                compare_lex(
                    &state.cur_scores,
                    cur_clue,
                    &inc.cat_scores,
                    inc.clue_score,
                    &problem.priority,
                    ctx.clue_cfg,
                ) == Ordering::Greater
            }
            ObjectiveMode::Weighted => w_score > inc.weighted_score + 1e-6,
        },
    };
    if is_better {
        let picks = state
            .cur_picks
            .iter()
            .map(|&(si, pts, ci)| (si, ctx.spec_cands[si][pts][ci].clone()))
            .collect();
        state.progress.best = Some(BestSolution {
            center: ctx.center.clone(),
            picks,
            cat_scores: state.cur_scores,
            weighted_score: w_score,
            clue_score: cur_clue,
        });
    }
}

fn is_pruned_at_step(ctx: &DfsContext<'_>, state: &DfsState<'_>, cur: StepCursor) -> bool {
    let problem = ctx.problem();
    for (s, group) in problem.step_groups.iter().enumerate().skip(cur.step) {
        if ctx.step_ub[s][cur.assist_left] < ctx.pass.min_cat_scores[group.priority_idx] {
            return true;
        }
    }
    let Some(inc) = state.progress.best.as_ref() else {
        return false;
    };
    match problem.input.objective {
        ObjectiveMode::Lexicographic => {
            match compare_lex_prefix(ctx, cur.step, &state.cur_scores, cur.cur_clue, inc) {
                Ordering::Less => true,
                Ordering::Greater => false,
                Ordering::Equal => {
                    let group = problem.step_groups[cur.step];
                    let ub_ord = compare_lex_category(
                        group.category,
                        (ctx.step_ub[cur.step][cur.assist_left], ctx.clue_score_ub),
                        (inc.cat_scores[group.priority_idx], inc.clue_score),
                        ctx.clue_cfg,
                    );
                    ub_ord == Ordering::Less
                }
            }
        }
        ObjectiveMode::Weighted => {
            let mut rem_scores = state.cur_scores;
            for (s, group) in problem.step_groups.iter().enumerate().skip(cur.step) {
                rem_scores[group.priority_idx] = ctx.step_ub[s][cur.assist_left];
            }
            let ub_w = weighted_value(
                &rem_scores,
                &problem.priority,
                &problem.input.weights,
                ctx.clue_score_ub.max(cur.cur_clue),
            );
            ub_w <= inc.weighted_score + 1e-6
        }
    }
}

fn branch_single_room(
    ctx: &DfsContext<'_>,
    state: &mut DfsState<'_>,
    cur: StepCursor,
    group: StepGroup,
    s_idx: usize,
) {
    let cat = group.category;
    let pi = group.priority_idx;
    let n_ops = ctx.n_ops();

    // Try assist allocations in descending order of best candidate value (zero heap allocation).
    let mut assist_order = [0usize; 3];
    let n_assist = cur.assist_left + 1;
    for (i, slot) in assist_order.iter_mut().enumerate().take(n_assist) {
        *slot = i;
    }
    assist_order[..n_assist].sort_by(|&a, &b| {
        let va = ctx.spec_cands[s_idx][a]
            .first()
            .map(|c| c.value)
            .unwrap_or(-1.0);
        let vb = ctx.spec_cands[s_idx][b]
            .first()
            .map(|c| c.value)
            .unwrap_or(-1.0);
        vb.total_cmp(&va)
    });

    for &p in &assist_order[..n_assist] {
        let min_req = ctx.pass.min_cat_scores[pi];
        for (ci, cand) in ctx.spec_cands[s_idx][p].iter().enumerate() {
            if cand.value < min_req || cur.used.intersects(cand.used) {
                continue;
            }
            let new_used = cur.used | cand.used;
            let new_fill = cur.fillers_used + u32::from(cand.fill_a) + u32::from(cand.fill_b);
            if new_used.len() + new_fill > n_ops {
                continue;
            }

            let next_clue = if cat == Category::Clue {
                cand.clue_score
            } else {
                cur.cur_clue
            };
            if is_candidate_lex_pruned(ctx, state, cur, group, cand.value, next_clue) {
                continue;
            }

            state.cur_scores[pi] = cand.value;
            state.cur_picks.push((s_idx, p, ci));
            dfs(
                ctx,
                state,
                StepCursor {
                    step: cur.step + 1,
                    used: new_used,
                    fillers_used: new_fill,
                    assist_left: cur.assist_left - p,
                    cur_clue: next_clue,
                },
            );
            state.cur_picks.pop();
            state.cur_scores[pi] = 0.0;
        }
    }
}

fn collect_pareto_pairs(
    ctx: &DfsContext<'_>,
    cur: StepCursor,
    s1: usize,
    s2: usize,
    min_req: f64,
) -> Vec<PairedChoice> {
    let use_symmetry = ctx.step_symmetric[cur.step];
    let n_ops = ctx.n_ops();
    let mut pairs: Vec<PairedChoice> = Vec::new();
    let mut best_sum_seen = -1.0f64;

    for p1 in 0..=cur.assist_left {
        for p2 in 0..=(cur.assist_left - p1) {
            let list1 = &ctx.spec_cands[s1][p1];
            let list2 = &ctx.spec_cands[s2][p2];
            if list1.is_empty() || list2.is_empty() {
                continue;
            }
            let max2 = list2[0].value;
            for (i1, c1) in list1.iter().enumerate() {
                if c1.value + max2 < min_req {
                    break;
                }
                if best_sum_seen > 0.0 && c1.value + max2 < best_sum_seen - 12.0 {
                    break;
                }
                if cur.used.intersects(c1.used) {
                    continue;
                }
                let u1 = cur.used | c1.used;
                let start2 = if use_symmetry && p1 == p2 { i1 } else { 0 };
                for (offset, c2) in list2[start2..].iter().enumerate() {
                    let sum_val = c1.value + c2.value;
                    if sum_val < min_req {
                        break;
                    }
                    if best_sum_seen > 0.0 && sum_val < best_sum_seen - 12.0 {
                        break;
                    }
                    if u1.intersects(c2.used) {
                        continue;
                    }
                    let u2 = u1 | c2.used;
                    let fillers = cur.fillers_used
                        + u32::from(c1.fill_a)
                        + u32::from(c1.fill_b)
                        + u32::from(c2.fill_a)
                        + u32::from(c2.fill_b);
                    if u2.len() + fillers > n_ops {
                        continue;
                    }
                    if sum_val > best_sum_seen {
                        best_sum_seen = sum_val;
                    }
                    pairs.push(PairedChoice {
                        sum_val,
                        p1,
                        p2,
                        fillers,
                        i1,
                        i2: start2 + offset,
                        comb_mask: c1.used | c2.used,
                    });
                }
            }
        }
    }

    pairs.sort_by(|a, b| b.sum_val.total_cmp(&a.sum_val));
    let mut kept_pairs: Vec<PairedChoice> = Vec::new();
    for item in pairs {
        let comb_pts = item.p1 + item.p2;
        let item_total = item.comb_mask.len() + item.fillers;
        if kept_pairs.iter().any(|k| {
            k.comb_mask.is_subset_of(item.comb_mask)
                && (k.p1 + k.p2) <= comb_pts
                && k.comb_mask.len() + k.fillers <= item_total
                && k.sum_val >= item.sum_val - 1e-5
        }) {
            continue;
        }
        kept_pairs.push(item);
        if kept_pairs.len() >= 80 {
            break;
        }
    }
    kept_pairs
}

fn branch_paired_rooms(
    ctx: &DfsContext<'_>,
    state: &mut DfsState<'_>,
    cur: StepCursor,
    group: StepGroup,
    s1: usize,
    s2: usize,
) {
    let pi = group.priority_idx;
    let kept_pairs = collect_pareto_pairs(ctx, cur, s1, s2, ctx.pass.min_cat_scores[pi]);
    for item in kept_pairs {
        if is_candidate_lex_pruned(ctx, state, cur, group, item.sum_val, cur.cur_clue) {
            continue;
        }
        let u2 = cur.used | item.comb_mask;
        state.cur_scores[pi] = item.sum_val;
        state.cur_picks.push((s1, item.p1, item.i1));
        state.cur_picks.push((s2, item.p2, item.i2));
        dfs(
            ctx,
            state,
            StepCursor {
                step: cur.step + 1,
                used: u2,
                fillers_used: item.fillers,
                assist_left: cur.assist_left - item.p1 - item.p2,
                cur_clue: cur.cur_clue,
            },
        );
        state.cur_picks.pop();
        state.cur_picks.pop();
        state.cur_scores[pi] = 0.0;
    }
}

fn is_candidate_lex_pruned(
    ctx: &DfsContext<'_>,
    state: &DfsState<'_>,
    cur: StepCursor,
    group: StepGroup,
    cand_val: f64,
    cand_clue: f64,
) -> bool {
    if ctx.problem().input.objective != ObjectiveMode::Lexicographic {
        return false;
    }
    let Some(inc) = state.progress.best.as_ref() else {
        return false;
    };
    let pref_ord = compare_lex_prefix(ctx, cur.step, &state.cur_scores, cur.cur_clue, inc);
    pref_ord == Ordering::Equal
        && compare_lex_category(
            group.category,
            (cand_val, cand_clue),
            (inc.cat_scores[group.priority_idx], inc.clue_score),
            ctx.clue_cfg,
        ) == Ordering::Less
}

fn compare_lex_category(
    cat: Category,
    a: (f64, f64),
    b: (f64, f64),
    cfg: ClueCompareConfig,
) -> Ordering {
    let (va, a_clue) = a;
    let (vb, b_clue) = b;
    if cat == Category::Clue && cfg.strong_snipe {
        if (a_clue - b_clue).abs() > 1e-3 {
            return a_clue.total_cmp(&b_clue);
        }
        if (va - vb).abs() > 1e-5 {
            return va.total_cmp(&vb);
        }
        return Ordering::Equal;
    }
    let tol = if cat == Category::Clue && cfg.speed_tol > EPS {
        va.max(vb) * cfg.speed_tol
    } else {
        1e-5
    };
    if (va - vb).abs() > tol {
        return va.total_cmp(&vb);
    }
    if cat == Category::Clue && (a_clue - b_clue).abs() > 1e-4 {
        return a_clue.total_cmp(&b_clue);
    }
    Ordering::Equal
}

fn compare_lex_prefix(
    ctx: &DfsContext<'_>,
    step: usize,
    cur_scores: &[f64; 4],
    cur_clue: f64,
    inc: &BestSolution,
) -> Ordering {
    for prev in &ctx.problem().step_groups[..step] {
        let ord = compare_lex_category(
            prev.category,
            (cur_scores[prev.priority_idx], cur_clue),
            (inc.cat_scores[prev.priority_idx], inc.clue_score),
            ctx.clue_cfg,
        );
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

fn compare_lex(
    a_scores: &[f64; 4],
    a_clue: f64,
    b_scores: &[f64; 4],
    b_clue: f64,
    priority: &[Category; 4],
    cfg: ClueCompareConfig,
) -> Ordering {
    for (i, &cat) in priority.iter().enumerate() {
        let ord = compare_lex_category(cat, (a_scores[i], a_clue), (b_scores[i], b_clue), cfg);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a_clue.total_cmp(&b_clue)
}

fn weighted_value(
    cat_scores: &[f64; 4],
    priority: &[Category; 4],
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
        let scale = match cat {
            Category::Clue | Category::OpExp | Category::WpExp => 1.0,
            Category::Grow => 0.25,
        };
        total += w * scale * cat_scores[i];
    }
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
