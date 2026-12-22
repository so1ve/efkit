use serde::{Deserialize, Serialize};

use crate::combat::api::{
    CombatSolveRequest, DerivedPolicyMeta, GearScope, ProgramInstruction, ResolvedRole,
    ScenarioMode, SlotLoadoutInput, SlotRoleReport, TierKey, TierSolutionReport,
};
use crate::combat::build::panel::{CompiledSlotPanel, compute_squad_panels};
use crate::combat::build::roles::resolve_squad_roles;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::world::{PreCompiledSquadTemplate, SquadSlotStatic};
use crate::combat::plan::beam::{
    BeamSearchInput, BurstPolishInput, SynthesizedProgram, polish_program_burst_on_squad,
    squad_has_zero_sp_cancel_toggle, synthesize_beam_programs,
};
use crate::combat::plan::contract::{
    TacticalHypothesis, enumerate_tactical_hypotheses, select_controller_candidates,
};
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::finalize::{ProgStepSig, build_prog_sig, role_reports_for_squad, tier_objective_score};
use super::loadout_opt::{LoadoutOptOutcome, LoadoutOptRequest, optimize_loadout_for_program};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TierFinalWinner {
    pub(super) hyp_idx: usize,
    pub(super) ctrl_slot: u8,
    pub(super) opt_inputs: Vec<SlotLoadoutInput>,
    pub(super) program: Vec<ProgramInstruction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WeaponUpgradePayload {
    pub(super) obj: f64,
    pub(super) report: Box<TierSolutionReport>,
    pub(super) inputs: Vec<SlotLoadoutInput>,
    pub(super) program: Vec<ProgramInstruction>,
}

pub(crate) struct PreparedHypothesis {
    pub seed_squad: Vec<SquadSlotStatic>,
    pub ctrl_candidates: Vec<u8>,
    pub has_zsp_cancel: bool,
}

pub(crate) struct SharedSolveEnv {
    pub req: CombatSolveRequest,
    pub horizon_ms: Option<u64>,
    pub base_panels: Vec<Option<CompiledSlotPanel>>,
    pub base_roles: [ResolvedRole; 4],
    pub base_role_reports: Vec<SlotRoleReport>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub squad_template: PreCompiledSquadTemplate,
    pub hypotheses: Vec<TacticalHypothesis>,
    pub prepared_hyps: Vec<PreparedHypothesis>,
}

impl SharedSolveEnv {
    pub fn build(req: &CombatSolveRequest) -> Result<Self, String> {
        let catalog = &*CATALOG;
        let active_count = req
            .squad
            .iter()
            .take(4)
            .filter(|s| !s.is_empty_slot())
            .count();
        if active_count == 0 {
            return Err("请至少编入 1 名干员".to_string());
        }

        let horizon_ms = if req.scenario == ScenarioMode::Timed {
            Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
        } else {
            None
        };

        let canon_squad: Vec<SlotLoadoutInput> = req
            .squad
            .iter()
            .map(|s| {
                let mut c = s.clone();
                if req.gear_scope != GearScope::LockedOnly
                    && !c.is_empty_slot()
                    && !c.equip_locked.iter().any(|&b| b)
                    && c.locked_suit_id.is_none()
                {
                    c.equip_ids = [
                        catalog.raw.t4_equips[catalog.equips_by_part[0][0]]
                            .id
                            .clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[1][0]]
                            .id
                            .clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[2][0]]
                            .id
                            .clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[2][0]]
                            .id
                            .clone(),
                    ];
                }
                c
            })
            .collect();
        let base_panels = compute_squad_panels(&canon_squad);
        let (raw_base_roles, base_role_reports, derived_policies) =
            resolve_squad_roles(&canon_squad, &base_panels);
        let mut base_roles = [ResolvedRole::PureSupport; 4];
        for (idx, (r, _)) in raw_base_roles.iter().take(4).enumerate() {
            base_roles[idx] = *r;
        }
        let squad_template = PreCompiledSquadTemplate::build(&canon_squad, &base_panels);

        let hypotheses =
            enumerate_tactical_hypotheses(&squad_template, &canon_squad, req.gear_scope);
        let prepared_hyps: Vec<PreparedHypothesis> = hypotheses
            .iter()
            .map(|hyp| {
                let seed_panels = compute_squad_panels(&hyp.seed_inputs);
                let seed_squad = squad_template.instantiate_with_roles(&seed_panels, &hyp.roles);
                let ctrl_candidates =
                    select_controller_candidates(&seed_squad, req.pinned_main_control.as_deref());
                let has_zsp_cancel = squad_has_zero_sp_cancel_toggle(&seed_squad);
                PreparedHypothesis {
                    seed_squad,
                    ctrl_candidates,
                    has_zsp_cancel,
                }
            })
            .collect();

        Ok(Self {
            req: req.clone(),
            horizon_ms,
            base_panels,
            base_roles,
            base_role_reports,
            derived_policies,
            squad_template,
            hypotheses,
            prepared_hyps,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FastScreenTask {
    pub(super) hyp_idx: usize,
    pub(super) ctrl_slot: u8,
    pub(super) cushion_milli: u16,
    pub(super) raw_program: Vec<ProgramInstruction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeepFinalistTask {
    pub(super) tier: TierKey,
    pub(super) hyp_idx: usize,
    pub(super) ctrl_slot: u8,
    pub(super) cushion_milli: u16,
    pub(super) cand_prog: Vec<ProgramInstruction>,
    pub(super) precomputed_base: Option<LoadoutOptOutcome>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WeaponUpgradeTask {
    pub(super) tier: TierKey,
    pub(super) hyp_idx: usize,
    pub(super) ctrl_slot: u8,
    pub(super) cushion_milli: u16,
    pub(super) keep_inputs: Vec<SlotLoadoutInput>,
    pub(super) keep_prog: Vec<ProgramInstruction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SolveShardTask {
    Pinned {
        hyp_idx: usize,
    },
    Beam {
        hyp_idx: usize,
        ctrl_slot: u8,
        synth_tier: TierKey,
    },
    FastScreen(Box<FastScreenTask>),
    DeepFinalist(Box<DeepFinalistTask>),
    WeaponUpgrade(Box<WeaponUpgradeTask>),
    FinalReport {
        tier_idx: usize,
        tier: TierKey,
        win_opt: Option<Box<TierFinalWinner>>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FastScreenResult {
    pub(super) hyp_idx: usize,
    pub(super) ctrl_slot: u8,
    pub(super) cushion_milli: u16,
    pub(super) sig: Vec<ProgStepSig>,
    pub(super) opt_inputs: Vec<SlotLoadoutInput>,
    pub(super) clean_prog: Vec<ProgramInstruction>,
    pub(super) dps: f64,
    pub(super) cushion_ok: bool,
    pub(super) sims: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeepFinalistResult {
    pub(super) tier: TierKey,
    pub(super) hyp_idx: usize,
    pub(super) ctrl_slot: u8,
    pub(super) cushion_milli: u16,
    pub(super) sig: Vec<ProgStepSig>,
    pub(super) base_opt: Option<LoadoutOptOutcome>,
    pub(super) obj: f64,
    pub(super) report: Box<TierSolutionReport>,
    pub(super) final_inputs: Vec<SlotLoadoutInput>,
    pub(super) final_prog: Vec<ProgramInstruction>,
    pub(super) sims: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SolveShardResult {
    Pinned {
        hyp_idx: usize,
        feasible: bool,
        dps: f64,
        report: Box<TierSolutionReport>,
        sims: u32,
    },
    Beam {
        hyp_idx: usize,
        ctrl_slot: u8,
        synth_tier: TierKey,
        programs: Vec<SynthesizedProgram>,
    },
    FastScreen(Box<FastScreenResult>),
    DeepFinalist(Box<DeepFinalistResult>),
    WeaponUpgrade {
        tier: TierKey,
        upgraded: Option<Box<WeaponUpgradePayload>>,
        sims: u32,
    },
    FinalReport {
        tier_idx: usize,
        report: Box<TierSolutionReport>,
    },
}

fn exec_pinned_shard(env: &SharedSolveEnv, hyp_idx: usize) -> SolveShardResult {
    let req = &env.req;
    let hyp = &env.hypotheses[hyp_idx];
    let prep = &env.prepared_hyps[hyp_idx];
    let ctrl = prep.ctrl_candidates.first().copied().unwrap_or(0);
    let pinned_prog = req.pinned_program.as_deref().unwrap_or(&[]);
    let mut sims = 0u32;
    let (opt_inputs, exact_prog, _, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &env.squad_template,
            hyp,
            gear_scope: req.gear_scope,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: env.horizon_ms,
            controller_slot: ctrl,
            raw_program: pinned_prog,
            charge_cushion: 0.0,
            preserve_exact_program: true,
            deep_polish: true,
        },
        &mut sims,
    );
    let opt_panels = compute_squad_panels(&opt_inputs);
    let opt_squad = env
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
        horizon_combat_ms: env.horizon_ms,
        controller_slot: ctrl,
        program: exact_prog,
        evaluate_res_curve: true,
        require_primary_ult_closure: false,
    });
    SolveShardResult::Pinned {
        hyp_idx,
        feasible: rep.feasible,
        dps: rep.elapsed_dps,
        report: Box::new(rep),
        sims,
    }
}

fn exec_beam_shard(
    env: &SharedSolveEnv,
    hyp_idx: usize,
    ctrl_slot: u8,
    synth_tier: TierKey,
) -> SolveShardResult {
    let hyp = &env.hypotheses[hyp_idx];
    let prep = &env.prepared_hyps[hyp_idx];
    let programs = synthesize_beam_programs(&BeamSearchInput {
        squad: &prep.seed_squad,
        target: &env.req.target,
        scenario: env.req.scenario,
        horizon_ms: env.horizon_ms,
        ctrl_slot,
        tier: synth_tier,
        envelopes: &hyp.envelopes,
        derived_policies: &env.req.derived_policies,
    });
    SolveShardResult::Beam {
        hyp_idx,
        ctrl_slot,
        synth_tier,
        programs,
    }
}

fn exec_fast_screen_shard(
    env: &SharedSolveEnv,
    hyp_idx: usize,
    ctrl_slot: u8,
    cushion_milli: u16,
    raw_program: &[ProgramInstruction],
) -> SolveShardResult {
    let hyp = &env.hypotheses[hyp_idx];
    let cushion = (cushion_milli as f64) / 1000.0;
    let mut sims = 0u32;
    let (opt_inputs, clean_prog, dps, cushion_ok) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &env.squad_template,
            hyp,
            gear_scope: env.req.gear_scope,
            target: &env.req.target,
            scenario: env.req.scenario,
            horizon_ms: env.horizon_ms,
            controller_slot: ctrl_slot,
            raw_program,
            charge_cushion: cushion,
            preserve_exact_program: false,
            deep_polish: false,
        },
        &mut sims,
    );
    SolveShardResult::FastScreen(Box::new(FastScreenResult {
        hyp_idx,
        ctrl_slot,
        cushion_milli,
        sig: build_prog_sig(raw_program),
        opt_inputs,
        clean_prog,
        dps,
        cushion_ok,
        sims,
    }))
}

#[derive(Clone, Copy)]
struct ShardTierKey {
    tier: TierKey,
    hyp_idx: usize,
    ctrl_slot: u8,
    cushion_milli: u16,
}

fn exec_deep_finalist_shard(
    env: &SharedSolveEnv,
    key: ShardTierKey,
    cand_prog: &[ProgramInstruction],
    precomputed_base: &Option<LoadoutOptOutcome>,
) -> SolveShardResult {
    let ShardTierKey {
        tier,
        hyp_idx,
        ctrl_slot,
        cushion_milli,
    } = key;
    let req = &env.req;
    let hyp = &env.hypotheses[hyp_idx];
    let cushion = (cushion_milli as f64) / 1000.0;
    let mut sims = 0u32;
    let base_eq_scope = if req.gear_scope == GearScope::LockedOnly {
        GearScope::LockedOnly
    } else {
        GearScope::KeepWeapons
    };
    let (base_opt, mut opt_inputs, mut clean_prog) = match precomputed_base {
        Some((inps, prg, _, _)) => (None, inps.clone(), prg.clone()),
        None => {
            let res = optimize_loadout_for_program(
                &LoadoutOptRequest {
                    squad_template: &env.squad_template,
                    hyp,
                    gear_scope: base_eq_scope,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_ms: env.horizon_ms,
                    controller_slot: ctrl_slot,
                    raw_program: cand_prog,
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
    let opt_squad = env
        .squad_template
        .instantiate_with_roles(&opt_panels, &hyp.roles);
    let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);

    let mut report = build_tier_solution_report(TierReportInput {
        tier,
        squad: &opt_squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &opt_inputs,
        role_reports: &opt_role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: env.horizon_ms,
        controller_slot: ctrl_slot,
        program: clean_prog.clone(),
        evaluate_res_curve: false,
        require_primary_ult_closure: true,
    });
    let mut obj = tier_objective_score(tier, req.scenario, &report);

    if let Some(polished_prog) = polish_program_burst_on_squad(&BurstPolishInput {
        squad: &opt_squad,
        target: &req.target,
        scenario: req.scenario,
        horizon_ms: env.horizon_ms,
        ctrl_slot,
        tier,
        derived_policies: &req.derived_policies,
        existing_program: &clean_prog,
    }) && build_prog_sig(&polished_prog) != build_prog_sig(&clean_prog)
    {
        let mut warm_hyp = hyp.clone();
        warm_hyp.seed_inputs.clone_from(&opt_inputs);
        let pol_scope = if req.gear_scope == GearScope::LockedOnly {
            GearScope::LockedOnly
        } else {
            GearScope::KeepWeapons
        };
        let (pol_inputs, pol_clean, _, _) = optimize_loadout_for_program(
            &LoadoutOptRequest {
                squad_template: &env.squad_template,
                hyp: &warm_hyp,
                gear_scope: pol_scope,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: env.horizon_ms,
                controller_slot: ctrl_slot,
                raw_program: &polished_prog,
                charge_cushion: cushion,
                preserve_exact_program: false,
                deep_polish: true,
            },
            &mut sims,
        );
        let pol_panels = compute_squad_panels(&pol_inputs);
        let pol_squad = env
            .squad_template
            .instantiate_with_roles(&pol_panels, &hyp.roles);
        let pol_roles = role_reports_for_squad(&pol_squad, &pol_inputs);
        let pol_rep = build_tier_solution_report(TierReportInput {
            tier,
            squad: &pol_squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &pol_inputs,
            role_reports: &pol_roles,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: env.horizon_ms,
            controller_slot: ctrl_slot,
            program: pol_clean.clone(),
            evaluate_res_curve: false,
            require_primary_ult_closure: true,
        });
        let pol_obj = tier_objective_score(tier, req.scenario, &pol_rep);
        if pol_rep.feasible && pol_obj > obj + 1e-3 {
            opt_inputs = pol_inputs;
            clean_prog = pol_clean;
            report = pol_rep;
            obj = pol_obj;
        }
    }

    SolveShardResult::DeepFinalist(Box::new(DeepFinalistResult {
        tier,
        hyp_idx,
        ctrl_slot,
        cushion_milli,
        sig: build_prog_sig(cand_prog),
        base_opt,
        obj,
        report: Box::new(report),
        final_inputs: opt_inputs,
        final_prog: clean_prog,
        sims,
    }))
}

fn exec_weapon_upgrade_shard(
    env: &SharedSolveEnv,
    key: ShardTierKey,
    keep_inputs: &[SlotLoadoutInput],
    keep_prog: &[ProgramInstruction],
) -> SolveShardResult {
    let ShardTierKey {
        tier,
        hyp_idx,
        ctrl_slot,
        cushion_milli,
    } = key;
    let req = &env.req;
    let hyp = &env.hypotheses[hyp_idx];
    let cushion = (cushion_milli as f64) / 1000.0;
    let mut sims = 0u32;
    let mut warm_hyp = hyp.clone();
    warm_hyp.seed_inputs = keep_inputs.to_vec();
    let (wpn_inputs, wpn_prog, _, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &env.squad_template,
            hyp: &warm_hyp,
            gear_scope: GearScope::WeaponsAndEquips,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: env.horizon_ms,
            controller_slot: ctrl_slot,
            raw_program: keep_prog,
            charge_cushion: cushion,
            preserve_exact_program: false,
            deep_polish: true,
        },
        &mut sims,
    );
    let any_wpn_diff = wpn_inputs
        .iter()
        .zip(keep_inputs.iter())
        .any(|(a, b)| a.weapon_id != b.weapon_id || a.equip_ids != b.equip_ids);
    let upgraded = if any_wpn_diff {
        let wpn_panels = compute_squad_panels(&wpn_inputs);
        let wpn_squad = env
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
            horizon_combat_ms: env.horizon_ms,
            controller_slot: ctrl_slot,
            program: wpn_prog.clone(),
            evaluate_res_curve: false,
            require_primary_ult_closure: true,
        });
        let wpn_obj = tier_objective_score(tier, req.scenario, &wpn_rep);
        Some(Box::new(WeaponUpgradePayload {
            obj: wpn_obj,
            report: Box::new(wpn_rep),
            inputs: wpn_inputs,
            program: wpn_prog,
        }))
    } else {
        None
    };
    SolveShardResult::WeaponUpgrade {
        tier,
        upgraded,
        sims,
    }
}

fn exec_final_report_shard(
    env: &SharedSolveEnv,
    tier_idx: usize,
    tier: TierKey,
    win_opt: Option<&TierFinalWinner>,
) -> SolveShardResult {
    let req = &env.req;
    let report = if let Some(win) = win_opt {
        let hyp = &env.hypotheses[win.hyp_idx];
        let opt_panels = compute_squad_panels(&win.opt_inputs);
        let opt_squad = env
            .squad_template
            .instantiate_with_roles(&opt_panels, &hyp.roles);
        let opt_role_reports = role_reports_for_squad(&opt_squad, &win.opt_inputs);
        build_tier_solution_report(TierReportInput {
            tier,
            squad: &opt_squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &win.opt_inputs,
            role_reports: &opt_role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: env.horizon_ms,
            controller_slot: win.ctrl_slot,
            program: win.program.clone(),
            evaluate_res_curve: true,
            require_primary_ult_closure: true,
        })
    } else {
        let sq = env
            .squad_template
            .instantiate_with_roles(&env.base_panels, &env.base_roles);
        build_tier_solution_report(TierReportInput {
            tier,
            squad: &sq,
            incumbent_inputs: &req.squad,
            chosen_inputs: &req.squad,
            role_reports: &env.base_role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: env.horizon_ms,
            controller_slot: 0,
            program: Vec::new(),
            evaluate_res_curve: true,
            require_primary_ult_closure: true,
        })
    };
    SolveShardResult::FinalReport {
        tier_idx,
        report: Box::new(report),
    }
}

pub(super) fn execute_solve_shard(env: &SharedSolveEnv, task: &SolveShardTask) -> SolveShardResult {
    match task {
        SolveShardTask::Pinned { hyp_idx } => exec_pinned_shard(env, *hyp_idx),
        SolveShardTask::Beam {
            hyp_idx,
            ctrl_slot,
            synth_tier,
        } => exec_beam_shard(env, *hyp_idx, *ctrl_slot, *synth_tier),
        SolveShardTask::FastScreen(t) => {
            exec_fast_screen_shard(env, t.hyp_idx, t.ctrl_slot, t.cushion_milli, &t.raw_program)
        }
        SolveShardTask::DeepFinalist(t) => exec_deep_finalist_shard(
            env,
            ShardTierKey {
                tier: t.tier,
                hyp_idx: t.hyp_idx,
                ctrl_slot: t.ctrl_slot,
                cushion_milli: t.cushion_milli,
            },
            &t.cand_prog,
            &t.precomputed_base,
        ),
        SolveShardTask::WeaponUpgrade(t) => exec_weapon_upgrade_shard(
            env,
            ShardTierKey {
                tier: t.tier,
                hyp_idx: t.hyp_idx,
                ctrl_slot: t.ctrl_slot,
                cushion_milli: t.cushion_milli,
            },
            &t.keep_inputs,
            &t.keep_prog,
        ),
        SolveShardTask::FinalReport {
            tier_idx,
            tier,
            win_opt,
        } => exec_final_report_shard(env, *tier_idx, *tier, win_opt.as_deref()),
    }
}
