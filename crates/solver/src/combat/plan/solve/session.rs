use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    CombatSolveResponse, DerivedMovePolicyMode, GearScope, InstructionActionKind,
    ProgramInstruction, RoleIntent, ScenarioMode, SlotLoadoutInput, TierKey, TierSolutionReport,
};
use crate::combat::build::domain::count_charge_pieces;
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::plan::beam::SynthesizedProgram;
use crate::combat::plan::contract::TacticalHypothesis;
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::finalize::{
    ALL_TIERS, ProgSigKey, ProgStepSig, build_prog_sig, is_clean_report, role_reports_for_squad,
    tier_charge_cushion, tier_objective_score,
};
use super::loadout_opt::{LoadoutOptOutcome, LoadoutOptRequest, optimize_loadout_for_program};
use super::shard_exec::{
    DeepFinalistResult, DeepFinalistTask, FastScreenResult, FastScreenTask, SharedSolveEnv,
    SolveShardResult, SolveShardTask, TierFinalWinner, WeaponUpgradePayload, WeaponUpgradeTask,
};

pub(super) enum SolveSessionStep {
    Pending(Vec<SolveShardTask>),
    Done(Box<CombatSolveResponse>),
}

enum TierStage {
    EnsureBeams,
    EnsureFastScreen,
    RankAndStartFinalists,
    ContinueFinalists,
    WeaponUpgrade,
    CarryOverAndRecord,
}

struct WinningNative {
    obj: f64,
    report: TierSolutionReport,
    hyp_idx: usize,
    ctrl_slot: u8,
    inputs: Vec<SlotLoadoutInput>,
    program: Vec<ProgramInstruction>,
}

struct CachedFinalistOutcome {
    obj: f64,
    report: TierSolutionReport,
    hyp_idx: usize,
    ctrl_slot: u8,
    inputs: Vec<SlotLoadoutInput>,
    program: Vec<ProgramInstruction>,
    sims: u32,
}

struct ScreenedCandidate {
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

struct CarryOverSolution {
    hyp_idx: usize,
    ctrl_slot: u8,
    inputs: Vec<SlotLoadoutInput>,
    program: Vec<ProgramInstruction>,
    dps: f64,
}

struct TierFinalSpec {
    tier: TierKey,
    winner: Option<TierFinalWinner>,
}

pub(super) struct ParallelSolveSession {
    env: Arc<SharedSolveEnv>,
    sims_evaluated: u32,
    pinned_results: Vec<(usize, bool, f64, TierSolutionReport)>,
    pinned_solution: Option<TierSolutionReport>,
    beam_cand_cache: FxHashMap<(u8, u8, u8), Vec<SynthesizedProgram>>,
    fast_screen_cache: FxHashMap<ProgSigKey, LoadoutOptOutcome>,
    deep_opt_cache: FxHashMap<ProgSigKey, LoadoutOptOutcome>,
    deep_fin_cache: FxHashMap<(u8, ProgSigKey), CachedFinalistOutcome>,
    in_initial_preload: bool,
    preload_fast_screen_done: bool,
    cur_tier_idx: usize,
    tier_stage: TierStage,
    cur_screened: Vec<ScreenedCandidate>,
    cur_screen_cursor: usize,
    cur_seen_fin_keys: Vec<ProgSigKey>,
    cur_best_native: Option<WinningNative>,
    std_winner_pair: Option<(usize, u8)>,
    carry_over_solutions: Vec<CarryOverSolution>,
    tier_final_specs: Vec<TierFinalSpec>,
    awaiting_final_reports: bool,
    final_reports_buf: [Option<TierSolutionReport>; 3],
}

impl ParallelSolveSession {
    pub fn new(env: Arc<SharedSolveEnv>) -> Self {
        Self {
            env,
            sims_evaluated: 0,
            pinned_results: Vec::new(),
            pinned_solution: None,
            beam_cand_cache: FxHashMap::default(),
            fast_screen_cache: FxHashMap::default(),
            deep_opt_cache: FxHashMap::default(),
            deep_fin_cache: FxHashMap::default(),
            in_initial_preload: true,
            preload_fast_screen_done: false,
            cur_tier_idx: 0,
            tier_stage: TierStage::EnsureBeams,
            cur_screened: Vec::new(),
            cur_screen_cursor: 0,
            cur_seen_fin_keys: Vec::with_capacity(4),
            cur_best_native: None,
            std_winner_pair: None,
            carry_over_solutions: Vec::new(),
            tier_final_specs: Vec::with_capacity(3),
            awaiting_final_reports: false,
            final_reports_buf: [None, None, None],
        }
    }

    fn synth_tier_for(&self, tier: TierKey, hyp_idx: usize, ctrl_slot: u8) -> TierKey {
        let prep = &self.env.prepared_hyps[hyp_idx];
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
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
    ) -> Vec<SynthesizedProgram> {
        let prep = &self.env.prepared_hyps[hyp_idx];
        let synth_tier = self.synth_tier_for(tier, hyp_idx, ctrl_slot);
        let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
        let mut candidates = self.beam_cand_cache.get(&bkey).cloned().unwrap_or_default();
        if tier == TierKey::Easy {
            // Also include clean non-cancel candidates from Standard's beam so Easy preserves >= 90-95%
            // real DPS under its +9% charge cushion and >= 1.0s slack margin whenever pure 1-round
            // templates are suboptimal for a squad.
            let std_st = self.synth_tier_for(TierKey::Standard, hyp_idx, ctrl_slot);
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
            && self.env.req.scenario == ScenarioMode::Sustained
            && let Some(easy_cands) =
                self.beam_cand_cache
                    .get(&(hyp_idx as u8, ctrl_slot, TierKey::Easy as u8))
        {
            candidates.extend(easy_cands.iter().cloned());
        }
        candidates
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

    pub fn start(&mut self) -> SolveSessionStep {
        let mut tasks = Vec::new();
        if self.env.req.pinned_program.is_some() {
            for hyp_idx in 0..self.env.hypotheses.len() {
                tasks.push(SolveShardTask::Pinned { hyp_idx });
            }
        }
        let mut seen_beams: FxHashSet<(u8, u8, u8)> = FxHashSet::default();
        for tier in ALL_TIERS {
            for (hyp_idx, prep) in self.env.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = self.synth_tier_for(tier, hyp_idx, ctrl_slot);
                    let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                    if seen_beams.insert(bkey) {
                        tasks.push(SolveShardTask::Beam {
                            hyp_idx,
                            ctrl_slot,
                            synth_tier,
                        });
                    }
                }
            }
        }
        if !tasks.is_empty() {
            return SolveSessionStep::Pending(tasks);
        }
        self.in_initial_preload = false;
        self.advance()
    }

    pub fn resume(&mut self, results: Vec<SolveShardResult>) -> SolveSessionStep {
        for res in results {
            self.ingest_shard_result(res);
        }
        self.advance()
    }

    fn ingest_shard_result(&mut self, res: SolveShardResult) {
        match res {
            SolveShardResult::Pinned {
                hyp_idx,
                feasible,
                dps,
                report,
                sims,
            } => {
                self.sims_evaluated += sims;
                self.pinned_results.push((hyp_idx, feasible, dps, *report));
            }
            SolveShardResult::Beam {
                hyp_idx,
                ctrl_slot,
                synth_tier,
                programs,
            } => {
                self.beam_cand_cache
                    .insert((hyp_idx as u8, ctrl_slot, synth_tier as u8), programs);
            }
            SolveShardResult::FastScreen(r) => {
                let FastScreenResult {
                    hyp_idx,
                    ctrl_slot,
                    cushion_milli,
                    sig,
                    opt_inputs,
                    clean_prog,
                    dps,
                    cushion_ok,
                    sims,
                } = *r;
                self.sims_evaluated += sims;
                let skey = ProgSigKey {
                    hyp_idx: hyp_idx as u8,
                    ctrl_slot,
                    cushion_milli,
                    sig,
                };
                self.fast_screen_cache
                    .entry(skey)
                    .or_insert((opt_inputs, clean_prog, dps, cushion_ok));
            }
            SolveShardResult::DeepFinalist(r) => {
                let DeepFinalistResult {
                    tier,
                    hyp_idx,
                    ctrl_slot,
                    cushion_milli,
                    sig,
                    base_opt,
                    obj,
                    report,
                    final_inputs,
                    final_prog,
                    sims,
                } = *r;
                let dkey = ProgSigKey {
                    hyp_idx: hyp_idx as u8,
                    ctrl_slot,
                    cushion_milli,
                    sig,
                };
                if let Some(bopt) = base_opt {
                    self.deep_opt_cache.entry(dkey.clone()).or_insert(bopt);
                }
                if self.cur_tier_idx < ALL_TIERS.len() && tier == ALL_TIERS[self.cur_tier_idx] {
                    self.sims_evaluated += sims;
                    if self
                        .cur_best_native
                        .as_ref()
                        .is_none_or(|prev| obj > prev.obj)
                    {
                        self.cur_best_native = Some(WinningNative {
                            obj,
                            report: *report,
                            hyp_idx,
                            ctrl_slot,
                            inputs: final_inputs,
                            program: final_prog,
                        });
                    }
                } else {
                    self.deep_fin_cache.insert(
                        (tier as u8, dkey),
                        CachedFinalistOutcome {
                            obj,
                            report: *report,
                            hyp_idx,
                            ctrl_slot,
                            inputs: final_inputs,
                            program: final_prog,
                            sims,
                        },
                    );
                }
            }
            SolveShardResult::WeaponUpgrade {
                tier: _,
                upgraded,
                sims,
            } => {
                self.sims_evaluated += sims;
                if let (Some(wpn), Some(keep)) = (upgraded, self.cur_best_native.as_mut()) {
                    let WeaponUpgradePayload {
                        obj: wpn_obj,
                        report: wpn_rep,
                        inputs: wpn_inputs,
                        program: wpn_prog,
                    } = *wpn;
                    let keep_clean = is_clean_report(&keep.report);
                    let wpn_clean = is_clean_report(&wpn_rep);
                    if wpn_rep.feasible
                        && (wpn_clean || !keep_clean)
                        && wpn_rep.elapsed_dps + 1e-4 >= keep.report.elapsed_dps
                        && wpn_obj + 1e-3 >= keep.obj
                    {
                        keep.obj = wpn_obj;
                        keep.report = *wpn_rep;
                        keep.inputs = wpn_inputs;
                        keep.program = wpn_prog;
                    }
                }
            }
            SolveShardResult::FinalReport { tier_idx, report } => {
                if tier_idx < 3 {
                    self.final_reports_buf[tier_idx] = Some(*report);
                }
            }
        }
    }

    fn run_initial_preload(&mut self) -> Option<SolveSessionStep> {
        self.in_initial_preload = false;
        if !self.pinned_results.is_empty() {
            self.pinned_results.sort_by_key(|x| x.0);
            let mut best_pinned: Option<(bool, f64, TierSolutionReport)> = None;
            for (_, feas, dps, rep) in self.pinned_results.drain(..) {
                if best_pinned
                    .as_ref()
                    .is_none_or(|(bf, bd, _)| (feas && !*bf) || (feas == *bf && dps > *bd))
                {
                    best_pinned = Some((feas, dps, rep));
                }
            }
            self.pinned_solution = best_pinned.map(|(_, _, r)| r);
        }

        // Preload parallel FastScreen batch across Easy, non-overlapping Standard,
        // and (when no hypothesis uses zero-SP cancel) non-overlapping Limit!
        if self.preload_fast_screen_done {
            return None;
        }
        self.preload_fast_screen_done = true;
        let mut tasks = Vec::new();
        let mut seen_sigs: FxHashSet<(u8, u8, Vec<ProgStepSig>)> = FxHashSet::default();
        let mut queued_keys: FxHashSet<ProgSigKey> = FxHashSet::default();
        let any_zsp_cancel = self.env.prepared_hyps.iter().any(|p| p.has_zsp_cancel);
        let preload_tiers: &[TierKey] = if any_zsp_cancel {
            &[TierKey::Easy, TierKey::Standard]
        } else {
            &ALL_TIERS
        };

        for &tier in preload_tiers {
            let cushion_milli = (tier_charge_cushion(tier) * 1000.0).round() as u16;
            for (hyp_idx, prep) in self.env.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    let cands = self.candidates_for(tier, hyp_idx, ctrl_slot);
                    for cand in cands {
                        if tier != TierKey::Limit
                            && cand.has_zero_sp_cancel
                            && !cand.has_preferred_policy
                        {
                            continue;
                        }
                        let sig = build_prog_sig(&cand.program);
                        if !seen_sigs.insert((hyp_idx as u8, ctrl_slot, sig.clone())) {
                            continue;
                        }
                        let skey = ProgSigKey {
                            hyp_idx: hyp_idx as u8,
                            ctrl_slot,
                            cushion_milli,
                            sig,
                        };
                        if queued_keys.insert(skey) {
                            tasks.push(SolveShardTask::FastScreen(Box::new(FastScreenTask {
                                hyp_idx,
                                ctrl_slot,
                                cushion_milli,
                                raw_program: cand.program,
                            })));
                        }
                    }
                }
            }
        }
        (!tasks.is_empty()).then_some(SolveSessionStep::Pending(tasks))
    }

    fn finish_final_reports(&mut self) -> SolveSessionStep {
        let tiers_out: Vec<TierSolutionReport> = self
            .final_reports_buf
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        SolveSessionStep::Done(Box::new(CombatSolveResponse {
            ok: true,
            error: None,
            tiers: tiers_out,
            pinned_solution: self.pinned_solution.take(),
            derived_policies: self.env.derived_policies.clone(),
            sims_evaluated: self.sims_evaluated,
            search_complete: true,
        }))
    }

    fn stage_ensure_beams(&mut self, tier: TierKey) -> Option<SolveSessionStep> {
        let mut beam_tasks = Vec::new();
        let mut seen_b: FxHashSet<(u8, u8, u8)> = FxHashSet::default();
        for (hyp_idx, prep) in self.env.prepared_hyps.iter().enumerate() {
            for &ctrl_slot in &prep.ctrl_candidates {
                let synth_tier = self.synth_tier_for(tier, hyp_idx, ctrl_slot);
                let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                if !self.beam_cand_cache.contains_key(&bkey) && seen_b.insert(bkey) {
                    beam_tasks.push(SolveShardTask::Beam {
                        hyp_idx,
                        ctrl_slot,
                        synth_tier,
                    });
                }
            }
        }
        self.tier_stage = TierStage::EnsureFastScreen;
        (!beam_tasks.is_empty()).then_some(SolveSessionStep::Pending(beam_tasks))
    }

    fn stage_ensure_fast_screen(
        &mut self,
        tier: TierKey,
        cushion_milli: u16,
    ) -> Option<SolveSessionStep> {
        let mut fs_tasks = Vec::new();
        let mut queued: FxHashSet<ProgSigKey> = FxHashSet::default();
        for (hyp_idx, hyp) in self.env.hypotheses.iter().enumerate() {
            let prep = &self.env.prepared_hyps[hyp_idx];
            for &ctrl_slot in &prep.ctrl_candidates {
                let cands = self.candidates_for(tier, hyp_idx, ctrl_slot);
                for cand in cands {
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
                    if let Some(reused) = Self::find_reusable_zero_chg(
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
                    if queued.insert(skey) {
                        fs_tasks.push(SolveShardTask::FastScreen(Box::new(FastScreenTask {
                            hyp_idx,
                            ctrl_slot,
                            cushion_milli,
                            raw_program: cand.program,
                        })));
                    }
                }
            }
        }
        self.tier_stage = TierStage::RankAndStartFinalists;
        (!fs_tasks.is_empty()).then_some(SolveSessionStep::Pending(fs_tasks))
    }

    fn stage_continue_finalists(
        &mut self,
        tier: TierKey,
        cushion_milli: u16,
    ) -> Option<SolveSessionStep> {
        let top_screen_val = self.cur_screened.first().map(|x| x.rank_val).unwrap_or(0.0);
        let fin_cap = 2;

        let mut fin_tasks = Vec::new();
        while self.cur_screen_cursor < self.cur_screened.len() {
            let best_is_clean = self
                .cur_best_native
                .as_ref()
                .is_some_and(|w| is_clean_report(&w.report));
            if self.cur_seen_fin_keys.len() >= 4 {
                break;
            }
            if self.cur_seen_fin_keys.len() >= fin_cap && best_is_clean {
                break;
            }
            let cand_entry = &self.cur_screened[self.cur_screen_cursor];
            let scr_val = cand_entry.rank_val;
            let hyp_idx = cand_entry.hyp_idx;
            let ctrl_slot = cand_entry.ctrl_slot;
            let cand_prog = &cand_entry.program;
            if !self.cur_seen_fin_keys.is_empty()
                && best_is_clean
                && scr_val < top_screen_val * 0.96
            {
                break;
            }
            if !fin_tasks.is_empty()
                && (self.cur_seen_fin_keys.len() >= fin_cap || scr_val < top_screen_val * 0.96)
            {
                break;
            }

            self.cur_screen_cursor += 1;
            let sig = build_prog_sig(cand_prog);
            let dkey = ProgSigKey {
                hyp_idx: hyp_idx as u8,
                ctrl_slot,
                cushion_milli,
                sig: sig.clone(),
            };
            if self.cur_seen_fin_keys.contains(&dkey) {
                continue;
            }
            self.cur_seen_fin_keys.push(dkey.clone());

            if let Some(cached) = self.deep_fin_cache.remove(&(tier as u8, dkey.clone())) {
                self.sims_evaluated += cached.sims;
                if self
                    .cur_best_native
                    .as_ref()
                    .is_none_or(|prev| cached.obj > prev.obj)
                {
                    self.cur_best_native = Some(WinningNative {
                        obj: cached.obj,
                        report: cached.report,
                        hyp_idx: cached.hyp_idx,
                        ctrl_slot: cached.ctrl_slot,
                        inputs: cached.inputs,
                        program: cached.program,
                    });
                }
                continue;
            }

            let cand_prog = cand_prog.clone();
            let hyp = &self.env.hypotheses[hyp_idx];
            let precomputed_base = if let Some(cached) = self.deep_opt_cache.get(&dkey) {
                Some(cached.clone())
            } else if let Some(reused) = Self::find_reusable_zero_chg(
                &self.deep_opt_cache,
                hyp,
                hyp_idx,
                ctrl_slot,
                cushion_milli,
                &sig,
            ) {
                self.deep_opt_cache.insert(dkey, reused.clone());
                Some(reused)
            } else {
                None
            };

            fin_tasks.push(SolveShardTask::DeepFinalist(Box::new(DeepFinalistTask {
                tier,
                hyp_idx,
                ctrl_slot,
                cushion_milli,
                cand_prog,
                precomputed_base,
            })));

            if self.cur_seen_fin_keys.len() >= fin_cap {
                break;
            }
        }

        if !fin_tasks.is_empty() {
            self.append_lookahead_parallel_tasks(&mut fin_tasks);
            return Some(SolveSessionStep::Pending(fin_tasks));
        }
        self.tier_stage = TierStage::WeaponUpgrade;
        None
    }

    fn stage_weapon_upgrade(
        &mut self,
        tier: TierKey,
        cushion_milli: u16,
    ) -> Option<SolveSessionStep> {
        self.tier_stage = TierStage::CarryOverAndRecord;
        if self.env.req.gear_scope == GearScope::WeaponsAndEquips
            && let Some(ref best) = self.cur_best_native
        {
            return Some(SolveSessionStep::Pending(vec![
                SolveShardTask::WeaponUpgrade(Box::new(WeaponUpgradeTask {
                    tier,
                    hyp_idx: best.hyp_idx,
                    ctrl_slot: best.ctrl_slot,
                    cushion_milli,
                    keep_inputs: best.inputs.clone(),
                    keep_prog: best.program.clone(),
                })),
            ]));
        }
        None
    }

    fn stage_carry_over_and_record(&mut self, tier: TierKey, cushion: f64) {
        let req = &self.env.req;
        let horizon_ms = self.env.horizon_ms;
        let squad_template = &self.env.squad_template;
        let hypotheses = &self.env.hypotheses;

        let mut best_report = self.cur_best_native.take();
        for prev in &self.carry_over_solutions {
            let needs_fallback = best_report
                .as_ref()
                .is_none_or(|cur| !cur.report.feasible || cur.report.elapsed_dps + 0.5 < prev.dps);
            if !needs_fallback {
                continue;
            }
            let hyp = &hypotheses[prev.hyp_idx];
            let mut warm_prev = hyp.clone();
            warm_prev.seed_inputs.clone_from(&prev.inputs);
            let carry_scope = if req.gear_scope == GearScope::LockedOnly {
                GearScope::LockedOnly
            } else {
                GearScope::KeepWeapons
            };
            let (reopt_inputs, reopt_prog, _, _) = optimize_loadout_for_program(
                &LoadoutOptRequest {
                    squad_template,
                    hyp: &warm_prev,
                    gear_scope: carry_scope,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_ms,
                    controller_slot: prev.ctrl_slot,
                    raw_program: &prev.program,
                    charge_cushion: cushion,
                    preserve_exact_program: true,
                    deep_polish: true,
                },
                &mut self.sims_evaluated,
            );
            let eval_cand = |inps: Vec<SlotLoadoutInput>, prg: Vec<ProgramInstruction>| {
                let opt_panels = compute_squad_panels(&inps);
                let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
                let opt_role_reports = role_reports_for_squad(&opt_squad, &inps);
                let rep = build_tier_solution_report(TierReportInput {
                    tier,
                    squad: &opt_squad,
                    incumbent_inputs: &req.squad,
                    chosen_inputs: &inps,
                    role_reports: &opt_role_reports,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_combat_ms: horizon_ms,
                    controller_slot: prev.ctrl_slot,
                    program: prg.clone(),
                    evaluate_res_curve: false,
                    require_primary_ult_closure: true,
                });
                let obj = tier_objective_score(tier, req.scenario, &rep);
                let clean = is_clean_report(&rep);
                (obj, clean, rep, inps, prg)
            };

            let cand_reopt = eval_cand(reopt_inputs, reopt_prog);
            let (obj, cand_clean, report, chosen_inps, chosen_prg) =
                if cand_reopt.1 && cand_reopt.2.elapsed_dps + 0.5 >= prev.dps {
                    cand_reopt
                } else {
                    let cand_exact = eval_cand(prev.inputs.clone(), prev.program.clone());
                    if cand_exact.1
                        && (!cand_reopt.1 || cand_exact.2.elapsed_dps > cand_reopt.2.elapsed_dps)
                    {
                        cand_exact
                    } else {
                        cand_reopt
                    }
                };

            if best_report.as_ref().is_none_or(|cur| {
                let cur_rep = &cur.report;
                let cur_clean = is_clean_report(cur_rep);
                (cand_clean && !cur_clean)
                    || (cand_clean == cur_clean
                        && ((report.feasible && !cur_rep.feasible)
                            || (report.feasible == cur_rep.feasible
                                && report.elapsed_dps > cur_rep.elapsed_dps + 0.5)))
            }) {
                best_report = Some(WinningNative {
                    obj,
                    report,
                    hyp_idx: prev.hyp_idx,
                    ctrl_slot: prev.ctrl_slot,
                    inputs: chosen_inps,
                    program: chosen_prg,
                });
            }
        }

        if let Some(win) = best_report {
            if tier == TierKey::Standard {
                self.std_winner_pair = Some((win.hyp_idx, win.ctrl_slot));
            }
            self.carry_over_solutions.push(CarryOverSolution {
                hyp_idx: win.hyp_idx,
                ctrl_slot: win.ctrl_slot,
                inputs: win.inputs,
                program: win.program,
                dps: win.report.elapsed_dps,
            });
            let opt_inputs: Vec<SlotLoadoutInput> = req
                .squad
                .iter()
                .enumerate()
                .map(|(i, base)| {
                    let mut m = base.clone();
                    if let Some(ch) = win
                        .report
                        .squad_loadout
                        .iter()
                        .find(|g| g.slot as usize == i)
                    {
                        m.weapon_id = ch.weapon_id.clone();
                        m.equip_ids = ch.equip_ids.clone();
                    }
                    m
                })
                .collect();
            self.tier_final_specs.push(TierFinalSpec {
                tier,
                winner: Some(TierFinalWinner {
                    hyp_idx: win.hyp_idx,
                    ctrl_slot: win.ctrl_slot,
                    opt_inputs,
                    program: win.report.program,
                }),
            });
        } else {
            self.tier_final_specs
                .push(TierFinalSpec { tier, winner: None });
        }

        self.cur_tier_idx += 1;
        self.tier_stage = TierStage::EnsureBeams;
    }

    fn advance(&mut self) -> SolveSessionStep {
        if self.in_initial_preload
            && let Some(step) = self.run_initial_preload()
        {
            return step;
        }
        if self.awaiting_final_reports {
            return self.finish_final_reports();
        }

        loop {
            if self.cur_tier_idx >= ALL_TIERS.len() {
                self.awaiting_final_reports = true;
                let tasks: Vec<SolveShardTask> = self
                    .tier_final_specs
                    .iter()
                    .enumerate()
                    .map(|(tier_idx, spec)| SolveShardTask::FinalReport {
                        tier_idx,
                        tier: spec.tier,
                        win_opt: spec.winner.clone().map(Box::new),
                    })
                    .collect();
                return SolveSessionStep::Pending(tasks);
            }

            let tier = ALL_TIERS[self.cur_tier_idx];
            let cushion = tier_charge_cushion(tier);
            let cushion_milli = (cushion * 1000.0).round() as u16;

            match self.tier_stage {
                TierStage::EnsureBeams => {
                    if let Some(step) = self.stage_ensure_beams(tier) {
                        return step;
                    }
                }
                TierStage::EnsureFastScreen => {
                    if let Some(step) = self.stage_ensure_fast_screen(tier, cushion_milli) {
                        return step;
                    }
                }
                TierStage::RankAndStartFinalists => {
                    self.cur_screened = self.rank_screened_for_tier(tier);
                    self.cur_screen_cursor = 0;
                    self.cur_seen_fin_keys.clear();
                    self.cur_best_native = None;
                    self.tier_stage = TierStage::ContinueFinalists;
                }
                TierStage::ContinueFinalists => {
                    if let Some(step) = self.stage_continue_finalists(tier, cushion_milli) {
                        return step;
                    }
                }
                TierStage::WeaponUpgrade => {
                    if let Some(step) = self.stage_weapon_upgrade(tier, cushion_milli) {
                        return step;
                    }
                }
                TierStage::CarryOverAndRecord => {
                    self.stage_carry_over_and_record(tier, cushion);
                }
            }
        }
    }

    fn rank_screened_for_tier(&self, tier: TierKey) -> Vec<ScreenedCandidate> {
        let req = &self.env.req;
        let cushion_milli = (tier_charge_cushion(tier) * 1000.0).round() as u16;
        let mut global_screened = Vec::new();
        let user_has_prefer = req
            .derived_policies
            .iter()
            .any(|dp| dp.mode == DerivedMovePolicyMode::Prefer);

        for (hyp_idx, _hyp) in self.env.hypotheses.iter().enumerate() {
            let prep = &self.env.prepared_hyps[hyp_idx];
            for &ctrl_slot in &prep.ctrl_candidates {
                let cands = self.candidates_for(tier, hyp_idx, ctrl_slot);
                for cand in cands {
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

    /// Fills idle worker slots during a small `DeepFinalist` wave with guaranteed, zero-waste
    /// non-overlapping `FastScreen` and top-`fin_cap` `DeepFinalist` shards from subsequent tiers,
    /// strictly preserving cross-tier 0-charge cache reuse (`sims_evaluated` and outputs 100% unchanged).
    fn append_lookahead_parallel_tasks(&mut self, tasks: &mut Vec<SolveShardTask>) {
        let mut in_flight_base_sigs: FxHashSet<(u8, u8, Vec<ProgStepSig>)> = FxHashSet::default();
        for t in tasks.iter() {
            if let SolveShardTask::DeepFinalist(df) = t
                && df.precomputed_base.is_none()
            {
                in_flight_base_sigs.insert((
                    df.hyp_idx as u8,
                    df.ctrl_slot,
                    build_prog_sig(&df.cand_prog),
                ));
            }
        }

        let any_zsp_cancel = self.env.prepared_hyps.iter().any(|p| p.has_zsp_cancel);
        let mut in_flight_fs_sigs: FxHashSet<(u8, u8, Vec<ProgStepSig>)> = FxHashSet::default();

        for &fut_tier in ALL_TIERS.iter().skip(self.cur_tier_idx + 1) {
            if fut_tier == TierKey::Limit && any_zsp_cancel && self.std_winner_pair.is_none() {
                continue;
            }
            let fut_cm = (tier_charge_cushion(fut_tier) * 1000.0).round() as u16;

            // 1. Check/populate `fast_screen_cache` for `fut_tier`, queuing any non-overlapping misses
            let mut all_fs_ready = true;
            let mut queued_fs: FxHashSet<ProgSigKey> = FxHashSet::default();
            for (hyp_idx, hyp) in self.env.hypotheses.iter().enumerate() {
                let prep = &self.env.prepared_hyps[hyp_idx];
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = self.synth_tier_for(fut_tier, hyp_idx, ctrl_slot);
                    if !self.beam_cand_cache.contains_key(&(
                        hyp_idx as u8,
                        ctrl_slot,
                        synth_tier as u8,
                    )) {
                        all_fs_ready = false;
                        continue;
                    }
                    let cands = self.candidates_for(fut_tier, hyp_idx, ctrl_slot);
                    for cand in cands {
                        if fut_tier != TierKey::Limit
                            && cand.has_zero_sp_cancel
                            && !cand.has_preferred_policy
                        {
                            continue;
                        }
                        let sig = build_prog_sig(&cand.program);
                        let skey = ProgSigKey {
                            hyp_idx: hyp_idx as u8,
                            ctrl_slot,
                            cushion_milli: fut_cm,
                            sig: sig.clone(),
                        };
                        if self.fast_screen_cache.contains_key(&skey) {
                            continue;
                        }
                        if let Some(reused) = Self::find_reusable_zero_chg(
                            &self.fast_screen_cache,
                            hyp,
                            hyp_idx,
                            ctrl_slot,
                            fut_cm,
                            &sig,
                        ) {
                            self.fast_screen_cache.insert(skey, reused);
                            continue;
                        }
                        all_fs_ready = false;
                        if in_flight_fs_sigs.contains(&(hyp_idx as u8, ctrl_slot, sig.clone())) {
                            continue;
                        }
                        if queued_fs.insert(skey) {
                            in_flight_fs_sigs.insert((hyp_idx as u8, ctrl_slot, sig));
                            tasks.push(SolveShardTask::FastScreen(Box::new(FastScreenTask {
                                hyp_idx,
                                ctrl_slot,
                                cushion_milli: fut_cm,
                                raw_program: cand.program,
                            })));
                        }
                    }
                }
            }

            if !all_fs_ready {
                continue;
            }

            // 2. All FastScreens for `fut_tier` are ready: speculate guaranteed initial finalists (`0..fin_cap` within 96% of top)!
            let screened = self.rank_screened_for_tier(fut_tier);
            let top_val = screened.first().map(|x| x.rank_val).unwrap_or(0.0);
            let fut_cap = 2;
            let mut seen_fut_keys: Vec<ProgSigKey> = Vec::with_capacity(fut_cap);

            for ScreenedCandidate {
                rank_val: scr_val,
                hyp_idx,
                ctrl_slot,
                program: cand_prog,
            } in screened
            {
                if !seen_fut_keys.is_empty() && scr_val < top_val * 0.96 {
                    break;
                }
                let sig = build_prog_sig(&cand_prog);
                let dkey = ProgSigKey {
                    hyp_idx: hyp_idx as u8,
                    ctrl_slot,
                    cushion_milli: fut_cm,
                    sig: sig.clone(),
                };
                if seen_fut_keys.contains(&dkey) {
                    continue;
                }
                seen_fut_keys.push(dkey.clone());

                if !self
                    .deep_fin_cache
                    .contains_key(&(fut_tier as u8, dkey.clone()))
                    && !in_flight_base_sigs.contains(&(hyp_idx as u8, ctrl_slot, sig.clone()))
                {
                    let hyp = &self.env.hypotheses[hyp_idx];
                    let precomputed_base = if let Some(cached) = self.deep_opt_cache.get(&dkey) {
                        Some(cached.clone())
                    } else if let Some(reused) = Self::find_reusable_zero_chg(
                        &self.deep_opt_cache,
                        hyp,
                        hyp_idx,
                        ctrl_slot,
                        fut_cm,
                        &sig,
                    ) {
                        self.deep_opt_cache.insert(dkey, reused.clone());
                        Some(reused)
                    } else {
                        in_flight_base_sigs.insert((hyp_idx as u8, ctrl_slot, sig));
                        None
                    };

                    tasks.push(SolveShardTask::DeepFinalist(Box::new(DeepFinalistTask {
                        tier: fut_tier,
                        hyp_idx,
                        ctrl_slot,
                        cushion_milli: fut_cm,
                        cand_prog,
                        precomputed_base,
                    })));
                }

                if seen_fut_keys.len() >= fut_cap {
                    break;
                }
            }
        }
    }
}
