use crate::combat::api::{GearScope, ProgramInstruction, TierKey, TierSolutionReport};
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::plan::beam::{
    BeamSearchInput, BurstPolishInput, SynthesizedProgram, polish_program_burst_on_squad,
    synthesize_beam_programs,
};
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    ProgSigKey, WinningNative, build_prog_sig, is_clean_report, role_reports_for_squad,
    tier_objective_score,
};
use super::loadout_opt::{LoadoutOptOutcome, LoadoutOptRequest, optimize_loadout_for_program};

pub(super) struct FastScreenJob {
    pub skey: ProgSigKey,
    pub raw_program: Vec<ProgramInstruction>,
}

pub(super) struct FastScreenOutcome {
    pub skey: ProgSigKey,
    pub loadout: LoadoutOptOutcome,
    pub sims: u32,
}

pub(super) struct DeepFinalistJob<'a> {
    pub tier: TierKey,
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub cushion_milli: u16,
    pub dkey: ProgSigKey,
    pub cand_prog: &'a [ProgramInstruction],
    pub precomputed_base: Option<LoadoutOptOutcome>,
}

pub(super) struct DeepFinalistOutcome {
    pub dkey: ProgSigKey,
    pub base_opt: Option<LoadoutOptOutcome>,
    pub winner: WinningNative,
    pub sims: u32,
}

pub(super) fn eval_pinned_hypothesis(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
) -> (bool, f64, TierSolutionReport, u32) {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[hyp_idx];
    let prep = &ctx.prepared_hyps[hyp_idx];
    let ctrl = prep.ctrl_candidates.first().copied().unwrap_or(0);
    let pinned_prog = req.pinned_program.as_deref().unwrap_or(&[]);
    let mut sims = 0u32;
    let (opt_inputs, exact_prog, _, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp,
            gear_scope: req.gear_scope,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: ctrl,
            raw_program: pinned_prog,
            charge_cushion: 0.0,
            preserve_exact_program: true,
            deep_polish: true,
        },
        &mut sims,
    );
    let opt_panels = compute_squad_panels(&opt_inputs);
    let opt_squad = ctx
        .squad_template
        .instantiate_with_roles(&opt_panels, &hyp.roles);
    let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);
    let rep = build_tier_solution_report(TierReportInput {
        tier: TierKey::Standard,
        squad: &opt_squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &opt_inputs,
        role_reports: &opt_role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: ctx.horizon_ms,
        controller_slot: ctrl,
        program: exact_prog,
        evaluate_res_curve: true,
        require_primary_ult_closure: false,
    });
    let feasible = rep.feasible;
    let dps = rep.elapsed_dps;
    (feasible, dps, rep, sims)
}

pub(super) fn eval_beam_spec(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
    ctrl_slot: u8,
    synth_tier: TierKey,
) -> ((u8, u8, u8), Vec<SynthesizedProgram>) {
    let hyp = &ctx.hypotheses[hyp_idx];
    let prep = &ctx.prepared_hyps[hyp_idx];
    let programs = synthesize_beam_programs(&BeamSearchInput {
        squad: &prep.seed_squad,
        target: &ctx.req.target,
        scenario: ctx.req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot,
        tier: synth_tier,
        envelopes: &hyp.envelopes,
        derived_policies: &ctx.req.derived_policies,
    });
    ((hyp_idx as u8, ctrl_slot, synth_tier as u8), programs)
}

pub(super) fn eval_fast_screen(ctx: &SolveContext<'_>, job: &FastScreenJob) -> FastScreenOutcome {
    let hyp_idx = job.skey.hyp_idx as usize;
    let hyp = &ctx.hypotheses[hyp_idx];
    let cushion = (job.skey.cushion_milli as f64) / 1000.0;
    let mut sims = 0u32;
    let loadout = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp,
            gear_scope: ctx.req.gear_scope,
            target: &ctx.req.target,
            scenario: ctx.req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: job.skey.ctrl_slot,
            raw_program: &job.raw_program,
            charge_cushion: cushion,
            preserve_exact_program: false,
            deep_polish: false,
        },
        &mut sims,
    );
    FastScreenOutcome {
        skey: job.skey.clone(),
        loadout,
        sims,
    }
}

pub(super) fn eval_deep_finalist(
    ctx: &SolveContext<'_>,
    job: &DeepFinalistJob<'_>,
) -> DeepFinalistOutcome {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[job.hyp_idx];
    let cushion = (job.cushion_milli as f64) / 1000.0;
    let mut sims = 0u32;
    let base_eq_scope = if req.gear_scope == GearScope::LockedOnly {
        GearScope::LockedOnly
    } else {
        GearScope::KeepWeapons
    };
    let (base_opt, mut opt_inputs, mut clean_prog) = match &job.precomputed_base {
        Some((inps, prg, _, _)) => (None, inps.clone(), prg.clone()),
        None => {
            let res = optimize_loadout_for_program(
                &LoadoutOptRequest {
                    squad_template: &ctx.squad_template,
                    hyp,
                    gear_scope: base_eq_scope,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_ms: ctx.horizon_ms,
                    controller_slot: job.ctrl_slot,
                    raw_program: job.cand_prog,
                    charge_cushion: cushion,
                    preserve_exact_program: false,
                    deep_polish: true,
                },
                &mut sims,
            );
            let inps = res.0.clone();
            let prg = res.1.clone();
            (Some(res), inps, prg)
        }
    };

    let opt_panels = compute_squad_panels(&opt_inputs);
    let opt_squad = ctx
        .squad_template
        .instantiate_with_roles(&opt_panels, &hyp.roles);
    let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);

    let mut report = build_tier_solution_report(TierReportInput {
        tier: job.tier,
        squad: &opt_squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &opt_inputs,
        role_reports: &opt_role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: ctx.horizon_ms,
        controller_slot: job.ctrl_slot,
        program: clean_prog.clone(),
        evaluate_res_curve: false,
        require_primary_ult_closure: true,
    });
    let mut obj = tier_objective_score(job.tier, req.scenario, &report);

    if let Some(polished_prog) = polish_program_burst_on_squad(&BurstPolishInput {
        squad: &opt_squad,
        target: &req.target,
        scenario: req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot: job.ctrl_slot,
        tier: job.tier,
        derived_policies: &req.derived_policies,
        existing_program: &clean_prog,
    }) && build_prog_sig(&polished_prog) != build_prog_sig(&clean_prog)
    {
        let mut warm_hyp = hyp.clone();
        warm_hyp.seed_inputs.clone_from(&opt_inputs);
        let (pol_inputs, pol_clean, _, _) = optimize_loadout_for_program(
            &LoadoutOptRequest {
                squad_template: &ctx.squad_template,
                hyp: &warm_hyp,
                gear_scope: base_eq_scope,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: ctx.horizon_ms,
                controller_slot: job.ctrl_slot,
                raw_program: &polished_prog,
                charge_cushion: cushion,
                preserve_exact_program: false,
                deep_polish: true,
            },
            &mut sims,
        );
        let pol_panels = compute_squad_panels(&pol_inputs);
        let pol_squad = ctx
            .squad_template
            .instantiate_with_roles(&pol_panels, &hyp.roles);
        let pol_roles = role_reports_for_squad(&pol_squad, &pol_inputs);
        let pol_rep = build_tier_solution_report(TierReportInput {
            tier: job.tier,
            squad: &pol_squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &pol_inputs,
            role_reports: &pol_roles,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: ctx.horizon_ms,
            controller_slot: job.ctrl_slot,
            program: pol_clean.clone(),
            evaluate_res_curve: false,
            require_primary_ult_closure: true,
        });
        let pol_obj = tier_objective_score(job.tier, req.scenario, &pol_rep);
        if pol_rep.feasible && pol_obj > obj + 1e-3 {
            opt_inputs = pol_inputs;
            clean_prog = pol_clean;
            report = pol_rep;
            obj = pol_obj;
        }
    }

    DeepFinalistOutcome {
        dkey: job.dkey.clone(),
        base_opt,
        winner: WinningNative {
            obj,
            report,
            hyp_idx: job.hyp_idx,
            ctrl_slot: job.ctrl_slot,
            inputs: opt_inputs,
            program: clean_prog,
        },
        sims,
    }
}

pub(super) fn try_weapon_upgrade_for_winner(
    ctx: &SolveContext<'_>,
    tier: TierKey,
    cushion: f64,
    keep: &mut WinningNative,
    sims_evaluated: &mut u32,
) {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[keep.hyp_idx];
    let mut warm_hyp = hyp.clone();
    warm_hyp.seed_inputs.clone_from(&keep.inputs);
    let (wpn_inputs, wpn_prog, _, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp: &warm_hyp,
            gear_scope: GearScope::WeaponsAndEquips,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: keep.ctrl_slot,
            raw_program: &keep.program,
            charge_cushion: cushion,
            preserve_exact_program: false,
            deep_polish: true,
        },
        sims_evaluated,
    );
    let any_wpn_diff = wpn_inputs
        .iter()
        .zip(keep.inputs.iter())
        .any(|(a, b)| a.weapon_id != b.weapon_id || a.equip_ids != b.equip_ids);
    if !any_wpn_diff {
        return;
    }
    let wpn_panels = compute_squad_panels(&wpn_inputs);
    let wpn_squad = ctx
        .squad_template
        .instantiate_with_roles(&wpn_panels, &hyp.roles);
    let wpn_roles = role_reports_for_squad(&wpn_squad, &wpn_inputs);
    let wpn_rep = build_tier_solution_report(TierReportInput {
        tier,
        squad: &wpn_squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &wpn_inputs,
        role_reports: &wpn_roles,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: ctx.horizon_ms,
        controller_slot: keep.ctrl_slot,
        program: wpn_prog.clone(),
        evaluate_res_curve: false,
        require_primary_ult_closure: true,
    });
    let wpn_obj = tier_objective_score(tier, req.scenario, &wpn_rep);
    let keep_clean = is_clean_report(&keep.report);
    let wpn_clean = is_clean_report(&wpn_rep);
    if wpn_rep.feasible
        && (wpn_clean || !keep_clean)
        && wpn_rep.elapsed_dps + 1e-4 >= keep.report.elapsed_dps
        && wpn_obj + 1e-3 >= keep.obj
    {
        keep.obj = wpn_obj;
        keep.report = wpn_rep;
        keep.inputs = wpn_inputs;
        keep.program = wpn_prog;
    }
}
