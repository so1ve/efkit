use crate::combat::api::{
    DerivedMovePolicyMode, GearScope, InstructionActionKind, ProgramInstruction, SectionKind,
    SlotLoadoutInput, TierKey, TierSolutionReport,
};
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::plan::beam::{
    BeamSearchInput, BurstPolishInput, SynthesizedProgram, polish_program_burst_on_squad,
    synthesize_beam_programs,
};
use crate::combat::plan::report_primary_metric;
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    ProgSigKey, WinningNative, is_clean_report, role_reports_for_squad, tier_objective_score,
};
use super::loadout_opt::{
    LoadoutOptOutcome, LoadoutOptRequest, LoadoutPass, optimize_loadout_for_program,
};

pub(super) struct FastScreenJob {
    pub beam_score: f64,
    pub skey: ProgSigKey,
    pub tier: TierKey,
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
    pub dkey: ProgSigKey,
    pub cand_prog: &'a [ProgramInstruction],
    pub preferred_count: usize,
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
    incumbent: &[SlotLoadoutInput],
    hyp_idx: usize,
    ctrl: u8,
) -> (TierSolutionReport, u32) {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[hyp_idx];
    let pinned_prog = req.pinned_program.as_deref().unwrap();
    let mut sims = 0u32;
    let (opt_inputs, exact_prog, _) = optimize_loadout_for_program(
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
            pass: LoadoutPass::ExactProgram,
        },
        &mut sims,
    );
    let opt_panels = compute_squad_panels(&opt_inputs);
    let (roles, opt_role_reports, _) =
        crate::combat::build::roles::resolve_squad_roles(&opt_inputs, &opt_panels);
    let opt_squad =
        crate::combat::engine::world::compile_squad_static(&opt_inputs, &opt_panels, &roles);
    let rep = build_tier_solution_report(TierReportInput {
        tier: TierKey::Standard,
        squad: &opt_squad,
        incumbent_inputs: incumbent,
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
    (rep, sims)
}

pub(super) fn eval_beam_spec(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
    ctrl_slot: u8,
    synth_tier: TierKey,
    extending: bool,
) -> ((u8, u8, u8), Vec<SynthesizedProgram>) {
    let prep = &ctx.prepared_hyps[hyp_idx];
    let input = BeamSearchInput {
        squad: &prep.seed_squad,
        target: &ctx.req.target,
        scenario: ctx.req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot,
        tier: synth_tier,
        envelopes: &prep.envelopes,
        derived_policies: &ctx.req.derived_policies,
    };
    let mut ceilings = vec![&prep.envelopes];
    // Earlier checkpoints can displace longer loops. Also evaluate trajectories
    // that close without borrowing charge from a weapon swap or locked bonuses.
    if !extending
        && ctx.req.scenario == crate::combat::api::ScenarioMode::Sustained
        && (ctx.req.gear_scope == GearScope::LockedOnly
            || prep.ctrl_candidates.len() == 1
            || prep.seed_squad[ctrl_slot as usize].role
                != crate::combat::api::ResolvedRole::PureSupport)
        && prep
            .envelopes
            .iter()
            .zip(prep.seed_envelopes)
            .any(|(a, b)| a.max_eff > b.max_eff + 1e-4)
    {
        ceilings.push(&prep.seed_envelopes);
    }
    let programs = crate::par_map(&ceilings, |&envelopes| {
        synthesize_beam_programs(&BeamSearchInput { envelopes, ..input })
    })
    .into_iter()
    .flatten()
    .collect();
    ((hyp_idx as u8, ctrl_slot, synth_tier as u8), programs)
}

pub(super) fn eval_fast_screen(ctx: &SolveContext<'_>, job: &FastScreenJob) -> FastScreenOutcome {
    let hyp_idx = job.skey.hyp_idx as usize;
    let hyp = &ctx.hypotheses[hyp_idx];
    let cushion = job.tier.charge_cushion();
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
            raw_program: &job.skey.program,
            charge_cushion: cushion,
            pass: LoadoutPass::Screen,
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
    let cushion = job.tier.charge_cushion();
    let mut sims = 0u32;
    let (base_opt, mut opt_inputs, mut clean_prog) = match &job.precomputed_base {
        Some((inps, prg, _)) => (None, inps.clone(), prg.clone()),
        None => {
            let res = optimize_loadout_for_program(
                &LoadoutOptRequest {
                    squad_template: &ctx.squad_template,
                    hyp,
                    gear_scope: req.gear_scope,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_ms: ctx.horizon_ms,
                    controller_slot: job.ctrl_slot,
                    raw_program: job.cand_prog,
                    charge_cushion: cushion,
                    pass: LoadoutPass::Finalist,
                },
                &mut sims,
            );
            let inps = res.0.clone();
            let prg = res.1.clone();
            (Some(res), inps, prg)
        }
    };

    let opt_panels = compute_squad_panels(&opt_inputs);
    let mut win_squad = ctx
        .squad_template
        .instantiate_with_roles(&opt_panels, &hyp.roles);
    let mut win_roles = role_reports_for_squad(&win_squad, &opt_inputs);

    let mut report = build_tier_solution_report(TierReportInput {
        tier: job.tier,
        squad: &win_squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &opt_inputs,
        role_reports: &win_roles,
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
        squad: &win_squad,
        target: &req.target,
        scenario: req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot: job.ctrl_slot,
        tier: job.tier,
        derived_policies: &req.derived_policies,
        existing_program: &clean_prog,
    }) && polished_prog != clean_prog
    {
        let mut warm_hyp = hyp.clone();
        warm_hyp.seed_inputs.clone_from(&opt_inputs);
        let (pol_inputs, pol_clean, _) = optimize_loadout_for_program(
            &LoadoutOptRequest {
                squad_template: &ctx.squad_template,
                hyp: &warm_hyp,
                gear_scope: req.gear_scope,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: ctx.horizon_ms,
                controller_slot: job.ctrl_slot,
                raw_program: &polished_prog,
                charge_cushion: cushion,
                pass: LoadoutPass::Finalist,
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
            win_squad = pol_squad;
            win_roles = pol_roles;
            clean_prog = pol_clean;
            report = pol_rep;
            obj = pol_obj;
        }
    }

    // Prune any non-Ultimate burst step whose removal preserves feasibility, cleanliness,
    // Ultimate count, and user-preferred derived moves while strictly improving `tier_objective_score`.
    if report.feasible {
        let has_prefer_policy = req
            .derived_policies
            .iter()
            .any(|p| p.mode == DerivedMovePolicyMode::Prefer);
        let base_ults: u32 = report.by_operator.iter().map(|o| o.ult_casts).sum();
        loop {
            let base_clean = is_clean_report(&report);
            let mut best_pruned: Option<(Vec<ProgramInstruction>, TierSolutionReport, f64)> = None;
            for i in (0..clean_prog.len()).rev() {
                let inst = &clean_prog[i];
                if inst.section != SectionKind::BurstPayoff
                    || matches!(
                        inst.action,
                        InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
                    )
                {
                    continue;
                }
                if has_prefer_policy
                    && (inst.form_id.is_some()
                        || matches!(
                            inst.action,
                            InstructionActionKind::Plunge | InstructionActionKind::Pickup
                        ))
                {
                    continue;
                }
                let mut trial = Vec::with_capacity(clean_prog.len() - 1);
                trial.extend_from_slice(&clean_prog[..i]);
                trial.extend_from_slice(&clean_prog[i + 1..]);
                let cand_rep = build_tier_solution_report(TierReportInput {
                    tier: job.tier,
                    squad: &win_squad,
                    incumbent_inputs: &req.squad,
                    chosen_inputs: &opt_inputs,
                    role_reports: &win_roles,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_combat_ms: ctx.horizon_ms,
                    controller_slot: job.ctrl_slot,
                    program: trial.clone(),
                    evaluate_res_curve: false,
                    require_primary_ult_closure: true,
                });
                sims += 1;
                if !cand_rep.feasible || (base_clean && !is_clean_report(&cand_rep)) {
                    continue;
                }
                let cand_ults: u32 = cand_rep.by_operator.iter().map(|o| o.ult_casts).sum();
                if cand_ults < base_ults {
                    continue;
                }
                let cand_obj = tier_objective_score(job.tier, req.scenario, &cand_rep);
                if cand_obj > obj + 1e-3
                    && best_pruned
                        .as_ref()
                        .is_none_or(|(_, _, prev)| cand_obj > *prev)
                {
                    best_pruned = Some((trial, cand_rep, cand_obj));
                }
            }
            match best_pruned {
                Some((next_prog, next_rep, next_obj)) => {
                    clean_prog = next_prog;
                    report = next_rep;
                    obj = next_obj;
                }
                None => break,
            }
        }
    }

    DeepFinalistOutcome {
        dkey: job.dkey.clone(),
        base_opt,
        winner: WinningNative {
            preferred_count: job.preferred_count,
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
    let (wpn_inputs, wpn_prog, _) = optimize_loadout_for_program(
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
            pass: LoadoutPass::UpgradeWeapons,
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
        && report_primary_metric(req.scenario, &wpn_rep) + 1e-4
            >= report_primary_metric(req.scenario, &keep.report)
        && wpn_obj + 1e-3 >= keep.obj
    {
        keep.obj = wpn_obj;
        keep.report = wpn_rep;
        keep.inputs = wpn_inputs;
        keep.program = wpn_prog;
    }
}
