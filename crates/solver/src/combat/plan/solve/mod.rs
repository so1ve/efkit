mod context;
mod eval;
mod finalize;
mod loadout_opt;

pub(crate) use self::finalize::replay_combat;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatSolveRequest, CombatSolveResponse,
    GearScope, InstructionActionKind, ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode,
    TierKey, TierSolutionReport,
};
use crate::combat::plan::beam::SynthesizedProgram;
use crate::combat::plan::report_primary_metric;
use crate::par_map;

use self::context::SolveContext;
use self::eval::{
    DeepFinalistJob, FastScreenJob, eval_beam_spec, eval_deep_finalist, eval_fast_screen,
    eval_pinned_hypothesis, try_weapon_upgrade_for_winner,
};
use self::finalize::{
    ALL_TIERS, ProgSigKey, WinningNative, build_final_tier_report, is_clean_report,
    select_tier_solution,
};
use self::loadout_opt::{LoadoutOptOutcome, LoadoutPass, LoadoutScore};

struct ScreenedCandidate {
    clean: bool,
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

#[derive(Default)]
struct BeamCandidates {
    beam_cand_cache: FxHashMap<(u8, u8, u8), Vec<SynthesizedProgram>>,
}

struct TierSearch<'a> {
    beams: &'a BeamCandidates,
    sims_evaluated: u32,
    fast_screen_cache: FxHashMap<ProgSigKey, (Vec<ProgramInstruction>, f64, bool)>,
    deep_opt_cache: FxHashMap<ProgSigKey, LoadoutOptOutcome>,
}

impl BeamCandidates {
    fn synth_tier_for(ctx: &SolveContext<'_>, tier: TierKey, hyp_idx: usize) -> TierKey {
        if tier == TierKey::Standard && !ctx.prepared_hyps[hyp_idx].has_zsp_cancel {
            TierKey::Limit
        } else {
            tier
        }
    }

    fn candidates_for(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
    ) -> Vec<SynthesizedProgram> {
        let prep = &ctx.prepared_hyps[hyp_idx];
        let synth_tier = Self::synth_tier_for(ctx, tier, hyp_idx);
        let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
        let mut candidates = self.beam_cand_cache.get(&bkey).cloned().unwrap_or_default();
        if tier == TierKey::Easy {
            // Also include clean non-cancel candidates from Standard's beam so Easy preserves >= 90-95%
            // real DPS under its +9% charge cushion and >= 1.0s slack margin whenever pure 1-round
            // templates are suboptimal for a squad.
            let std_st = Self::synth_tier_for(ctx, TierKey::Standard, hyp_idx);
            if let Some(std_cands) =
                self.beam_cand_cache
                    .get(&(hyp_idx as u8, ctrl_slot, std_st as u8))
            {
                for c in std_cands {
                    if !c.has_zero_sp_cancel || c.preferred_count > 0 {
                        candidates.push(c.clone());
                    }
                }
            }
        }
        if tier == TierKey::Limit
            && prep.has_zsp_cancel
            && let Some(std_cands) =
                self.beam_cand_cache
                    .get(&(hyp_idx as u8, ctrl_slot, TierKey::Standard as u8))
        {
            candidates.extend(std_cands.iter().cloned());
        }
        if matches!(tier, TierKey::Standard | TierKey::Limit)
            && ctx.req.scenario == ScenarioMode::Sustained
            && let Some(easy_cands) =
                self.beam_cand_cache
                    .get(&(hyp_idx as u8, ctrl_slot, TierKey::Easy as u8))
        {
            candidates.extend(easy_cands.iter().cloned());
        }
        candidates
    }

    fn ensure_beams_for_tiers(&mut self, ctx: &SolveContext<'_>, fixed: Option<&SolveContext<'_>>) {
        let mut specs = Vec::new();
        let mut seen: FxHashSet<(u8, u8, u8)> = FxHashSet::default();
        for tier in ALL_TIERS {
            for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = Self::synth_tier_for(ctx, tier, hyp_idx);
                    let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                    let extending = self.beam_cand_cache.contains_key(&bkey);
                    if extending
                        && fixed.is_some_and(|base| {
                            let prev = &base.prepared_hyps[hyp_idx];
                            prep.envelopes == prev.envelopes
                                || ctx.req.scenario == ScenarioMode::HotBurst
                        })
                    {
                        continue;
                    }
                    if seen.insert(bkey) {
                        specs.push((hyp_idx, ctrl_slot, synth_tier, extending));
                    }
                }
            }
        }
        if specs.is_empty() {
            return;
        }
        let results = par_map(&specs, |&(hyp_idx, ctrl_slot, synth_tier, extending)| {
            eval_beam_spec(ctx, hyp_idx, ctrl_slot, synth_tier, extending)
        });
        for (bkey, programs) in results {
            self.beam_cand_cache
                .entry(bkey)
                .or_default()
                .extend(programs);
        }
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
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && cand.preferred_count == 0
                    {
                        continue;
                    }
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        program: cand.program,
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
        if !exhaustive && ctx.req.gear_scope != GearScope::LockedOnly {
            jobs.sort_by(|a, b| b.beam_score.total_cmp(&a.beam_score));
            let mut counts = FxHashMap::default();
            let leading_pair = (jobs[0].skey.hyp_idx, jobs[0].skey.ctrl_slot);
            let mut rank = 0;
            jobs.retain(|job| {
                rank += 1;
                let pair = (job.skey.hyp_idx, job.skey.ctrl_slot);
                let count = counts.entry(pair).or_insert(0);
                *count += 1;
                let ctrl = &ctx.prepared_hyps[pair.0 as usize].seed_squad[pair.1 as usize];
                *count == 1
                    || rank <= 8
                    || (pair == leading_pair && *count <= 24)
                    || (ctrl.role == ResolvedRole::PrimaryCore && *count <= 10)
            });
        }
        let outcomes = par_map(&jobs, |job| eval_fast_screen(ctx, job));
        for out in outcomes {
            self.sims_evaluated += out.sims;
            self.fast_screen_cache
                .entry(out.skey)
                .or_insert((out.program, out.score, out.clean));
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
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && cand.preferred_count == 0
                    {
                        continue;
                    }
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        program: cand.program,
                    };
                    let Some((ad_prog, ad_dps, clean)) = self.fast_screen_cache.get(&skey) else {
                        continue;
                    };
                    let ad_dps = *ad_dps;
                    let ranked_dps = finalize::preference_score(ad_dps, cand.preferred_count);
                    let rank_val = match tier {
                        TierKey::Easy => {
                            ranked_dps * if cand.has_tail_variation { 0.975 } else { 1.0 }
                                - (ad_prog.len() as f64) * 35.0
                        }
                        TierKey::Standard => {
                            let explicit_sub_ults: f64 = req
                                .squad
                                .iter()
                                .enumerate()
                                .take(4)
                                .filter(|(_, inp)| inp.role_intent == RoleIntent::SubCore)
                                .map(|(si, _)| {
                                    let has_u = ad_prog.iter().any(|p| {
                                        p.slot as usize == si
                                            && p.action == InstructionActionKind::Ultimate
                                    });
                                    if has_u { ad_dps * 0.14 } else { 0.0 }
                                })
                                .sum();
                            ranked_dps + explicit_sub_ults - (ad_prog.len() as f64) * 12.0
                        }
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

    fn run_deep_finalists(
        &mut self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        screened: &[ScreenedCandidate],
    ) -> Option<WinningNative> {
        let top_screen_val = screened.first().map(|x| x.rank_val).unwrap_or(0.0);
        // When another controller is effectively tied, leave room for a
        // second route from the leading branch as well as the challenger.
        let competing_controllers = screened
            .get(1)
            .is_some_and(|second| second.ctrl_slot != screened[0].ctrl_slot);
        let close_race = competing_controllers && screened[1].rank_val >= top_screen_val * 0.98;
        let min_rank = top_screen_val
            * if tier == TierKey::Standard && competing_controllers && !close_race {
                0.98
            } else {
                0.90
            };
        let fin_cap = if close_race { 3 } else { 2 };
        let mut cursor = 0usize;
        let mut order: Vec<_> = screened.iter().collect();
        let mut seen_fin_keys: Vec<ProgSigKey> = Vec::with_capacity(4);
        let mut best_native: Option<WinningNative> = None;

        loop {
            let mut batch: Vec<DeepFinalistJob<'_>> = Vec::new();
            // If the first finalists cannot provide a clean solution, compare
            // additional routes in pairs until a clean winner emerges.
            let recovering = best_native
                .as_ref()
                .is_some_and(|w| !is_clean_report(&w.report));
            while cursor < order.len() {
                let entry = order[cursor];
                if !recovering
                    && (seen_fin_keys.len() >= fin_cap
                        || (!seen_fin_keys.is_empty() && entry.rank_val < min_rank))
                {
                    break;
                }

                cursor += 1;
                let dkey = ProgSigKey {
                    hyp_idx: entry.hyp_idx as u8,
                    ctrl_slot: entry.ctrl_slot,
                    program: entry.program.clone(),
                };
                if seen_fin_keys.contains(&dkey) {
                    continue;
                }
                seen_fin_keys.push(dkey.clone());

                let precomputed_base = self.deep_opt_cache.get(&dkey).cloned();
                batch.push(DeepFinalistJob {
                    tier,
                    hyp_idx: entry.hyp_idx,
                    ctrl_slot: entry.ctrl_slot,
                    dkey,
                    cand_prog: &entry.program,
                    precomputed_base,
                });

                // Compare a high-scoring repair with a clean fallback.
                if recovering && batch.len() == 2 {
                    break;
                }
            }

            if batch.is_empty() {
                break;
            }

            let outcomes = par_map(&batch, |job| eval_deep_finalist(ctx, job));
            self.sims_evaluated += outcomes.iter().map(|out| out.sims).sum::<u32>();
            for out in outcomes {
                if let Some(bopt) = out.base_opt {
                    self.deep_opt_cache.entry(out.dkey).or_insert(bopt);
                }
                if best_native.as_ref().is_none_or(|prev| {
                    (
                        out.winner.report.feasible,
                        finalize::preference_score(out.winner.obj, out.winner.preferred_count),
                    ) > (
                        prev.report.feasible,
                        finalize::preference_score(prev.obj, prev.preferred_count),
                    )
                }) {
                    best_native = Some(out.winner);
                }
            }
            // Advancing an Ultimate can repair an audit on a stronger route.
            // Keep that route in the recovery batch alongside a clean screen.
            if !recovering
                && cursor < order.len()
                && best_native
                    .as_ref()
                    .is_some_and(|w| !is_clean_report(&w.report))
            {
                order[cursor + 1..].sort_by_key(|entry| !entry.clean);
            }
        }

        best_native.map(|winner| eval::refine_finalist(ctx, winner, &mut self.sims_evaluated))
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
    if ctx.hypotheses.is_empty()
        || req.gear_scope == GearScope::LockedOnly
        || (ctx.hypotheses.iter().any(|hyp| {
            panels.iter().enumerate().take(4).all(|(idx, p)| {
                p.as_ref()
                    .is_none_or(|p| hyp.stances[idx] == p.report.stance_id)
            })
        }) && req.squad.iter().zip(&panels).all(|(slot, panel)| {
            panel
                .as_ref()
                .is_none_or(|p| crate::combat::build::domain::panel_satisfies_suit_lock(slot, p))
        }))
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
        let jobs: Vec<_> = search
            .prepared_hyps
            .iter()
            .enumerate()
            .flat_map(|(i, prep)| prep.ctrl_candidates.iter().map(move |&ctrl| (i, ctrl)))
            .collect();
        par_map(&jobs, |&(i, ctrl)| {
            eval_pinned_hypothesis(search, &req.squad, i, ctrl)
        })
    };
    if req.gear_scope != GearScope::LockedOnly {
        results.extend(optimize(ctx));
    }
    let score = |rep: &TierSolutionReport| {
        LoadoutScore::from_execution(
            rep.feasible,
            rep.cues
                .iter()
                .filter(|c| c.blocked_reason.is_none())
                .count(),
            &rep.charge_by_slot,
            report_primary_metric(req.scenario, rep),
        )
    };
    let mut select = |mut best: Option<TierSolutionReport>,
                      results: Vec<(TierSolutionReport, u32)>| {
        for (rep, sims) in results {
            *sims_evaluated += sims;
            if best.as_ref().is_none_or(|prev| score(&rep) > score(prev)) {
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

pub(crate) fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let ctx = match SolveContext::build(req) {
        Ok(c) => c,
        Err(msg) => return CombatSolveResponse::err(msg),
    };

    let mut sims_evaluated = 0;
    let pinned_solution = solve_pinned_program(&ctx, &mut sims_evaluated);
    let mut beams = BeamCandidates::default();
    let mut baseline = Vec::new();
    if req.gear_scope == GearScope::WeaponsAndEquips {
        let mut fixed_request = req.clone();
        fixed_request.gear_scope = GearScope::KeepWeapons;
        let fixed = ctx.keep_weapons(&fixed_request);
        beams.ensure_beams_for_tiers(&fixed, None);
        baseline = solve_tiers(&fixed, &beams, &[], &mut sims_evaluated);
        beams.ensure_beams_for_tiers(&ctx, Some(&fixed));
    } else {
        beams.ensure_beams_for_tiers(&ctx, None);
    }
    let winners = solve_tiers(&ctx, &beams, &baseline, &mut sims_evaluated);
    if winners.len() != ALL_TIERS.len() {
        return CombatSolveResponse {
            pinned_solution,
            sims_evaluated,
            derived_policies: ctx.derived_policies,
            ..CombatSolveResponse::err(CombatError::simple(CombatErrorCode::NoFeasibleSolution))
        };
    }
    let tiers_out = par_map(&winners, |spec| build_final_tier_report(&ctx, spec));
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
    baseline: &[WinningNative],
    sims_evaluated: &mut u32,
) -> Vec<WinningNative> {
    let req = ctx.req;
    // Each tier ranks and adapts its own trajectories. Only the final
    // comparison with simpler tiers needs to run in order.
    let mut native = par_map(&ALL_TIERS, |&tier| {
        let mut state = TierSearch {
            beams,
            sims_evaluated: 0,
            fast_screen_cache: FxHashMap::default(),
            deep_opt_cache: FxHashMap::default(),
        };
        state.ensure_fast_screen_for_tier(ctx, tier, false);
        let mut screened = state.rank_screened_for_tier(ctx, tier);
        // Locked finalists only need burst polishing. Finish each branch
        // separately so a clean leader cannot stop another branch's recovery.
        let mut best_native = if tier == TierKey::Limit && req.gear_scope == GearScope::LockedOnly {
            screened.sort_by_key(|c| (c.hyp_idx, c.ctrl_slot));
            screened
                .chunk_by(|a, b| (a.hyp_idx, a.ctrl_slot) == (b.hyp_idx, b.ctrl_slot))
                .filter_map(|branch| state.run_deep_finalists(ctx, tier, branch))
                .max_by(|a, b| {
                    a.report.feasible.cmp(&b.report.feasible).then_with(|| {
                        finalize::preference_score(a.obj, a.preferred_count)
                            .total_cmp(&finalize::preference_score(b.obj, b.preferred_count))
                    })
                })
        } else {
            state.run_deep_finalists(ctx, tier, &screened)
        };
        if req.gear_scope != GearScope::LockedOnly
            && best_native.as_ref().is_none_or(|b| !b.report.feasible)
        {
            state.ensure_fast_screen_for_tier(ctx, tier, true);
            screened = state.rank_screened_for_tier(ctx, tier);
            best_native = state.run_deep_finalists(ctx, tier, &screened);
        }
        if req.gear_scope == GearScope::WeaponsAndEquips
            && let Some(ref mut winner) = best_native
        {
            try_weapon_upgrade_for_winner(
                ctx,
                LoadoutPass::UpgradeWeapons,
                winner,
                &mut state.sims_evaluated,
            );

            // Screening uses the seed weapons. Compare primary-controlled paths in
            // other stances after they have had the same chance to change weapons.
            let mut tried = FxHashSet::default();
            tried.insert(ctx.hypotheses[winner.hyp_idx].stances);
            for candidate in &screened {
                let squad = &ctx.prepared_hyps[candidate.hyp_idx].seed_squad;
                if squad[candidate.ctrl_slot as usize].role != ResolvedRole::PrimaryCore
                    || !tried.insert(ctx.hypotheses[candidate.hyp_idx].stances)
                {
                    continue;
                }
                let Some(mut other) =
                    state.run_deep_finalists(ctx, tier, std::slice::from_ref(candidate))
                else {
                    continue;
                };
                try_weapon_upgrade_for_winner(
                    ctx,
                    LoadoutPass::UpgradeWeapons,
                    &mut other,
                    &mut state.sims_evaluated,
                );
                if is_clean_report(&other.report)
                    && (!is_clean_report(&winner.report)
                        || finalize::preference_score(other.obj, other.preferred_count)
                            > finalize::preference_score(winner.obj, winner.preferred_count))
                {
                    *winner = other;
                }
            }
        }

        (best_native, state.sims_evaluated)
    });
    // A polished Standard burst can outperform every shared raw template.
    // Apply the Easy DPS floor after polishing, using Easy's own reserve.
    if let (Some(easy), Some(standard)) = (&native[0].0, &native[1].0)
        && is_clean_report(&standard.report)
        && report_primary_metric(req.scenario, &easy.report)
            < finalize::EASY_DPS_FLOOR * report_primary_metric(req.scenario, &standard.report)
        && let Some(adapted) = select_tier_solution(
            ctx,
            TierKey::Easy,
            TierKey::Easy.charge_cushion(),
            None,
            std::slice::from_ref(standard),
            sims_evaluated,
        )
        && is_clean_report(&adapted.report)
        && finalize::preference_score(
            report_primary_metric(req.scenario, &adapted.report),
            adapted.preferred_count,
        ) > finalize::preference_score(
            report_primary_metric(req.scenario, &easy.report),
            easy.preferred_count,
        )
    {
        native[0].0 = Some(adapted);
    }
    let mut winners = Vec::with_capacity(ALL_TIERS.len());
    for (tier, (best, sims)) in ALL_TIERS.into_iter().zip(native) {
        *sims_evaluated += sims;
        let Some(mut winner) = select_tier_solution(
            ctx,
            tier,
            tier.charge_cushion(),
            best,
            &winners,
            sims_evaluated,
        ) else {
            break;
        };
        // Keep the full incumbent through shortlist pruning, gear adaptation
        // and cross-tier carry. A wider search must never lower achievable DPS.
        if let Some(fixed) = baseline.get(winners.len())
            && (
                fixed.report.feasible,
                report_primary_metric(req.scenario, &fixed.report),
            ) > (
                winner.report.feasible,
                report_primary_metric(req.scenario, &winner.report),
            )
        {
            winner = fixed.clone();
        }
        if req.gear_scope == GearScope::WeaponsAndEquips {
            try_weapon_upgrade_for_winner(
                ctx,
                LoadoutPass::RecheckWeapons,
                &mut winner,
                sims_evaluated,
            );
        }
        eval::insert_endgame_ultimates(ctx, &mut winner, sims_evaluated);
        winners.push(winner);
    }
    winners
}
