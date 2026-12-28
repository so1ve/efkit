mod context;
mod eval;
mod finalize;
mod loadout_opt;
pub mod prefix_tape;

pub(crate) use self::finalize::replay_combat;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatSolveRequest, CombatSolveResponse,
    GearScope, ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode, TierKey,
    TierSolutionReport,
};
use crate::combat::plan::beam::SynthesizedProgram;
use crate::combat::plan::report_primary_metric;
use crate::par_map;

use self::context::SolveContext;
use self::eval::{
    DeepFinalistJob, FastScreenJob, eval_beam_spec, eval_deep_finalist, eval_fast_screen,
    eval_pinned_hypothesis,
};
use self::finalize::{
    ALL_TIERS, ProgSigKey, WinningNative, build_final_tier_report, is_clean_report,
};
use self::loadout_opt::LoadoutScore;

#[derive(Clone)]
struct ScreenedCandidate {
    clean: bool,
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

impl ScreenedCandidate {
    fn same_charge_loop(&self, other: &Self) -> bool {
        let charge =
            |p: &&ProgramInstruction| p.section == crate::combat::api::SectionKind::ChargeLoop;
        self.program
            .iter()
            .filter(charge)
            .eq(other.program.iter().filter(charge))
    }

    fn program_key(&self) -> ProgSigKey {
        ProgSigKey {
            hyp_idx: self.hyp_idx as u8,
            ctrl_slot: self.ctrl_slot,
            program: self.program.clone(),
        }
    }
}

#[derive(Default)]
struct BeamCandidates {
    branches: FxHashMap<(usize, u8), BeamBranch>,
}

struct BeamBranch {
    shared: Vec<SynthesizedProgram>,
    easy: Vec<SynthesizedProgram>,
}

type FastScreenCache = FxHashMap<ProgSigKey, (Vec<ProgramInstruction>, f64, bool, bool)>;
struct TierSearch<'a> {
    beams: &'a BeamCandidates,
    sims_evaluated: u32,
    fast_screen_cache: FastScreenCache,
}

impl BeamCandidates {
    fn search(ctx: &SolveContext<'_>) -> Self {
        let mut jobs = Vec::new();
        let mut seen = FxHashSet::default();
        for (idx, hyp) in ctx.hypotheses.iter().enumerate() {
            if !seen.insert(hyp.stances) {
                continue;
            }
            let prep = &ctx.prepared_hyps[idx];
            let mut controllers = Vec::new();
            for &ctrl in &prep.ctrl_candidates {
                // Prefer the role assignment that lets this controller fund its own burst.
                let hyp_idx = ctx
                    .hypotheses
                    .iter()
                    .enumerate()
                    .find(|(i, h)| {
                        h.stances == hyp.stances
                            && ctx.prepared_hyps[*i].seed_squad[ctrl as usize].role
                                == ResolvedRole::PrimaryCore
                    })
                    .map_or(idx, |(i, _)| i);
                let sq = &ctx.prepared_hyps[hyp_idx].seed_squad;
                let primary = sq[ctrl as usize].role == ResolvedRole::PrimaryCore;
                let score = if prep.ctrl_candidates.len() == 1 {
                    0.0
                } else {
                    crate::combat::plan::beam::controller_probe(
                        sq,
                        &ctx.req.target,
                        ctrl,
                        ctx.req.gear_scope == GearScope::LockedOnly,
                    )
                };
                let controls_field = sq[ctrl as usize].ult_charge_profile.plunge_field;
                controllers.push((hyp_idx, ctrl, primary, score, controls_field));
            }
            controllers.sort_by(|a, b| b.3.total_cmp(&a.3));
            if ctx.req.gear_scope != GearScope::LockedOnly
                && let Some(i) = controllers.iter().position(|c| c.2)
            {
                controllers[..=i].rotate_right(1);
            }
            if controllers.len() > 2
                && !controllers[0].4
                && let Some(i) = controllers.iter().position(|c| c.4)
            {
                controllers[1..=i].rotate_right(1);
            }
            // A short probe misses late payoffs. Keep every primary, and
            // compare one more controller when every slot can carry damage.
            let limit = if prep
                .seed_squad
                .iter()
                .any(|s| s.role == ResolvedRole::PureSupport)
            {
                2
            } else {
                3
            };
            jobs.extend(
                controllers
                    .into_iter()
                    .enumerate()
                    .filter(|(rank, (_, _, primary, ..))| *rank < limit || *primary)
                    .map(|(_, (i, ctrl, ..))| (i, ctrl)),
            );
        }
        let results = par_map(&jobs, |&(hyp_idx, ctrl_slot)| {
            let shared = eval_beam_spec(ctx, hyp_idx, ctrl_slot, TierKey::Limit);
            let easy = if ctx.req.scenario == ScenarioMode::Sustained {
                eval_beam_spec(ctx, hyp_idx, ctrl_slot, TierKey::Easy)
            } else {
                Vec::new()
            };
            BeamBranch { shared, easy }
        });
        Self {
            branches: jobs.into_iter().zip(results).collect(),
        }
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
        let mut candidates = Vec::new();
        if tier == TierKey::Easy && ctx.req.scenario == ScenarioMode::Sustained {
            let periodic = self.branches.values().any(|b| {
                b.easy.iter().any(|c| {
                    finalize::is_isomorphic_easy_loop(
                        &c.program,
                        c.charge_repeat_count,
                        c.has_tail_variation,
                    )
                })
            });
            candidates.extend(branch.easy.iter().filter(|c| {
                !periodic
                    || c.preferred_count > 0
                    || finalize::is_isomorphic_easy_loop(
                        &c.program,
                        c.charge_repeat_count,
                        c.has_tail_variation,
                    )
            }));
            if !periodic && candidates.is_empty() {
                candidates.extend(&branch.shared);
            }
        } else {
            candidates.extend(&branch.shared);
            candidates.extend(&branch.easy);
        }
        candidates
    }
}

impl TierSearch<'_> {
    fn ensure_fast_screen_for_tier(
        &mut self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        exhaustive: bool,
    ) {
        let mut jobs = Vec::new();
        let mut queued: FxHashSet<ProgSigKey> = FxHashSet::default();
        for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
            for &ctrl_slot in &prep.ctrl_candidates {
                for cand in self.beams.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        program: cand.program.clone(),
                    };
                    if self.fast_screen_cache.contains_key(&skey) {
                        continue;
                    }
                    if queued.insert(skey.clone()) {
                        jobs.push(FastScreenJob {
                            beam_score: cand.eval_score,
                            skey,
                            tier,
                        });
                    }
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        // All controllers and stance/primary branches have already run a real
        // beam. Adapt the best trajectories globally plus each branch's best
        // before spending the remaining gear search on an infeasible tier.
        if !exhaustive && (ctx.req.gear_scope != GearScope::LockedOnly || ctx.req.auto_consumables)
        {
            jobs.sort_by(|a, b| b.beam_score.total_cmp(&a.beam_score));
            let mut counts = FxHashMap::default();
            let mut seen_role_stance_ctrl = FxHashSet::default();
            let top_beam_score = jobs[0].beam_score;
            let leading_pair = (jobs[0].skey.hyp_idx, jobs[0].skey.ctrl_slot);
            let mut rank = 0;
            let (top_global, lead_cap, prim_cap) = if ctx.req.auto_consumables {
                (6, 9, 4)
            } else if tier == TierKey::Easy {
                (8, 16, 10)
            } else {
                (8, 16, 8)
            };
            jobs.retain(|job| {
                rank += 1;
                let pair = (job.skey.hyp_idx, job.skey.ctrl_slot);
                let count = counts.entry(pair).or_insert(0);
                *count += 1;
                let hyp = &ctx.hypotheses[pair.0 as usize];
                let prep = &ctx.prepared_hyps[pair.0 as usize];
                let ctrl = &prep.seed_squad[pair.1 as usize];
                let first_for_role_stance =
                    seen_role_stance_ctrl.insert((hyp.stances, hyp.roles, pair.1));
                let keep_branch_seed = if ctx.req.auto_consumables
                    && ctx.req.scenario == ScenarioMode::Sustained
                {
                    first_for_role_stance
                        && (prep.ctrl_candidates.len() == 1
                            || (ctrl.role == ResolvedRole::PrimaryCore
                                && job.beam_score >= top_beam_score * 0.88)
                            || job.beam_score >= top_beam_score * 0.93)
                } else if tier == TierKey::Easy && ctrl.role != ResolvedRole::PureSupport {
                    *count <= 2
                } else if tier == TierKey::Limit && ctx.req.gear_scope == GearScope::LockedOnly {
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
                        && first_for_role_stance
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
        let outcomes = par_map(&jobs, |job| eval_fast_screen(ctx, job));
        for out in outcomes {
            self.sims_evaluated += out.sims;
            self.fast_screen_cache.entry(out.skey).or_insert((
                out.program,
                out.score,
                out.clean,
                out.countered,
            ));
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
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        program: cand.program.clone(),
                    };
                    let Some((ad_prog, ad_dps, clean, countered)) =
                        self.fast_screen_cache.get(&skey)
                    else {
                        continue;
                    };
                    let ad_dps = *ad_dps;
                    let explicit_sub_ults = if tier == TierKey::Limit {
                        0
                    } else {
                        req.squad
                            .iter()
                            .enumerate()
                            .take(4)
                            .filter(|(si, inp)| {
                                inp.role_intent == RoleIntent::SubCore
                                    && ad_prog
                                        .iter()
                                        .any(|p| p.slot as usize == *si && p.is_base_ult())
                            })
                            .count()
                    };
                    let ranked_dps = finalize::preference_score(
                        ad_dps * (1.0 + 0.14 * explicit_sub_ults as f64),
                        cand.preferred_count,
                    );
                    let memorizable = finalize::is_memorizable_easy_charge(
                        ad_prog,
                        cand.charge_repeat_count,
                        cand.has_tail_variation,
                    );
                    let isomorphic = finalize::is_isomorphic_easy_loop(
                        ad_prog,
                        cand.charge_repeat_count,
                        cand.has_tail_variation,
                    );
                    let rank_val = match tier {
                        TierKey::Easy => {
                            let mut mult =
                                if req.scenario == ScenarioMode::Sustained && !memorizable {
                                    0.82
                                } else if req.scenario == ScenarioMode::Sustained && !isomorphic {
                                    0.94
                                } else {
                                    1.0
                                };
                            if req.scenario == ScenarioMode::Sustained {
                                let has_core = prep
                                    .seed_squad
                                    .iter()
                                    .any(|s| s.role != ResolvedRole::PureSupport);
                                if has_core
                                    && !countered
                                    && req.pinned_main_control.is_none()
                                    && prep.seed_squad[ctrl_slot as usize].role
                                        == ResolvedRole::PureSupport
                                {
                                    mult *= 0.82;
                                }
                                let uncast_sub = prep
                                    .seed_squad
                                    .iter()
                                    .filter(|s| {
                                        (s.role == ResolvedRole::SubCore
                                            || s.kit.build_profile().can_flex_to_core)
                                            && !ad_prog
                                                .iter()
                                                .any(|p| p.slot == s.slot && p.is_base_ult())
                                    })
                                    .count();
                                if uncast_sub > 0 {
                                    mult *= 0.90_f64.powi(uncast_sub as i32);
                                }
                            }
                            ranked_dps * mult - (ad_prog.len() as f64) * 45.0
                        }
                        TierKey::Standard => ranked_dps - (ad_prog.len() as f64) * 18.0,
                        TierKey::Limit => ranked_dps,
                    };
                    global_screened.push(ScreenedCandidate {
                        clean: *clean,
                        rank_val,
                        hyp_idx,
                        ctrl_slot,
                        program: ad_prog.clone(),
                    });
                }
            }
        }
        global_screened.sort_by(|a, b| b.rank_val.total_cmp(&a.rank_val));
        // Compare the strongest primary-controlled route with other controllers.
        if let Some(i) = global_screened.iter().position(|entry| {
            ctx.prepared_hyps[entry.hyp_idx].seed_squad[entry.ctrl_slot as usize].role
                == ResolvedRole::PrimaryCore
        }) && i >= 2
            && global_screened[i].rank_val >= global_screened[0].rank_val * 0.90
        {
            global_screened[1..=i].rotate_right(1);
        }
        global_screened
    }

    fn finalists(&self, ctx: &SolveContext<'_>, tier: TierKey) -> Vec<ScreenedCandidate> {
        let mut ranked = self.rank_screened_for_tier(ctx, tier);
        let mut seen = FxHashSet::default();
        ranked.retain(|c| seen.insert(c.program_key()));
        // Reserve one place for a different charge loop or stance when the
        // first two routes only differ in the burst.
        if ranked.len() > 2 {
            let top = &ranked[0];
            let need_clean = !top.clean && !ranked[1].clean;
            let same = top.same_charge_loop(&ranked[1]);
            if let Some(i) = ranked.iter().enumerate().skip(2).find_map(|(i, c)| {
                (c.clean && (need_clean || (same && !top.same_charge_loop(c)))).then_some(i)
            }) {
                ranked.swap(2, i);
            }
        }
        if tier == TierKey::Easy
            && ranked.len() > 3
            && ranked[0].same_charge_loop(&ranked[1])
            && !ranked[0].clean
            && let Some(i) = (3..ranked.len()).find(|&i| {
                !ranked[i].same_charge_loop(&ranked[0])
                    && ranked[i].ctrl_slot == ranked[0].ctrl_slot
            })
        {
            ranked.swap(1, i);
        }
        if tier == TierKey::Standard
            && ctx.req.scenario == ScenarioMode::Sustained
            && ranked.len() > 2
        {
            let alternate = ranked
                .iter()
                .position(|c| {
                    c.ctrl_slot != ranked[0].ctrl_slot && c.rank_val >= 0.85 * ranked[0].rank_val
                })
                .unwrap_or(2);
            ranked.swap(1, alternate);
        }
        ranked.truncate(
            if tier == TierKey::Limit
                || tier == TierKey::Standard && ctx.req.gear_scope == GearScope::LockedOnly
            {
                2
            } else {
                3
            },
        );
        ranked
    }
}

fn solve_pinned_program(
    ctx: &SolveContext<'_>,
    sims_evaluated: &mut u32,
) -> Option<TierSolutionReport> {
    let req = ctx.req;
    let program = req.pinned_program.as_ref()?;
    let mut results = Vec::new();
    let panels = crate::combat::build::panel::compute_squad_panels(&req.squad);
    // Keep the user's executable loadout in contention. A stance conflict
    // can prevent search, but never prevents direct manual replay.
    if !req.auto_consumables
        && (ctx.hypotheses.is_empty()
            || req.gear_scope == GearScope::LockedOnly
            || (ctx.hypotheses.iter().any(|hyp| {
                panels.iter().enumerate().take(4).all(|(idx, p)| {
                    p.as_ref()
                        .is_none_or(|p| hyp.stances[idx] == p.report.stance_id)
                })
            }) && req.squad.iter().zip(&panels).all(|(slot, panel)| {
                panel.as_ref().is_none_or(|p| {
                    crate::combat::build::domain::panel_satisfies_suit_lock(slot, p)
                })
            })))
    {
        let (roles, _, _) = crate::combat::build::roles::resolve_squad_roles(&req.squad, &panels);
        let squad = crate::combat::engine::world::compile_squad_static(&req.squad, &panels, &roles);
        for ctrl in crate::combat::plan::contract::select_controller_candidates(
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
    let best = select(None, results)?;
    if req.gear_scope == GearScope::WeaponsAndEquips
        && best.squad_loadout.iter().any(|s| s.changed_weapon)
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
            fixed.squad[slot.slot as usize]
                .weapon_id
                .clone_from(&slot.weapon_id);
        }
        let fixed_ctx = SolveContext::build(&fixed).expect("the winning squad is nonempty");
        return select(Some(best), optimize(&fixed_ctx));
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
        report_primary_metric(scenario, report),
    )
}

pub(crate) fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let ctx = match SolveContext::build(req) {
        Ok(c) => c,
        Err(msg) => return CombatSolveResponse::err(msg),
    };
    let mut sims_evaluated = 0;
    let pinned_solution = solve_pinned_program(&ctx, &mut sims_evaluated);
    let beams = BeamCandidates::search(&ctx);
    let winners = solve_tiers(&ctx, &beams, &mut sims_evaluated);
    let mut tiers_out = par_map(&winners, |spec| build_final_tier_report(&ctx, spec));

    // Extra weapon roles compete for a bounded number of finalists. Keep the
    // incumbent weapon search in contention even when its route was pruned.
    if req.gear_scope == GearScope::WeaponsAndEquips
        && req
            .squad
            .iter()
            .any(|s| !s.is_empty_slot() && !s.weapon_locked)
    {
        let mut fixed = req.clone();
        fixed.gear_scope = GearScope::KeepWeapons;
        if let Ok(incumbent) = SolveContext::build(&fixed) {
            let fixed_beams = BeamCandidates::search(&incumbent);
            let fixed_winners = solve_tiers(&incumbent, &fixed_beams, &mut sims_evaluated);
            if tiers_out.is_empty() {
                tiers_out = par_map(&fixed_winners, |w| build_final_tier_report(&incumbent, w));
            } else {
                for (i, win) in fixed_winners.iter().enumerate() {
                    if win.valid
                        && is_clean_report(&win.report)
                        && (!winners[i].valid
                            || report_primary_metric(req.scenario, &win.report)
                                > report_primary_metric(req.scenario, &tiers_out[i]))
                    {
                        tiers_out[i] = build_final_tier_report(&incumbent, win);
                    }
                }
            }
        }
    }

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
    sims: &mut u32,
) -> Vec<WinningNative> {
    let mut search = TierSearch {
        beams,
        sims_evaluated: 0,
        fast_screen_cache: FxHashMap::default(),
    };
    search.ensure_fast_screen_for_tier(ctx, TierKey::Standard, false);
    if ctx.req.scenario == ScenarioMode::Sustained {
        search.ensure_fast_screen_for_tier(ctx, TierKey::Easy, false);
    }
    if ALL_TIERS
        .iter()
        .any(|&tier| search.finalists(ctx, tier).is_empty())
    {
        search.ensure_fast_screen_for_tier(ctx, TierKey::Standard, true);
    }
    *sims += search.sims_evaluated;
    let native = par_map(&ALL_TIERS, |&tier| {
        let finalists = search.finalists(ctx, tier);
        let results = par_map(&finalists, |route| {
            eval_deep_finalist(
                ctx,
                &DeepFinalistJob {
                    tier,
                    hyp_idx: route.hyp_idx,
                    ctrl_slot: route.ctrl_slot,
                    cand_prog: &route.program,
                },
            )
        });
        let cost: u32 = results.iter().map(|out| out.sims).sum();
        let best = results
            .into_iter()
            .map(|out| out.winner)
            .max_by(|a, b| eval::rank(a).partial_cmp(&eval::rank(b)).unwrap());

        (best, cost)
    });
    let mut winners = Vec::new();
    for (win, cost) in native {
        *sims += cost;
        if let Some(win) = win {
            winners.push(win);
        }
    }
    if winners.len() != ALL_TIERS.len() {
        return Vec::new();
    }
    let easy = winners[0].clone();
    let refined = par_map(&winners, |w| {
        let mut winner = w.clone();
        let mut cost = 0;
        if w.report.tier != TierKey::Easy {
            for other in &winners {
                if other.report.tier == w.report.tier
                    || !other.valid
                    || w.ctrl_slot != other.ctrl_slot
                {
                    continue;
                }
                let other_metric = report_primary_metric(ctx.req.scenario, &other.report);
                if winner.valid
                    && other.report.charge_repeat_count < winner.report.charge_repeat_count
                    && other_metric
                        <= 1.03 * report_primary_metric(ctx.req.scenario, &winner.report)
                {
                    continue;
                }
                if other_metric <= report_primary_metric(ctx.req.scenario, &winner.report)
                    && !(w.report.tier == TierKey::Limit
                        && other.report.tier == TierKey::Easy
                        && other_metric >= 0.98 * winner.report.elapsed_dps)
                {
                    continue;
                }
                if let Some(adapted) = eval::retier(ctx, other, w.report.tier, &mut cost)
                    && (eval::rank(&adapted) > eval::rank(&winner)
                        || (w.report.tier == TierKey::Limit
                            && other.report.tier == TierKey::Easy
                            && other.report.charge_repeat_count >= 2
                            && !other.report.has_tail_variation
                            && winner.report.has_tail_variation))
                {
                    winner = adapted;
                }
            }
        }
        eval::finish_loadout(ctx, &mut winner, &mut cost);
        (winner, cost)
    });
    for (place, (w, cost)) in winners.iter_mut().zip(refined) {
        *place = w;
        *sims += cost;
    }
    let metric = |w: &WinningNative| report_primary_metric(ctx.req.scenario, &w.report);
    let clean = |w: &WinningNative| w.valid && is_clean_report(&w.report);
    // A stricter tier may reuse a clean, simpler solution directly. When going
    // the other way, recheck the destination's coverage and reserve thresholds.
    for i in (0..2).rev() {
        let current = &winners[i];
        let better = &winners[i + 1];
        let periodic =
            current.report.charge_repeat_count >= 2 && !current.report.has_tail_variation;
        let different_controller = current.ctrl_slot != better.ctrl_slot;
        let more_presses = current.report.button_press_count > better.report.button_press_count + 2;
        let floor = if i == 1
            && different_controller
            && periodic
            && better.report.has_tail_variation
            && ctx.req.gear_scope == GearScope::LockedOnly
        {
            0.90
        } else if i == 1
            || !periodic
            || more_presses
                && current.report.charge_repeat_count > better.report.charge_repeat_count
            || !better.report.has_tail_variation
                && better.report.charge_repeat_count >= current.report.charge_repeat_count
                && better.report.program.first().map(|p| p.section)
                    == current.report.program.first().map(|p| p.section)
        {
            1.0
        } else if !more_presses && (different_controller || better.report.has_tail_variation) {
            finalize::EASY_PERIODIC_DPS_FLOOR
        } else if different_controller {
            0.8
        } else {
            finalize::EASY_DPS_FLOOR
        };
        if clean(better)
            && (i != 0
                || !periodic
                || current
                    .report
                    .cues
                    .first()
                    .is_none_or(|c| c.press_elapsed_ms > 0)
                || better
                    .report
                    .cues
                    .first()
                    .is_some_and(|c| c.press_elapsed_ms == 0))
            && (!finalize::counters_attack(&current.report)
                || finalize::counters_attack(&better.report))
            && (!clean(current) || metric(current) < metric(better) * floor)
            && let Some(adapted) = eval::retier(ctx, better, ALL_TIERS[i], sims)
            && (!clean(current)
                || metric(&adapted) > metric(current)
                    && (ctx.req.scenario == ScenarioMode::Sustained
                        || eval::rank(&adapted) > eval::rank(current)))
        {
            winners[i] = adapted;
        }
    }
    if easy.valid
        && easy.report.charge_repeat_count >= 2
        && !easy.report.has_tail_variation
        && (winners[0].report.has_tail_variation
            || winners[0].report.button_press_count > winners[1].report.button_press_count)
        && easy.report.button_press_count <= winners[1].report.button_press_count
        && easy.report.elapsed_dps
            >= winners[1].report.elapsed_dps * finalize::EASY_PERIODIC_DPS_FLOOR
    {
        winners[0] = easy;
    }
    for i in 1..3 {
        if clean(&winners[i - 1])
            && (!clean(&winners[i]) || metric(&winners[i - 1]) > metric(&winners[i]))
        {
            winners[i] = winners[i - 1].clone();
            winners[i].report.tier = ALL_TIERS[i];
        }
    }
    winners
}
