mod consumables;
mod context;
mod eval;
mod finalize;
mod lns;
mod loadout_opt;
pub mod prefix_tape;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatSolveRequest, CombatSolveResponse,
    GearScope, InstructionActionKind, ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode,
    SlotLoadoutInput, TierKey, TierSolutionReport,
};
use crate::par_map;
use crate::plan::beam::SynthesizedProgram;
use crate::report::replay::replay_combat;

use self::context::SolveContext;
use self::eval::{
    DeepFinalistJob, FastScreenJob, eval_beam_spec, eval_deep_finalist, eval_fast_screen,
    eval_pinned_hypothesis,
};
use self::finalize::{
    ALL_TIERS, ProgSigKey, WinningNative, build_final_tier_report, is_clean_report, is_valid_clean,
};
use self::loadout_opt::LoadoutScore;

#[derive(Clone)]
struct ScreenedCandidate {
    clean: bool,
    repeatable: bool,
    is_primary_ctrl: bool,
    is_periodic: bool,
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

impl ScreenedCandidate {
    fn is_ready(&self) -> bool {
        self.clean && self.repeatable
    }

    fn has_pre_burst(&self) -> bool {
        self.program
            .iter()
            .any(|p| p.section != crate::api::SectionKind::BurstPayoff)
    }

    fn same_pre_burst(&self, other: &Self) -> bool {
        let pre_burst = |p: &&ProgramInstruction| p.section != crate::api::SectionKind::BurstPayoff;
        self.program
            .iter()
            .filter(pre_burst)
            .eq(other.program.iter().filter(pre_burst))
    }

    fn program_key(&self) -> ProgSigKey {
        ProgSigKey::new(self.hyp_idx, self.ctrl_slot, self.program.clone())
    }
}

#[derive(Default)]
struct BeamCandidates {
    branches: FxHashMap<(usize, u8), BeamBranch>,
}

#[derive(Clone)]
struct BeamBranch {
    shared: Vec<SynthesizedProgram>,
    easy: Vec<SynthesizedProgram>,
}

#[derive(Clone)]
struct FastScreenEntry {
    program: Vec<ProgramInstruction>,
    score: f64,
    clean: bool,
    repeatable: bool,
    countered: bool,
    used_alt_weapon: bool,
    charge_repeat_count: u8,
    has_tail_variation: bool,
}

type FastScreenCache = FxHashMap<(ProgSigKey, TierKey), FastScreenEntry>;

#[derive(Default)]
struct ReusableSearch {
    fast_screen: FxHashMap<(ProgSigKey, TierKey), FastScreenEntry>,
    deep_finalists: FxHashMap<(ProgSigKey, TierKey), WinningNative>,
}

struct TierSearch<'a> {
    beams: &'a BeamCandidates,
    sims_evaluated: u32,
    fast_screen_cache: FastScreenCache,
    reuse: Option<&'a ReusableSearch>,
}

struct TierSolveResult {
    winners: Vec<WinningNative>,
    pre_weapon_winners: Option<Vec<WinningNative>>,
    fast_screen_cache: FastScreenCache,
    deep_finalists: Vec<(TierKey, ProgSigKey, WinningNative)>,
    used_alt_weapon_before_polish: bool,
}

pub(super) fn loadout_inputs_eq(a: &[SlotLoadoutInput], b: &[SlotLoadoutInput]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(sa, sb)| {
            sa.weapon_id == sb.weapon_id
                && sa.equip_ids == sb.equip_ids
                && sa.tactical_item_id == sb.tactical_item_id
                && sa.prebattle_potion_id == sb.prebattle_potion_id
        })
}

fn same_beam_hypothesis(a: &SolveContext<'_>, ai: usize, b: &SolveContext<'_>, bi: usize) -> bool {
    let (ha, hb) = (&a.hypotheses[ai], &b.hypotheses[bi]);
    let (pa, pb) = (&a.prepared_hyps[ai], &b.prepared_hyps[bi]);
    let env_eq = |x: [crate::build::domain::SlotChargeEnvelope; 4],
                  y: [crate::build::domain::SlotChargeEnvelope; 4]| {
        x.iter().zip(y).all(|(p, q)| {
            (p.free_0chg_eff - q.free_0chg_eff).abs() < 1e-12
                && (p.max_eff - q.max_eff).abs() < 1e-12
                && (p.max_3pc_eff - q.max_3pc_eff).abs() < 1e-12
        })
    };
    let tactical_eq = match (&pa.tactical_seed_inputs, &pb.tactical_seed_inputs) {
        (Some(xa), Some(xb)) => loadout_inputs_eq(xa, xb),
        (None, None) => true,
        _ => false,
    };
    ha.stances == hb.stances
        && ha.roles == hb.roles
        && loadout_inputs_eq(&ha.seed_inputs, &hb.seed_inputs)
        && tactical_eq
        && env_eq(pa.envelopes, pb.envelopes)
        && env_eq(
            eval::beam_envelopes(a, ai, TierKey::Limit),
            eval::beam_envelopes(b, bi, TierKey::Limit),
        )
        && env_eq(
            eval::beam_envelopes(a, ai, TierKey::Easy),
            eval::beam_envelopes(b, bi, TierKey::Easy),
        )
}

/// Full gear/weapon search-space equivalence required before reusing loadout
/// screening/finalist results or skipping an incumbent KeepWeapons solve.
fn same_loadout_hypothesis(
    a: &SolveContext<'_>,
    ai: usize,
    b: &SolveContext<'_>,
    bi: usize,
) -> bool {
    same_beam_hypothesis(a, ai, b, bi) && a.hypotheses[ai].same_weapon_family(&b.hypotheses[bi])
}

impl BeamCandidates {
    fn search(ctx: &SolveContext<'_>) -> Self {
        Self::search_reusing(ctx, None)
    }

    fn search_reusing(
        ctx: &SolveContext<'_>,
        reuse: Option<(&SolveContext<'_>, &BeamCandidates)>,
    ) -> Self {
        let mut jobs = Vec::new();
        let mut seen = FxHashSet::default();
        let mut job_seen = FxHashSet::default();
        for (idx, hyp) in ctx.hypotheses.iter().enumerate() {
            if !seen.insert(hyp.beam_identity()) {
                continue;
            }
            let prep = &ctx.prepared_hyps[idx];
            let mut controllers = Vec::new();
            for &ctrl in &prep.ctrl_candidates {
                // Prefer the role assignment within the SAME weapon-role family
                // that lets this controller fund its own burst.
                let hyp_idx = if prep.seed_squad[ctrl as usize].role == ResolvedRole::PrimaryCore {
                    idx
                } else {
                    ctx.hypotheses
                        .iter()
                        .enumerate()
                        .find(|(i, h)| {
                            h.same_weapon_family(hyp)
                                && ctx.prepared_hyps[*i].seed_squad[ctrl as usize].role
                                    == ResolvedRole::PrimaryCore
                        })
                        .map_or(idx, |(i, _)| i)
                };
                let sq = &ctx.prepared_hyps[hyp_idx].seed_squad;
                let primary = sq[ctrl as usize].role == ResolvedRole::PrimaryCore;
                let score = if prep.ctrl_candidates.len() == 1 {
                    0.0
                } else {
                    crate::plan::beam::controller_probe(
                        sq,
                        &ctx.req.target,
                        ctrl,
                        ctx.req.gear_scope == GearScope::LockedOnly,
                    )
                };
                let controls_field =
                    ctx.squad_template.ult_profiles_for(sq, ctrl)[ctrl as usize].plunge_field;
                controllers.push((hyp_idx, ctrl, primary, score, controls_field));
            }
            controllers.sort_by(|a, b| b.3.total_cmp(&a.3));
            // A short cold-start probe misses late payoffs (M3). Always keep
            // every PrimaryCore and plunge-field controller without letting
            // them evict the top probed candidates, plus keep a wider slice in
            // LockedOnly where gear search is skipped.
            let limit = if ctx.req.gear_scope == GearScope::LockedOnly
                || !prep
                    .seed_squad
                    .iter()
                    .any(|s| s.role == ResolvedRole::PureSupport)
            {
                3
            } else {
                2
            };
            for (_, (i, ctrl, ..)) in controllers.into_iter().enumerate().filter(
                |(rank, (_, _, primary, _, controls_field))| {
                    *rank < limit || *primary || *controls_field
                },
            ) {
                if job_seen.insert((i, ctrl)) {
                    jobs.push((i, ctrl));
                }
            }
        }
        let mut branches = FxHashMap::default();
        let mut to_run = Vec::new();
        for &(hyp_idx, ctrl_slot) in &jobs {
            if let Some((prev_ctx, prev_beams)) = reuse
                && let Some(branch) = prev_beams.branches.iter().find_map(|(&(pi, pc), br)| {
                    (pc == ctrl_slot && same_beam_hypothesis(prev_ctx, pi, ctx, hyp_idx))
                        .then_some(br)
                })
            {
                branches.insert((hyp_idx, ctrl_slot), branch.clone());
            } else {
                to_run.push((hyp_idx, ctrl_slot));
            }
        }
        let results = par_map(&to_run, |&(hyp_idx, ctrl_slot)| {
            let shared = eval_beam_spec(ctx, hyp_idx, ctrl_slot, TierKey::Limit);
            let easy = if ctx.req.scenario == ScenarioMode::Sustained {
                eval_beam_spec(ctx, hyp_idx, ctrl_slot, TierKey::Easy)
            } else {
                Vec::new()
            };
            BeamBranch { shared, easy }
        });
        branches.extend(to_run.into_iter().zip(results));
        Self { branches }
    }

    fn candidates_for(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
    ) -> Vec<&SynthesizedProgram> {
        let Some(branch) = self.branches.get(&(hyp_idx, ctrl_slot)) else {
            return Vec::new();
        };
        let mut candidates = Vec::with_capacity(branch.easy.len() + branch.shared.len());
        if tier == TierKey::Easy && ctx.req.scenario == ScenarioMode::Sustained {
            // Keep both periodic Easy candidates and clean shared/non-periodic
            // candidates competing on real Easy execution-burden metrics instead
            // of globally banning non-isomorphic routes across branches.
            candidates.extend(&branch.easy);
            candidates.extend(&branch.shared);
        } else {
            candidates.extend(&branch.shared);
            candidates.extend(&branch.easy);
        }
        candidates
    }
}

impl TierSearch<'_> {
    fn ensure_fast_screen_for_tiers(
        &mut self,
        ctx: &SolveContext<'_>,
        tiers: &[TierKey],
        exhaustive: bool,
    ) {
        let mut to_eval = Vec::new();
        for &tier in tiers {
            let mut jobs: Vec<(FastScreenJob, bool)> = Vec::new();
            let mut queued: FxHashSet<ProgSigKey> = FxHashSet::default();
            for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    for cand in self.beams.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                        let skey = ProgSigKey::new(hyp_idx, ctrl_slot, cand.program.clone());
                        if self.fast_screen_cache.contains_key(&(skey.clone(), tier)) {
                            continue;
                        }
                        if queued.insert(skey.clone()) {
                            let is_periodic = finalize::is_isomorphic_easy_loop(
                                &cand.program,
                                cand.charge_repeat_count,
                                cand.has_tail_variation,
                            );
                            jobs.push((
                                FastScreenJob {
                                    beam_score: cand.eval_score,
                                    skey,
                                    tier,
                                },
                                is_periodic,
                            ));
                        }
                    }
                }
            }
            if jobs.is_empty() {
                continue;
            }
            // All controllers and tactical branches have already run a real
            // beam. Adapt the best trajectories globally plus each branch's
            // best before spending the remaining gear search on an infeasible tier.
            if !exhaustive
                && (ctx.req.gear_scope != GearScope::LockedOnly || ctx.req.auto_consumables)
            {
                jobs.sort_by(|a, b| b.0.beam_score.total_cmp(&a.0.beam_score));
                if tier == TierKey::Easy && ctx.req.scenario == ScenarioMode::Sustained {
                    // Preserve independent screening budgets for periodic and
                    // non-periodic Easy candidates so neither starves the other.
                    let mut counts: FxHashMap<(u8, u8, bool), usize> = FxHashMap::default();
                    let mut seen_branch_ctrl = FxHashSet::default();
                    let mut rank_periodic = 0usize;
                    let mut rank_non_periodic = 0usize;
                    let top_periodic = jobs
                        .iter()
                        .find(|(_, per)| *per)
                        .map_or(0.0, |(j, _)| j.beam_score);
                    let top_non_periodic = jobs
                        .iter()
                        .find(|(_, per)| !*per)
                        .map_or(0.0, |(j, _)| j.beam_score);
                    let lead_periodic = jobs
                        .iter()
                        .find(|(_, per)| *per)
                        .map(|(j, _)| (j.skey.hyp_idx, j.skey.ctrl_slot));
                    let lead_non_periodic = jobs
                        .iter()
                        .find(|(_, per)| !*per)
                        .map(|(j, _)| (j.skey.hyp_idx, j.skey.ctrl_slot));
                    let (p_global, p_lead, p_prim, np_global, np_lead, np_prim) =
                        if ctx.req.auto_consumables {
                            (4, 5, 3, 4, 5, 2)
                        } else {
                            (6, 10, 6, 4, 8, 4)
                        };
                    jobs.retain(|(job, is_periodic)| {
                        let pair = (job.skey.hyp_idx, job.skey.ctrl_slot);
                        let count = counts.entry((pair.0, pair.1, *is_periodic)).or_insert(0);
                        *count += 1;
                        let hyp = &ctx.hypotheses[pair.0 as usize];
                        let prep = &ctx.prepared_hyps[pair.0 as usize];
                        let ctrl = &prep.seed_squad[pair.1 as usize];
                        let first_for_branch =
                            seen_branch_ctrl.insert((hyp.beam_identity(), pair.1, *is_periodic));
                        let (rank, top_score, leading, global_cap, lead_cap, prim_cap) =
                            if *is_periodic {
                                rank_periodic += 1;
                                (
                                    rank_periodic,
                                    top_periodic,
                                    lead_periodic,
                                    p_global,
                                    p_lead,
                                    p_prim,
                                )
                            } else {
                                rank_non_periodic += 1;
                                (
                                    rank_non_periodic,
                                    top_non_periodic,
                                    lead_non_periodic,
                                    np_global,
                                    np_lead,
                                    np_prim,
                                )
                            };
                        let keep_branch_seed = if ctx.req.auto_consumables {
                            first_for_branch
                                && (prep.ctrl_candidates.len() == 1
                                    || (ctrl.role == ResolvedRole::PrimaryCore
                                        && job.beam_score >= top_score * 0.88)
                                    || job.beam_score >= top_score * 0.93)
                        } else if ctrl.role != ResolvedRole::PureSupport {
                            *count <= 2
                        } else {
                            *count == 1
                        };
                        keep_branch_seed
                            || rank <= global_cap
                            || (Some(pair) == leading && *count <= lead_cap)
                            || (!ctx.req.auto_consumables
                                && ctrl.role == ResolvedRole::PrimaryCore
                                && *count <= prim_cap)
                            || (ctx.req.auto_consumables
                                && first_for_branch
                                && ctrl.role == ResolvedRole::PrimaryCore
                                && *count <= prim_cap
                                && job.beam_score >= top_score * 0.88)
                    });
                    if ctx.req.auto_consumables && jobs.len() > 14 {
                        let mut kept_p = 0usize;
                        let mut kept_np = 0usize;
                        jobs.retain(|(_, is_periodic)| {
                            if *is_periodic {
                                kept_p += 1;
                                kept_p <= 8
                            } else {
                                kept_np += 1;
                                kept_np <= 6
                            }
                        });
                    }
                } else {
                    let mut counts = FxHashMap::default();
                    let mut seen_branch_ctrl = FxHashSet::default();
                    let top_beam_score = jobs[0].0.beam_score;
                    let leading_pair = (jobs[0].0.skey.hyp_idx, jobs[0].0.skey.ctrl_slot);
                    let mut rank = 0;
                    let (top_global, lead_cap, prim_cap) = if ctx.req.auto_consumables {
                        (6, 9, 4)
                    } else {
                        (8, 16, 8)
                    };
                    jobs.retain(|(job, _)| {
                        rank += 1;
                        let pair = (job.skey.hyp_idx, job.skey.ctrl_slot);
                        let count = counts.entry(pair).or_insert(0);
                        *count += 1;
                        let hyp = &ctx.hypotheses[pair.0 as usize];
                        let prep = &ctx.prepared_hyps[pair.0 as usize];
                        let ctrl = &prep.seed_squad[pair.1 as usize];
                        let first_for_branch =
                            seen_branch_ctrl.insert((hyp.beam_identity(), pair.1));
                        let keep_branch_seed = if ctx.req.auto_consumables
                            && ctx.req.scenario == ScenarioMode::Sustained
                        {
                            first_for_branch
                                && (prep.ctrl_candidates.len() == 1
                                    || (ctrl.role == ResolvedRole::PrimaryCore
                                        && job.beam_score >= top_beam_score * 0.88)
                                    || job.beam_score >= top_beam_score * 0.93)
                        } else if tier == TierKey::Limit
                            && ctx.req.gear_scope == GearScope::LockedOnly
                        {
                            *count <= 3
                        } else {
                            *count == 1
                        };
                        keep_branch_seed
                            || rank <= top_global
                            || (pair == leading_pair && *count <= lead_cap)
                            || (!ctx.req.auto_consumables
                                && ctrl.role == ResolvedRole::PrimaryCore
                                && *count <= prim_cap)
                            || (ctx.req.auto_consumables
                                && first_for_branch
                                && ctrl.role == ResolvedRole::PrimaryCore
                                && *count <= prim_cap
                                && job.beam_score >= top_beam_score * 0.88)
                    });
                    if ctx.req.auto_consumables
                        && ctx.req.scenario == ScenarioMode::Sustained
                        && jobs.len() > 12
                    {
                        jobs.truncate(12);
                    }
                }
            }
            for (job, _) in jobs {
                if let Some(cached) = self
                    .reuse
                    .and_then(|reuse| reuse.fast_screen.get(&(job.skey.clone(), job.tier)))
                {
                    self.fast_screen_cache
                        .entry((job.skey, job.tier))
                        .or_insert_with(|| cached.clone());
                } else {
                    to_eval.push(job);
                }
            }
        }
        if to_eval.is_empty() {
            return;
        }
        let outcomes = par_map(&to_eval, |job| eval_fast_screen(ctx, job));
        for out in outcomes {
            self.sims_evaluated += out.sims;
            self.fast_screen_cache
                .entry((out.skey, out.tier))
                .or_insert(FastScreenEntry {
                    program: out.program,
                    score: out.score,
                    clean: out.clean,
                    repeatable: out.repeatable,
                    countered: out.countered,
                    used_alt_weapon: out.used_alt_weapon,
                    charge_repeat_count: out.charge_repeat_count,
                    has_tail_variation: out.has_tail_variation,
                });
        }
    }

    fn rank_screened_for_tier(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
    ) -> Vec<ScreenedCandidate> {
        let req = ctx.req;
        let mut global_screened = Vec::new();

        for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
            for &ctrl_slot in &prep.ctrl_candidates {
                for cand in self.beams.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                    let skey = ProgSigKey::new(hyp_idx, ctrl_slot, cand.program.clone());
                    let Some(entry) = self.fast_screen_cache.get(&(skey, tier)) else {
                        continue;
                    };
                    let ad_prog = &entry.program;
                    let ad_dps = entry.score;
                    let clean = entry.clean;
                    let countered = entry.countered;
                    let presses = ad_prog
                        .iter()
                        .filter(|p| p.action != InstructionActionKind::Hold)
                        .count() as u32;
                    let explicit_sub_ults = req
                        .squad
                        .iter()
                        .enumerate()
                        .take(4)
                        .filter(|(si, inp)| {
                            inp.role_intent == RoleIntent::SubCore
                                && ad_prog
                                    .iter()
                                    .any(|p| p.slot as usize == *si && p.is_base_ult())
                        })
                        .count();
                    let ranked_dps = finalize::preference_score(
                        ad_dps * finalize::explicit_subcore_multiplier(tier, explicit_sub_ults),
                        cand.preferred_count,
                    );
                    let is_periodic = finalize::is_isomorphic_easy_loop(
                        ad_prog,
                        entry.charge_repeat_count,
                        entry.has_tail_variation,
                    );
                    let tier_weighted = if tier == TierKey::Easy
                        && req.scenario == ScenarioMode::Sustained
                    {
                        let has_core = prep
                            .seed_squad
                            .iter()
                            .any(|s| s.role != ResolvedRole::PureSupport);
                        let ctrl_is_pure_support_uncountered = has_core
                            && !countered
                            && req.pinned_main_control.is_none()
                            && prep.seed_squad[ctrl_slot as usize].role
                                == ResolvedRole::PureSupport;
                        let uncast_sub = prep
                            .seed_squad
                            .iter()
                            .filter(|s| {
                                (s.role == ResolvedRole::SubCore
                                    || s.kit.build_profile().can_flex_to_core)
                                    && !ad_prog.iter().any(|p| p.slot == s.slot && p.is_base_ult())
                            })
                            .count();
                        ranked_dps
                            * finalize::easy_sustained_tier_multiplier(
                                ad_prog,
                                entry.charge_repeat_count,
                                entry.has_tail_variation,
                                ctrl_is_pure_support_uncountered,
                                uncast_sub,
                            )
                    } else {
                        ranked_dps
                    };
                    let rank_val =
                        finalize::apply_tier_press_cost(tier, req.scenario, tier_weighted, presses);
                    global_screened.push(ScreenedCandidate {
                        clean,
                        repeatable: entry.repeatable,
                        is_primary_ctrl: prep.seed_squad[ctrl_slot as usize].role
                            == ResolvedRole::PrimaryCore,
                        is_periodic,
                        rank_val,
                        hyp_idx,
                        ctrl_slot,
                        program: ad_prog.clone(),
                    });
                }
            }
        }
        global_screened.sort_by(|a, b| b.rank_val.total_cmp(&a.rank_val));
        let mut seen = FxHashSet::default();
        global_screened.retain(|c| seen.insert(c.program_key()));
        global_screened
    }

    /// Select finalists from the deduplicated `rank_val`-sorted screening table:
    /// 1. Slot 0 is always the top-ranked screened route.
    /// 2. Easy Sustained preserves competition between periodic and non-periodic
    ///    candidates; Standard and Easy keep a clean & repeatable anchor.
    /// 3. Remaining slots balance controller competition and pre-burst prefix
    ///    diversity, plus ensure every competitive distinct weapon-role family
    ///    receives at least one deep finalist slot.
    fn finalists(&self, ctx: &SolveContext<'_>, tier: TierKey) -> Vec<ScreenedCandidate> {
        let ranked = self.rank_screened_for_tier(ctx, tier);
        if ranked.is_empty() {
            return Vec::new();
        }
        let top = &ranked[0];
        let has_competing_limit_ctrl = tier == TierKey::Limit
            && ranked
                .iter()
                .skip(1)
                .any(|c| c.ctrl_slot != top.ctrl_slot && c.rank_val >= top.rank_val * 0.85);
        let limit = if tier == TierKey::Limit && !has_competing_limit_ctrl {
            2
        } else {
            3
        }
        .min(ranked.len());

        let mut chosen: Vec<usize> = Vec::with_capacity(limit + 2);
        chosen.push(0);

        let find_next = |chosen: &[usize], pred: &dyn Fn(&ScreenedCandidate) -> bool| {
            ranked
                .iter()
                .enumerate()
                .position(|(i, c)| !chosen.contains(&i) && pred(c))
        };
        let distinct_loop = |chosen: &[usize], c: &ScreenedCandidate| {
            chosen
                .iter()
                .all(|&j| !ranked[j].has_pre_burst() || !ranked[j].same_pre_burst(c))
        };
        let find_ready_anchor = |chosen: &[usize]| {
            find_next(chosen, &|c| c.is_ready() && distinct_loop(chosen, c))
                .or_else(|| find_next(chosen, &ScreenedCandidate::is_ready))
        };

        // Slot 1: in Easy Sustained preserve periodic/non-periodic competition;
        // otherwise preserve controller competition (for both Standard and Limit)
        // or a ready anchor.
        if chosen.len() < limit {
            let need_slot1_ready = limit == 2 && tier == TierKey::Standard && !top.is_ready();
            let slot1 = if need_slot1_ready {
                find_ready_anchor(&chosen)
            } else if tier == TierKey::Easy && ctx.req.scenario == ScenarioMode::Sustained {
                if !top.is_periodic {
                    find_next(&chosen, &|c| {
                        c.is_ready() && c.is_periodic && c.rank_val >= top.rank_val * 0.85
                    })
                } else {
                    find_next(&chosen, &|c| {
                        c.is_ready() && !c.is_periodic && c.rank_val >= top.rank_val * 0.90
                    })
                }
            } else if !top.is_primary_ctrl {
                find_next(&chosen, &|c| {
                    c.is_primary_ctrl && c.rank_val >= top.rank_val * 0.90
                })
            } else {
                None
            }
            .or_else(|| {
                (matches!(tier, TierKey::Standard | TierKey::Limit)
                    && ctx.req.scenario == ScenarioMode::Sustained
                    && !need_slot1_ready)
                    .then(|| {
                        find_next(&chosen, &|c| {
                            c.ctrl_slot != top.ctrl_slot && c.rank_val >= top.rank_val * 0.85
                        })
                    })
                    .flatten()
            })
            .or_else(|| find_next(&chosen, &|_| true));
            if let Some(idx) = slot1 {
                chosen.push(idx);
            }
        }

        // Slot 2 (`limit == 3`): clean repeatable anchor if neither top-2 is ready;
        // in Limit prioritize an uncovered competing controller within 85% before
        // pre-burst prefix diversity; in Easy Sustained also allow a competing
        // controller (within 80%) when Slots 0-1 share a controller.
        if chosen.len() < limit {
            let need_ready = !chosen.iter().any(|&i| ranked[i].is_ready());
            let default_next = find_next(&chosen, &|_| true);
            let duplicates_loop = top.has_pre_burst()
                && (chosen
                    .get(1)
                    .is_some_and(|&j| top.same_pre_burst(&ranked[j]))
                    || (top.is_primary_ctrl
                        && default_next.is_some_and(|idx| !distinct_loop(&chosen, &ranked[idx]))));
            let slot2 = if need_ready {
                find_ready_anchor(&chosen)
            } else if tier == TierKey::Limit {
                find_next(&chosen, &|c| {
                    c.rank_val >= top.rank_val * 0.85
                        && !chosen.iter().any(|&j| ranked[j].ctrl_slot == c.ctrl_slot)
                })
                .or_else(|| {
                    if duplicates_loop {
                        find_next(&chosen, &|c| c.is_ready() && distinct_loop(&chosen, c))
                            .or_else(|| find_next(&chosen, &|c| distinct_loop(&chosen, c)))
                    } else {
                        default_next
                    }
                })
            } else if tier == TierKey::Easy
                && ctx.req.scenario == ScenarioMode::Sustained
                && chosen.iter().all(|&j| ranked[j].ctrl_slot == top.ctrl_slot)
            {
                find_next(&chosen, &|c| {
                    c.ctrl_slot != top.ctrl_slot
                        && c.is_periodic
                        && c.rank_val >= top.rank_val * 0.80
                })
                .or_else(|| {
                    find_next(&chosen, &|c| {
                        c.ctrl_slot != top.ctrl_slot && c.rank_val >= top.rank_val * 0.80
                    })
                })
                .or(default_next)
            } else if duplicates_loop {
                find_next(&chosen, &|c| c.is_ready() && distinct_loop(&chosen, c))
                    .or_else(|| find_next(&chosen, &|c| distinct_loop(&chosen, c)))
            } else {
                default_next
            }
            .or(default_next);
            if let Some(idx) = slot2 {
                chosen.push(idx);
            }
        }

        // If a competing controller chosen in Limit is not yet clean+repeatable,
        // also include its best ready (or periodic) anchor within 80% of top so
        // an unrepeatable seed cannot starve that controller of a valid route.
        if tier == TierKey::Limit
            && ctx.req.scenario == ScenarioMode::Sustained
            && let Some(&alt_idx) = chosen
                .iter()
                .find(|&&i| ranked[i].ctrl_slot != top.ctrl_slot)
            && !ranked[alt_idx].is_ready()
        {
            let alt_ctrl = ranked[alt_idx].ctrl_slot;
            let alt_anchor = find_next(&chosen, &|c| {
                c.ctrl_slot == alt_ctrl && c.is_ready() && c.rank_val >= top.rank_val * 0.80
            })
            .or_else(|| {
                find_next(&chosen, &|c| {
                    c.ctrl_slot == alt_ctrl && c.is_periodic && c.rank_val >= top.rank_val * 0.80
                })
            });
            if let Some(idx) = alt_anchor {
                chosen.push(idx);
            }
        }

        // Ensure competitive distinct weapon-role families (e.g. flex-to-core
        // vs support weapon branch) each receive a deep-evaluated finalist.
        let max_with_families = (chosen.len().max(limit) + 2).min(ranked.len());
        if chosen.len() < max_with_families {
            let mut covered_families: FxHashSet<_> = chosen
                .iter()
                .map(|&i| ctx.hypotheses[ranked[i].hyp_idx].weapon_family())
                .collect();
            for (i, cand) in ranked.iter().enumerate() {
                if chosen.len() >= max_with_families {
                    break;
                }
                if chosen.contains(&i) || cand.rank_val < top.rank_val * 0.85 {
                    continue;
                }
                let fam = ctx.hypotheses[cand.hyp_idx].weapon_family();
                if covered_families.insert(fam) {
                    chosen.push(i);
                }
            }
        }

        chosen.into_iter().map(|i| ranked[i].clone()).collect()
    }

    fn has_finalists(&self, ctx: &SolveContext<'_>, tier: TierKey) -> bool {
        self.rank_screened_for_tier(ctx, tier)
            .iter()
            .any(|c| c.rank_val > 0.0)
    }
}

fn solve_pinned_program(
    ctx: &SolveContext<'_>,
    sims_evaluated: &mut u32,
) -> Option<TierSolutionReport> {
    let req = ctx.req;
    let program = req.pinned_program.as_ref()?;
    let mut results = Vec::new();
    let panels = crate::build::panel::compute_squad_panels(&req.squad);
    // Keep the user's executable loadout in contention regardless of
    // auto_consumables. A stance conflict can prevent search, but never
    // prevents direct manual replay.
    let incumbent_weapons_legal = req
        .squad
        .iter()
        .take(4)
        .all(|s| s.is_empty_slot() || s.weapon_allowed_by_pool(&s.weapon_id))
        && crate::build::domain::loadout_satisfies_weapon_copy_limits(
            &req.squad,
            req.weapon_copy_limits.as_ref(),
        );
    if ctx.hypotheses.is_empty()
        || req.gear_scope == GearScope::LockedOnly
        || (incumbent_weapons_legal
            && ctx.hypotheses.iter().any(|hyp| {
                panels.iter().enumerate().take(4).all(|(idx, p)| {
                    p.as_ref()
                        .is_none_or(|p| hyp.stances[idx] == p.report.stance_id)
                })
            })
            && req.squad.iter().zip(&panels).all(|(slot, panel)| {
                panel
                    .as_ref()
                    .is_none_or(|p| crate::build::domain::panel_satisfies_suit_lock(slot, p))
            }))
    {
        let (roles, _, _) = crate::build::roles::resolve_squad_roles(&req.squad, &panels);
        let plain_roles: Vec<ResolvedRole> = roles.into_iter().map(|(r, _)| r).collect();
        let squad = crate::engine::world::compile_squad_static(&req.squad, &panels, &plain_roles);
        for ctrl in crate::plan::contract::select_controller_candidates(
            &squad,
            req.pinned_main_control.as_deref(),
        ) {
            let replay = replay_combat(&CombatReplayRequest {
                tier: None,
                resolved_roles: None,
                squad: req.squad.clone(),
                target: req.target.clone(),
                scenario: req.scenario,
                timed_seconds: req.timed_seconds,
                main_control_operator_id: squad[ctrl as usize].operator_id.to_owned(),
                pinned_combo_priority: req.pinned_combo_priority.clone(),
                program: program.clone(),
                benchmark_program: None,
            });
            if let Some(report) = replay.report {
                results.push((report, 1));
            }
        }
    }
    let optimize = |search: &SolveContext<'_>| {
        let manual = search.squad_template.for_manual_program();
        let jobs: Vec<_> = search
            .prepared_hyps
            .iter()
            .enumerate()
            .flat_map(|(i, prep)| prep.ctrl_candidates.iter().map(move |&ctrl| (i, ctrl)))
            .collect();
        par_map(&jobs, |&(i, ctrl)| {
            eval_pinned_hypothesis(search, &manual, &req.squad, i, ctrl)
        })
    };
    if req.gear_scope != GearScope::LockedOnly || req.auto_consumables {
        results.extend(optimize(ctx));
    }
    let mut select = |mut best: Option<TierSolutionReport>,
                      results: Vec<(TierSolutionReport, u32)>| {
        for (rep, sims) in results {
            *sims_evaluated += sims;
            if best.as_ref().is_none_or(|prev| {
                pinned_score(req.scenario, &rep) > pinned_score(req.scenario, prev)
            }) {
                best = Some(rep);
            }
        }
        best
    };
    let mut best = select(None, results)?;
    if req.gear_scope == GearScope::WeaponsAndEquips
        && req
            .squad
            .iter()
            .any(|s| !s.is_empty_slot() && !s.weapon_locked)
    {
        if incumbent_weapons_legal {
            // Always compete against the baseline KeepWeapons optimum so expanding
            // weapon freedom on a pinned program is algorithmically monotonic.
            let mut baseline = req.clone();
            baseline.gear_scope = GearScope::KeepWeapons;
            if let Ok(base_ctx) = SolveContext::build(&baseline)
                && let Some(candidate) = select(Some(best.clone()), optimize(&base_ctx))
            {
                best = candidate;
            }
        }
        if best.squad_loadout.iter().any(|s| s.changed_weapon)
            && req
                .squad
                .iter()
                .any(|s| !s.is_empty_slot() && s.equip_locked.contains(&false))
        {
            // The cold start with the winning weapons can converge to a different
            // suit than the warm coordinate search. Compare both on the same axis.
            let mut fixed = req.clone();
            fixed.gear_scope = GearScope::KeepWeapons;
            for slot in &best.squad_loadout {
                fixed.squad[slot.slot as usize].apply_weapon_candidate(&slot.weapon_id);
            }
            if let Ok(fixed_ctx) = SolveContext::build(&fixed)
                && let Some(candidate) = select(Some(best.clone()), optimize(&fixed_ctx))
            {
                best = candidate;
            }
        }
    }
    Some(best)
}

fn pinned_score(scenario: ScenarioMode, report: &TierSolutionReport) -> LoadoutScore {
    LoadoutScore::from_execution(
        report.feasible,
        report
            .cues
            .iter()
            .filter(|c| c.blocked_reason.is_none())
            .count(),
        &report.charge_by_slot,
        scenario.report_primary_metric(report),
    )
}

fn map_winner_to_ctx(
    ctx: &SolveContext<'_>,
    incumbent: &SolveContext<'_>,
    win: &WinningNative,
) -> Option<WinningNative> {
    let inc_hyp = &incumbent.hypotheses[win.hyp_idx];
    let target_hyp_idx = ctx.hypotheses.iter().position(|h| {
        h.stances == inc_hyp.stances
            && h.roles == inc_hyp.roles
            && win.inputs.iter().enumerate().take(4).all(|(slot, inp)| {
                inp.is_empty_slot()
                    || h.universes[slot]
                        .as_deref()
                        .is_some_and(|u| u.weapon_ids.iter().any(|w| w == &inp.weapon_id))
            })
    })?;
    let mut mapped = win.clone();
    mapped.hyp_idx = target_hyp_idx;
    Some(mapped)
}

pub(crate) fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let ctx = match SolveContext::build(req) {
        Ok(c) => c,
        Err(msg) => return CombatSolveResponse::err(msg),
    };
    let mut sims_evaluated = 0;
    let pinned_solution = solve_pinned_program(&ctx, &mut sims_evaluated);
    let beams = BeamCandidates::search(&ctx);
    let primary = solve_tiers(&ctx, &beams, None, &mut sims_evaluated);
    let mut winners = primary.winners;
    let mut fallback_tiers_out: Option<Vec<TierSolutionReport>> = None;

    // Extra weapon roles or expanded weapon domains can alter shortlists or
    // displace an incumbent finalist. Compete the verified KeepWeapons winners
    // directly with WeaponsAndEquips and reconcile tiers once after merging so
    // expanding gear scope is algorithmically monotonic.
    let incumbent_weapons_legal = req
        .squad
        .iter()
        .take(4)
        .all(|s| s.is_empty_slot() || s.weapon_allowed_by_pool(&s.weapon_id))
        && crate::build::domain::loadout_satisfies_weapon_copy_limits(
            &req.squad,
            req.weapon_copy_limits.as_ref(),
        );
    if req.gear_scope == GearScope::WeaponsAndEquips
        && incumbent_weapons_legal
        && req
            .squad
            .iter()
            .any(|s| !s.is_empty_slot() && !s.weapon_locked)
    {
        let mut fixed = req.clone();
        fixed.gear_scope = GearScope::KeepWeapons;
        if let Ok(incumbent) = SolveContext::build(&fixed) {
            let identical_loadouts = ctx.hypotheses.len() == incumbent.hypotheses.len()
                && (0..ctx.hypotheses.len())
                    .all(|i| same_loadout_hypothesis(&ctx, i, &incumbent, i));
            let skip_incumbent = identical_loadouts
                && !primary.used_alt_weapon_before_polish
                && winners.len() == ALL_TIERS.len()
                && winners.iter().all(is_valid_clean);
            if skip_incumbent {
                if let Some(mut pre_winners) = primary.pre_weapon_winners {
                    reconcile_tiers(&incumbent, &mut pre_winners, &mut sims_evaluated);
                    let mut merged = false;
                    for (i, win) in pre_winners.iter().enumerate() {
                        if is_valid_clean(win)
                            && req.scenario.report_primary_metric(&win.report)
                                > req.scenario.report_primary_metric(&winners[i].report)
                            && let Some(mapped) = map_winner_to_ctx(&ctx, &incumbent, win)
                        {
                            winners[i] = mapped;
                            merged = true;
                        }
                    }
                    if merged {
                        reconcile_tiers(&ctx, &mut winners, &mut sims_evaluated);
                    }
                }
            } else {
                let fixed_beams = BeamCandidates::search_reusing(&incumbent, Some((&ctx, &beams)));
                let mut reuse = ReusableSearch::default();
                let mut matched_hyps: Vec<Vec<usize>> = Vec::with_capacity(ctx.hypotheses.len());
                for src_hyp in 0..ctx.hypotheses.len() {
                    matched_hyps.push(
                        (0..incumbent.hypotheses.len())
                            .filter(|&inc_hyp| {
                                same_loadout_hypothesis(&ctx, src_hyp, &incumbent, inc_hyp)
                            })
                            .collect(),
                    );
                }
                for ((skey, tier), entry) in &primary.fast_screen_cache {
                    if entry.used_alt_weapon {
                        continue;
                    }
                    for &inc_hyp in &matched_hyps[skey.hyp_idx as usize] {
                        let mapped = ProgSigKey::new(inc_hyp, skey.ctrl_slot, skey.program.clone());
                        reuse.fast_screen.insert((mapped, *tier), entry.clone());
                    }
                }
                for (tier, skey, winner) in &primary.deep_finalists {
                    for &inc_hyp in &matched_hyps[skey.hyp_idx as usize] {
                        let mapped = ProgSigKey::new(inc_hyp, skey.ctrl_slot, skey.program.clone());
                        let mut remapped = winner.clone();
                        remapped.hyp_idx = inc_hyp;
                        reuse.deep_finalists.insert((mapped, *tier), remapped);
                    }
                }
                let fixed_winners =
                    solve_tiers(&incumbent, &fixed_beams, Some(&reuse), &mut sims_evaluated)
                        .winners;
                if fixed_winners.len() == ALL_TIERS.len() {
                    if winners.len() != ALL_TIERS.len() {
                        let mapped: Option<Vec<_>> = fixed_winners
                            .iter()
                            .map(|w| map_winner_to_ctx(&ctx, &incumbent, w))
                            .collect();
                        if let Some(mut mw) = mapped {
                            reconcile_tiers(&ctx, &mut mw, &mut sims_evaluated);
                            winners = mw;
                        } else {
                            fallback_tiers_out = Some(par_map(&fixed_winners, |w| {
                                build_final_tier_report(&incumbent, w)
                            }));
                        }
                    } else {
                        let mut merged_into_ctx = false;
                        let mut unmapped: [Option<TierSolutionReport>; 3] = [None, None, None];
                        for (i, win) in fixed_winners.iter().enumerate() {
                            if is_valid_clean(win)
                                && (!is_valid_clean(&winners[i])
                                    || req.scenario.report_primary_metric(&win.report)
                                        > req.scenario.report_primary_metric(&winners[i].report))
                            {
                                if let Some(mapped) = map_winner_to_ctx(&ctx, &incumbent, win) {
                                    winners[i] = mapped;
                                    merged_into_ctx = true;
                                } else {
                                    unmapped[i] = Some(build_final_tier_report(&incumbent, win));
                                }
                            }
                        }
                        if merged_into_ctx {
                            reconcile_tiers(&ctx, &mut winners, &mut sims_evaluated);
                        }
                        if unmapped.iter().any(Option::is_some) {
                            let mut built =
                                par_map(&winners, |spec| build_final_tier_report(&ctx, spec));
                            for (i, rep) in unmapped.into_iter().enumerate() {
                                if let Some(r) = rep {
                                    built[i] = r;
                                }
                            }
                            for i in 1..ALL_TIERS.len() {
                                if built[i - 1].feasible
                                    && (!built[i].feasible
                                        || req.scenario.report_primary_metric(&built[i - 1])
                                            > req.scenario.report_primary_metric(&built[i]))
                                {
                                    built[i] = built[i - 1].clone();
                                    built[i].tier = ALL_TIERS[i];
                                }
                            }
                            fallback_tiers_out = Some(built);
                        }
                    }
                }
            }
        }
    }

    let tiers_out = fallback_tiers_out
        .unwrap_or_else(|| par_map(&winners, |spec| build_final_tier_report(&ctx, spec)));

    if tiers_out.len() != ALL_TIERS.len() {
        return CombatSolveResponse {
            pinned_solution,
            sims_evaluated,
            derived_policies: ctx.derived_policies,
            ..CombatSolveResponse::err(CombatError::simple(CombatErrorCode::NoFeasibleSolution))
        };
    }
    CombatSolveResponse {
        ok: true,
        error: None,
        tiers: tiers_out,
        pinned_solution,
        derived_policies: ctx.derived_policies,
        sims_evaluated,
        search_complete: true,
    }
}

fn solve_tiers(
    ctx: &SolveContext<'_>,
    beams: &BeamCandidates,
    reuse: Option<&ReusableSearch>,
    sims: &mut u32,
) -> TierSolveResult {
    let mut search = TierSearch {
        beams,
        sims_evaluated: 0,
        fast_screen_cache: FxHashMap::default(),
        reuse,
    };
    search.ensure_fast_screen_for_tiers(ctx, &ALL_TIERS, false);
    let missing_tiers: Vec<TierKey> = ALL_TIERS
        .iter()
        .copied()
        .filter(|&tier| !search.has_finalists(ctx, tier))
        .collect();
    if !missing_tiers.is_empty() {
        search.ensure_fast_screen_for_tiers(ctx, &missing_tiers, true);
    }
    *sims += search.sims_evaluated;
    let mut used_alt_weapon_before_polish =
        search.fast_screen_cache.values().any(|e| e.used_alt_weapon);
    let record_finalists = ctx.req.gear_scope == GearScope::WeaponsAndEquips;
    let native = par_map(&ALL_TIERS, |&tier| {
        let finalists = search.finalists(ctx, tier);
        let results = par_map(&finalists, |route| {
            let skey = route.program_key();
            if let Some(cached) = reuse.and_then(|r| r.deep_finalists.get(&(skey.clone(), tier))) {
                return (
                    skey,
                    eval::DeepFinalistOutcome {
                        winner: cached.clone(),
                        used_alt_weapon: false,
                        sims: 0,
                    },
                );
            }
            let out = eval_deep_finalist(
                ctx,
                &DeepFinalistJob {
                    tier,
                    hyp_idx: route.hyp_idx,
                    ctrl_slot: route.ctrl_slot,
                    cand_prog: &route.program,
                },
            );
            (skey, out)
        });
        let cost: u32 = results.iter().map(|(_, out)| out.sims).sum();
        let any_alt = results.iter().any(|(_, out)| out.used_alt_weapon);
        let mut reusable = Vec::new();
        let mut best: Option<WinningNative> = None;
        let mut by_ctrl: FxHashMap<u8, WinningNative> = FxHashMap::default();
        for (skey, out) in results {
            if record_finalists && !out.used_alt_weapon {
                reusable.push((tier, skey, out.winner.clone()));
            }
            by_ctrl
                .entry(out.winner.ctrl_slot)
                .and_modify(|cur| {
                    if eval::rank(&out.winner) >= eval::rank(cur) {
                        *cur = out.winner.clone();
                    }
                })
                .or_insert_with(|| out.winner.clone());
            if best
                .as_ref()
                .is_none_or(|cur| eval::rank(&out.winner) >= eval::rank(cur))
            {
                best = Some(out.winner);
            }
        }
        (best, by_ctrl, cost, any_alt, reusable)
    });
    let mut winners = Vec::new();
    let mut best_by_ctrl: FxHashMap<u8, WinningNative> = FxHashMap::default();
    let mut deep_finalists = Vec::new();
    for (win, by_ctrl, cost, any_alt, reusable) in native {
        *sims += cost;
        used_alt_weapon_before_polish |= any_alt;
        deep_finalists.extend(reusable);
        for (ctrl, cand) in by_ctrl {
            best_by_ctrl
                .entry(ctrl)
                .and_modify(|cur| {
                    if eval::rank(&cand) > eval::rank(cur) {
                        *cur = cand.clone();
                    }
                })
                .or_insert(cand);
        }
        if let Some(win) = win {
            winners.push(win);
        }
    }
    if winners.len() != ALL_TIERS.len() {
        return TierSolveResult {
            winners: Vec::new(),
            pre_weapon_winners: None,
            fast_screen_cache: search.fast_screen_cache,
            deep_finalists,
            used_alt_weapon_before_polish,
        };
    }
    // Promote the strongest competing-controller candidate discovered across any
    // tier into a parallel Limit refinement job so a controller whose valid seed
    // emerged in Easy/Standard still competes fairly for Limit after `finish_loadout`.
    let limit_win_metric = ctx.req.scenario.report_primary_metric(&winners[2].report);
    let limit_alt_ctrl = best_by_ctrl
        .into_values()
        .filter(|cand| {
            cand.ctrl_slot != winners[2].ctrl_slot
                && cand.report.feasible
                && (is_valid_clean(cand)
                    || ctx.req.scenario.report_primary_metric(&cand.report)
                        >= limit_win_metric * 0.85)
        })
        .max_by(|a, b| {
            eval::rank(a)
                .partial_cmp(&eval::rank(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|mut cand| {
            cand.report.tier = TierKey::Limit;
            cand
        });
    let mut refine_jobs: Vec<WinningNative> = winners.clone();
    let has_limit_alt = limit_alt_ctrl.is_some();
    if let Some(alt) = limit_alt_ctrl {
        refine_jobs.push(alt);
    }
    let refined = par_map(&refine_jobs, |w| {
        let mut winner = w.clone();
        let mut cost = 0;
        if w.report.tier != TierKey::Easy {
            adopt_stronger_same_controller(ctx, &winners, &mut winner, &mut cost);
        }
        let finish = eval::finish_loadout(ctx, &mut winner, &mut cost);
        (winner, cost, finish)
    });
    let mut refined_iter = refined.into_iter();
    let mut pre_weapon_slots: Vec<Option<WinningNative>> = Vec::with_capacity(winners.len());
    for place in &mut winners {
        let (w, cost, finish) = refined_iter.next().unwrap();
        *place = w;
        *sims += cost;
        used_alt_weapon_before_polish |= finish.used_alt_weapon;
        pre_weapon_slots.push(finish.pre_weapon);
    }
    if has_limit_alt && let Some((alt_w, cost, finish)) = refined_iter.next() {
        *sims += cost;
        used_alt_weapon_before_polish |= finish.used_alt_weapon;
        if eval::rank(&alt_w) > eval::rank(&winners[2]) {
            winners[2] = alt_w;
            pre_weapon_slots[2] = finish.pre_weapon;
        }
    }
    let pre_weapon_winners = pre_weapon_slots.iter().any(Option::is_some).then(|| {
        winners
            .iter()
            .zip(pre_weapon_slots)
            .map(|(w, pre)| pre.unwrap_or_else(|| w.clone()))
            .collect()
    });
    reconcile_tiers(ctx, &mut winners, sims);
    TierSolveResult {
        winners,
        pre_weapon_winners,
        fast_screen_cache: search.fast_screen_cache,
        deep_finalists,
        used_alt_weapon_before_polish,
    }
}

/// Before final polish, let Standard/Limit adopt a higher-DPS peer on the same
/// controller without discarding a distinct longer-cycle candidate (which the
/// peer is not polishing and which `reconcile_tiers` will still compare after
/// polish).
fn adopt_stronger_same_controller(
    ctx: &SolveContext<'_>,
    all: &[WinningNative],
    winner: &mut WinningNative,
    cost: &mut u32,
) {
    let tier = winner.report.tier;
    for other in all {
        if other.report.tier == tier || !other.valid || other.ctrl_slot != winner.ctrl_slot {
            continue;
        }
        if tier == TierKey::Limit
            && winner.valid
            && other.report.charge_repeat_count < winner.report.charge_repeat_count
        {
            continue;
        }
        let cur_metric = ctx.req.scenario.report_primary_metric(&winner.report);
        let other_metric = ctx.req.scenario.report_primary_metric(&other.report);
        if other_metric <= cur_metric {
            continue;
        }
        if let Some(adapted) = eval::retier(ctx, other, tier, cost)
            && eval::rank(&adapted) > eval::rank(winner)
        {
            *winner = adapted;
        }
    }
}

fn reconcile_tiers(ctx: &SolveContext<'_>, winners: &mut [WinningNative], sims: &mut u32) {
    let metric = |w: &WinningNative| ctx.req.scenario.report_primary_metric(&w.report);

    // 1. Standard adopts Limit when Limit retiers cleanly at higher DPS,
    //    unless Standard already holds a clean periodic alternative in LockedOnly.
    //    When Standard itself is not clean+valid, also accept a feasible Limit
    //    retier that strictly improves `eval::rank` (e.g. fewer dropped buffs/warnings).
    if is_valid_clean(&winners[2]) {
        let std_cur = &winners[1];
        let lim = &winners[2];
        let preserve_locked_periodic = is_valid_clean(std_cur)
            && ctx.req.gear_scope == GearScope::LockedOnly
            && std_cur.ctrl_slot != lim.ctrl_slot
            && finalize::is_periodic_report(&std_cur.report)
            && lim.report.has_tail_variation;
        let floor = if preserve_locked_periodic { 0.90 } else { 1.0 };
        let keeps_counter =
            !finalize::counters_attack(&std_cur.report) || finalize::counters_attack(&lim.report);
        if keeps_counter {
            if is_valid_clean(std_cur) {
                if metric(std_cur) < metric(lim) * floor
                    && let Some(adapted) = eval::retier(ctx, lim, TierKey::Standard, sims)
                    && metric(&adapted) > metric(std_cur)
                    && (ctx.req.scenario == ScenarioMode::Sustained
                        || eval::rank(&adapted) > eval::rank(std_cur))
                {
                    winners[1] = adapted;
                }
            } else if let Some(adapted) = eval::retier(ctx, lim, TierKey::Standard, sims) {
                winners[1] = adapted;
            } else if let Some(adapted) = eval::retier_feasible(ctx, lim, TierKey::Standard, sims)
                && (!std_cur.report.feasible || eval::rank(&adapted) > eval::rank(std_cur))
            {
                winners[1] = adapted;
            }
        }
    } else if winners[2].report.feasible && !is_valid_clean(&winners[1]) {
        let std_cur = &winners[1];
        let lim = &winners[2];
        let keeps_counter =
            !finalize::counters_attack(&std_cur.report) || finalize::counters_attack(&lim.report);
        if keeps_counter
            && let Some(adapted) = eval::retier_feasible(ctx, lim, TierKey::Standard, sims)
            && (!std_cur.report.feasible || eval::rank(&adapted) > eval::rank(std_cur))
        {
            winners[1] = adapted;
        }
    }

    // 2. Easy adopts Standard when Easy is invalid, inverted (lower DPS with
    //    more button presses), falls below the 85% DPS floor, or loses on
    //    principled Easy execution-burden scoring.
    if is_valid_clean(&winners[1]) {
        let easy = &winners[0];
        let std_win = &winners[1];
        let keeps_counter =
            !finalize::counters_attack(&easy.report) || finalize::counters_attack(&std_win.report);
        if keeps_counter {
            if !is_valid_clean(easy) {
                if let Some(adapted) = eval::retier(ctx, std_win, TierKey::Easy, sims) {
                    winners[0] = adapted;
                } else if let Some(adapted) =
                    eval::retier_feasible(ctx, std_win, TierKey::Easy, sims)
                    && (!easy.report.feasible || eval::rank(&adapted) > eval::rank(easy))
                {
                    winners[0] = adapted;
                }
            } else if metric(std_win) > metric(easy)
                && let Some(adapted) = eval::retier(ctx, std_win, TierKey::Easy, sims)
                && finalize::should_easy_adopt_standard(ctx.req.scenario, easy, &adapted)
            {
                winners[0] = adapted;
            }
        }
    } else if winners[1].report.feasible && !is_valid_clean(&winners[0]) {
        let easy = &winners[0];
        let std_win = &winners[1];
        let keeps_counter =
            !finalize::counters_attack(&easy.report) || finalize::counters_attack(&std_win.report);
        if keeps_counter
            && let Some(adapted) = eval::retier_feasible(ctx, std_win, TierKey::Easy, sims)
            && (!easy.report.feasible || eval::rank(&adapted) > eval::rank(easy))
        {
            winners[0] = adapted;
        }
    }

    // 3. Upward monotonicity: a looser tier always inherits a stricter playable
    //    winner when stricter is cleaner/valid or achieves higher primary metric,
    //    and re-polishes gear for its looser charge cushion.
    for i in 1..3 {
        let prev_clean = is_clean_report(&winners[i - 1].report);
        let cur_clean = is_clean_report(&winners[i].report);
        let should_inherit = (is_valid_clean(&winners[i - 1]) && !is_valid_clean(&winners[i]))
            || (prev_clean && !cur_clean)
            || (winners[i - 1].report.feasible && !winners[i].report.feasible)
            || (winners[i - 1].report.feasible && metric(&winners[i - 1]) > metric(&winners[i]));
        if should_inherit {
            let mut inherited = winners[i - 1].clone();
            inherited.report.tier = ALL_TIERS[i];
            if ctx.req.gear_scope != GearScope::LockedOnly || ctx.req.auto_consumables {
                eval::polish_loadout_for_tier(ctx, &mut inherited, sims);
            }
            winners[i] = inherited;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{CueConditionKind, SectionKind, TargetConditions, TargetInput};
    use crate::catalog::CATALOG;

    fn mk_locked_slot(slug: &str, equip_indices: [usize; 4]) -> SlotLoadoutInput {
        let op = CATALOG.resolve_operator(slug).unwrap();
        SlotLoadoutInput {
            operator_id: op.id.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12; 4],
            weapon_id: op.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [9; 3],
            weapon_pool: None,
            weapon_locked: true,
            equip_ids: equip_indices.map(|i| CATALOG.raw.t4_equips[i].id.clone()),
            equip_forge: 3,
            equip_locked: [true; 4],
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            role_intent: RoleIntent::Auto,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }
    }

    #[test]
    fn pinned_manual_replay_survives_empty_hypotheses_even_with_auto_consumables() {
        // Arcane locked to WisdDominant gear (Hot Work) with conflicting PureSupport
        // intent produces empty hypotheses; direct manual replay must still succeed
        // even when `auto_consumables` is enabled (L2).
        let mut slot = mk_locked_slot("arcane", [133, 140, 135, 135]);
        slot.role_intent = RoleIntent::PureSupport;
        let prog = vec![ProgramInstruction {
            slot: 0,
            operator_id: slot.operator_id.clone(),
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        }];
        let req = CombatSolveRequest {
            squad: vec![slot],
            target: TargetInput {
                level: 90,
                poise: 200.0,
                conditions: TargetConditions::default(),
                ..TargetInput::default()
            },
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 15.0,
            gear_scope: GearScope::LockedOnly,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: true,
            pinned_program: Some(prog.clone()),
            derived_policies: Vec::new(),
        };
        let ctx = SolveContext::build(&req).unwrap();
        assert!(
            ctx.hypotheses.is_empty(),
            "expected conflicting WisdDominant + PureSupport to yield empty hypotheses"
        );
        let mut sims = 0;
        let pinned = solve_pinned_program(&ctx, &mut sims)
            .expect("direct manual replay must remain available with auto_consumables=true");
        assert_eq!(pinned.program, prog);
        assert!(pinned.total_damage > 0.0);
    }

    #[test]
    fn fast_screen_cache_is_tier_isolated_and_order_independent() {
        let mut slot = mk_locked_slot("mifu", [0, 14, 7, 7]);
        slot.weapon_locked = false;
        slot.equip_locked = [false; 4];
        let req = CombatSolveRequest {
            squad: vec![slot],
            target: TargetInput {
                level: 90,
                poise: 200.0,
                conditions: TargetConditions::default(),
                ..TargetInput::default()
            },
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: false,
            pinned_program: None,
            derived_policies: Vec::new(),
        };
        let ctx = SolveContext::build(&req).unwrap();
        let beams = BeamCandidates::search(&ctx);

        let mut forward = TierSearch {
            beams: &beams,
            sims_evaluated: 0,
            fast_screen_cache: FxHashMap::default(),
            reuse: None,
        };
        forward.ensure_fast_screen_for_tiers(
            &ctx,
            &[TierKey::Easy, TierKey::Standard, TierKey::Limit],
            false,
        );

        let mut reversed = TierSearch {
            beams: &beams,
            sims_evaluated: 0,
            fast_screen_cache: FxHashMap::default(),
            reuse: None,
        };
        reversed.ensure_fast_screen_for_tiers(
            &ctx,
            &[TierKey::Limit, TierKey::Standard, TierKey::Easy],
            false,
        );

        for tier in ALL_TIERS {
            let a = forward.rank_screened_for_tier(&ctx, tier);
            let b = reversed.rank_screened_for_tier(&ctx, tier);
            assert!(!a.is_empty(), "expected screened candidates for {tier:?}");
            assert_eq!(a.len(), b.len(), "tier {tier:?} count depended on order");
            for (ca, cb) in a.iter().zip(&b) {
                assert_eq!(ca.program, cb.program);
                assert!((ca.rank_val - cb.rank_val).abs() < 1e-9);
            }
        }
    }
}
