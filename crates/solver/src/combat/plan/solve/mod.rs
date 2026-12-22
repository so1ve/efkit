mod context;
mod eval;
mod finalize;
mod loadout_opt;

pub(crate) use self::finalize::replay_combat;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    CombatSolveRequest, CombatSolveResponse, DerivedMovePolicyMode, GearScope,
    InstructionActionKind, ProgramInstruction, RoleIntent, ScenarioMode, TierKey,
    TierSolutionReport,
};
use crate::combat::build::domain::count_charge_pieces;
use crate::combat::plan::beam::SynthesizedProgram;
use crate::combat::plan::contract::TacticalHypothesis;
use crate::par_map;

use self::context::SolveContext;
use self::eval::{
    DeepFinalistJob, FastScreenJob, eval_beam_spec, eval_deep_finalist, eval_fast_screen,
    eval_pinned_hypothesis, try_weapon_upgrade_for_winner,
};
use self::finalize::{
    ALL_TIERS, CarryOverSolution, ProgSigKey, ProgStepSig, WinningNative,
    apply_carry_over_and_build_spec, build_final_tier_report, build_prog_sig, is_clean_report,
    tier_charge_cushion,
};
use self::loadout_opt::LoadoutOptOutcome;

struct ScreenedCandidate {
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

struct SolveCacheState {
    sims_evaluated: u32,
    beam_cand_cache: FxHashMap<(u8, u8, u8), Vec<SynthesizedProgram>>,
    fast_screen_cache: FxHashMap<ProgSigKey, LoadoutOptOutcome>,
    deep_opt_cache: FxHashMap<ProgSigKey, LoadoutOptOutcome>,
    std_winner_pair: Option<(usize, u8)>,
    carry_over_solutions: Vec<CarryOverSolution>,
}

impl SolveCacheState {
    fn new() -> Self {
        Self {
            sims_evaluated: 0,
            beam_cand_cache: FxHashMap::default(),
            fast_screen_cache: FxHashMap::default(),
            deep_opt_cache: FxHashMap::default(),
            std_winner_pair: None,
            carry_over_solutions: Vec::new(),
        }
    }

    fn synth_tier_for(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
    ) -> TierKey {
        let prep = &ctx.prepared_hyps[hyp_idx];
        if tier == TierKey::Easy {
            TierKey::Easy
        } else if !prep.has_zsp_cancel {
            TierKey::Limit
        } else if tier == TierKey::Standard {
            TierKey::Standard
        } else if self
            .std_winner_pair
            .is_none_or(|w| w == (hyp_idx, ctrl_slot))
        {
            TierKey::Limit
        } else {
            TierKey::Standard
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
        let synth_tier = self.synth_tier_for(ctx, tier, hyp_idx, ctrl_slot);
        let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
        let mut candidates = self.beam_cand_cache.get(&bkey).cloned().unwrap_or_default();
        if tier == TierKey::Easy {
            // Also include clean non-cancel candidates from Standard's beam so Easy preserves >= 90-95%
            // real DPS under its +9% charge cushion and >= 1.0s slack margin whenever pure 1-round
            // templates are suboptimal for a squad.
            let std_st = self.synth_tier_for(ctx, TierKey::Standard, hyp_idx, ctrl_slot);
            if let Some(std_cands) =
                self.beam_cand_cache
                    .get(&(hyp_idx as u8, ctrl_slot, std_st as u8))
            {
                for c in std_cands {
                    if !c.has_zero_sp_cancel || c.has_preferred_policy {
                        candidates.push(c.clone());
                    }
                }
            }
        }
        if tier == TierKey::Limit
            && prep.has_zsp_cancel
            && synth_tier == TierKey::Limit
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

    fn ensure_beams_for_tiers(&mut self, ctx: &SolveContext<'_>, tiers: &[TierKey]) {
        let mut specs = Vec::new();
        let mut seen: FxHashSet<(u8, u8, u8)> = FxHashSet::default();
        for &tier in tiers {
            for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = self.synth_tier_for(ctx, tier, hyp_idx, ctrl_slot);
                    let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                    if !self.beam_cand_cache.contains_key(&bkey) && seen.insert(bkey) {
                        specs.push((hyp_idx, ctrl_slot, synth_tier));
                    }
                }
            }
        }
        if specs.is_empty() {
            return;
        }
        let results = par_map(&specs, |&(hyp_idx, ctrl_slot, synth_tier)| {
            eval_beam_spec(ctx, hyp_idx, ctrl_slot, synth_tier)
        });
        for (bkey, programs) in results {
            self.beam_cand_cache.insert(bkey, programs);
        }
    }

    fn ensure_fast_screen_for_tier(
        &mut self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        cushion_milli: u16,
    ) {
        let mut jobs = Vec::new();
        let mut queued: FxHashSet<ProgSigKey> = FxHashSet::default();
        for (hyp_idx, hyp) in ctx.hypotheses.iter().enumerate() {
            let prep = &ctx.prepared_hyps[hyp_idx];
            for &ctrl_slot in &prep.ctrl_candidates {
                for cand in self.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && !cand.has_preferred_policy
                    {
                        continue;
                    }
                    let sig = build_prog_sig(&cand.program);
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        cushion_milli,
                        sig: sig.clone(),
                    };
                    if self.fast_screen_cache.contains_key(&skey) {
                        continue;
                    }
                    if let Some(reused) = find_reusable_zero_chg(
                        &self.fast_screen_cache,
                        hyp,
                        hyp_idx,
                        ctrl_slot,
                        cushion_milli,
                        &sig,
                    ) {
                        self.fast_screen_cache.insert(skey, reused);
                        continue;
                    }
                    if queued.insert(skey.clone()) {
                        jobs.push(FastScreenJob {
                            skey,
                            raw_program: cand.program,
                        });
                    }
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        let outcomes = par_map(&jobs, |job| eval_fast_screen(ctx, job));
        for out in outcomes {
            self.sims_evaluated += out.sims;
            self.fast_screen_cache
                .entry(out.skey)
                .or_insert(out.loadout);
        }
    }

    fn rank_screened_for_tier(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        cushion_milli: u16,
    ) -> Vec<ScreenedCandidate> {
        let req = ctx.req;
        let mut global_screened = Vec::new();
        let user_has_prefer = req
            .derived_policies
            .iter()
            .any(|dp| dp.mode == DerivedMovePolicyMode::Prefer);

        for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
            for &ctrl_slot in &prep.ctrl_candidates {
                for cand in self.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && !cand.has_preferred_policy
                    {
                        continue;
                    }
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        cushion_milli,
                        sig: build_prog_sig(&cand.program),
                    };
                    let Some((_, ad_prog, ad_dps, _)) = self.fast_screen_cache.get(&skey) else {
                        continue;
                    };
                    let ad_dps = *ad_dps;
                    let pref_rank_boost = if user_has_prefer && cand.has_preferred_policy {
                        ad_dps * 0.12
                    } else {
                        0.0
                    };
                    let rank_val = match tier {
                        TierKey::Easy => {
                            (ad_dps + pref_rank_boost)
                                * if cand.has_tail_variation { 0.975 } else { 1.0 }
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
                            ad_dps + pref_rank_boost + explicit_sub_ults
                                - (ad_prog.len() as f64) * 12.0
                        }
                        TierKey::Limit => ad_dps + pref_rank_boost,
                    };
                    global_screened.push(ScreenedCandidate {
                        rank_val,
                        hyp_idx,
                        ctrl_slot,
                        program: ad_prog.clone(),
                    });
                }
            }
        }
        global_screened.sort_by(|a, b| b.rank_val.total_cmp(&a.rank_val));
        global_screened
    }

    fn run_deep_finalists(
        &mut self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        cushion_milli: u16,
        screened: &[ScreenedCandidate],
    ) -> Option<WinningNative> {
        let top_screen_val = screened.first().map(|x| x.rank_val).unwrap_or(0.0);
        let fin_cap = 2;
        let mut cursor = 0usize;
        let mut seen_fin_keys: Vec<ProgSigKey> = Vec::with_capacity(4);
        let mut best_native: Option<WinningNative> = None;

        loop {
            let mut batch: Vec<DeepFinalistJob<'_>> = Vec::new();
            while cursor < screened.len() {
                let best_is_clean = best_native
                    .as_ref()
                    .is_some_and(|w| is_clean_report(&w.report));
                if seen_fin_keys.len() >= 4 {
                    break;
                }
                if seen_fin_keys.len() >= fin_cap && best_is_clean {
                    break;
                }
                let entry = &screened[cursor];
                if !seen_fin_keys.is_empty()
                    && best_is_clean
                    && entry.rank_val < top_screen_val * 0.96
                {
                    break;
                }
                if !batch.is_empty()
                    && (seen_fin_keys.len() >= fin_cap || entry.rank_val < top_screen_val * 0.96)
                {
                    break;
                }

                cursor += 1;
                let sig = build_prog_sig(&entry.program);
                let dkey = ProgSigKey {
                    hyp_idx: entry.hyp_idx as u8,
                    ctrl_slot: entry.ctrl_slot,
                    cushion_milli,
                    sig: sig.clone(),
                };
                if seen_fin_keys.contains(&dkey) {
                    continue;
                }
                seen_fin_keys.push(dkey.clone());

                let hyp = &ctx.hypotheses[entry.hyp_idx];
                let precomputed_base = if let Some(cached) = self.deep_opt_cache.get(&dkey) {
                    Some(cached.clone())
                } else if let Some(reused) = find_reusable_zero_chg(
                    &self.deep_opt_cache,
                    hyp,
                    entry.hyp_idx,
                    entry.ctrl_slot,
                    cushion_milli,
                    &sig,
                ) {
                    self.deep_opt_cache.insert(dkey.clone(), reused.clone());
                    Some(reused)
                } else {
                    None
                };

                batch.push(DeepFinalistJob {
                    tier,
                    hyp_idx: entry.hyp_idx,
                    ctrl_slot: entry.ctrl_slot,
                    cushion_milli,
                    dkey,
                    cand_prog: &entry.program,
                    precomputed_base,
                });

                if seen_fin_keys.len() >= fin_cap {
                    break;
                }
            }

            if batch.is_empty() {
                break;
            }

            let outcomes = par_map(&batch, |job| eval_deep_finalist(ctx, job));
            for out in outcomes {
                if let Some(bopt) = out.base_opt {
                    self.deep_opt_cache.entry(out.dkey).or_insert(bopt);
                }
                self.sims_evaluated += out.sims;
                if best_native
                    .as_ref()
                    .is_none_or(|prev| out.winner.obj > prev.obj)
                {
                    best_native = Some(out.winner);
                }
            }
        }

        best_native
    }
}

fn find_reusable_zero_chg(
    cache: &FxHashMap<ProgSigKey, LoadoutOptOutcome>,
    hyp: &TacticalHypothesis,
    hyp_idx: usize,
    ctrl_slot: u8,
    cushion_milli: u16,
    sig: &[ProgStepSig],
) -> Option<LoadoutOptOutcome> {
    ALL_TIERS
        .into_iter()
        .map(|t| (tier_charge_cushion(t) * 1000.0).round() as u16)
        .filter(|&prev_cm| prev_cm > cushion_milli)
        .find_map(|prev_cm| {
            let prev_key = ProgSigKey {
                hyp_idx: hyp_idx as u8,
                ctrl_slot,
                cushion_milli: prev_cm,
                sig: sig.to_vec(),
            };
            cache.get(&prev_key).and_then(|res| {
                // NEVER reuse a higher-cushion cache entry if it failed cushion feasibility
                // or dropped steps during dry-run sanitization!
                if !res.3 {
                    return None;
                }
                let unconstrained_zero_chg =
                    res.0.iter().zip(hyp.universes.iter()).all(|(inp, uopt)| {
                        uopt.as_ref().is_none_or(|u| u.is_fully_locked)
                            || (count_charge_pieces(&inp.equip_ids) == 0
                                && inp
                                    .equip_ids
                                    .iter()
                                    .filter(|id| id.contains("suit_usp02"))
                                    .count()
                                    < 3)
                    });
                unconstrained_zero_chg.then(|| res.clone())
            })
        })
}

fn solve_pinned_program(
    ctx: &SolveContext<'_>,
    sims_evaluated: &mut u32,
) -> Option<TierSolutionReport> {
    ctx.req.pinned_program.as_ref()?;
    let hyp_indices: Vec<usize> = (0..ctx.hypotheses.len()).collect();
    let results = par_map(&hyp_indices, |&hyp_idx| {
        eval_pinned_hypothesis(ctx, hyp_idx)
    });
    let mut best_pinned: Option<(bool, f64, TierSolutionReport)> = None;
    for (feas, dps, rep, sims) in results {
        *sims_evaluated += sims;
        if best_pinned
            .as_ref()
            .is_none_or(|(bf, bd, _)| (feas && !*bf) || (feas == *bf && dps > *bd))
        {
            best_pinned = Some((feas, dps, rep));
        }
    }
    best_pinned.map(|(_, _, rep)| rep)
}

pub(crate) fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let ctx = match SolveContext::build(req) {
        Ok(c) => c,
        Err(msg) => return CombatSolveResponse::err(msg),
    };

    let mut state = SolveCacheState::new();
    let pinned_solution = solve_pinned_program(&ctx, &mut state.sims_evaluated);

    // Pre-synthesize Easy + Standard beams upfront in one parallel batch (Easy inspects Standard's
    // clean non-cancel candidates, and for non-cancel squads Standard's beam IS Limit's beam).
    state.ensure_beams_for_tiers(&ctx, &[TierKey::Easy, TierKey::Standard]);

    let mut tier_final_specs = Vec::with_capacity(ALL_TIERS.len());
    for tier in ALL_TIERS {
        let cushion = tier_charge_cushion(tier);
        let cushion_milli = (cushion * 1000.0).round() as u16;

        state.ensure_beams_for_tiers(&ctx, &[tier]);
        state.ensure_fast_screen_for_tier(&ctx, tier, cushion_milli);

        let screened = state.rank_screened_for_tier(&ctx, tier, cushion_milli);
        let mut best_native = state.run_deep_finalists(&ctx, tier, cushion_milli, &screened);

        if req.gear_scope == GearScope::WeaponsAndEquips
            && let Some(ref mut winner) = best_native
        {
            try_weapon_upgrade_for_winner(&ctx, tier, cushion, winner, &mut state.sims_evaluated);
        }

        let (spec, winner_pair) = apply_carry_over_and_build_spec(
            &ctx,
            tier,
            cushion,
            best_native,
            &mut state.carry_over_solutions,
            &mut state.sims_evaluated,
        );
        if tier == TierKey::Standard {
            state.std_winner_pair = winner_pair;
        }
        tier_final_specs.push(spec);
    }

    let tiers_out = par_map(&tier_final_specs, |spec| {
        build_final_tier_report(&ctx, spec)
    });

    CombatSolveResponse {
        ok: true,
        error: None,
        tiers: tiers_out,
        pinned_solution,
        derived_policies: ctx.derived_policies,
        sims_evaluated: state.sims_evaluated,
        search_complete: true,
    }
}

#[cfg(test)]
mod tests {
    use crate::combat::api::{ResolvedRole, RoleIntent, SlotLoadoutInput};
    use crate::combat::build::panel::compute_squad_panels;
    use crate::combat::catalog::CATALOG;
    use crate::combat::engine::world::PreCompiledSquadTemplate;
    use crate::combat::plan::contract::select_controller_candidates;

    #[test]
    fn test_select_controller_candidates_prefers_cores_over_support() {
        let cat = &*CATALOG;
        let mk_input = |name: &str| {
            let o = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: o.id.clone(),
                operator_name: o.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: o
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| o.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: [String::new(), String::new(), String::new(), String::new()],
                equip_forge: 3,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let inputs = vec![
            mk_input("祀"),
            mk_input("汤汤"),
            mk_input("诀"),
            mk_input("梨诺"),
        ];
        let panels = compute_squad_panels(&inputs);
        let tmpl = PreCompiledSquadTemplate::build(&inputs, &panels);
        let squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::SubCore,
                ResolvedRole::SubCore,
                ResolvedRole::PrimaryCore,
                ResolvedRole::PureSupport,
            ],
        );
        let cands = select_controller_candidates(&squad, None);
        assert_eq!(
            cands.len(),
            2,
            "expected 2 controller candidates, got {cands:?}"
        );
        assert!(
            !cands.contains(&3),
            "PureSupport 梨诺 (slot 3) must not displace core/subcore candidates: {cands:?}"
        );
    }
}
