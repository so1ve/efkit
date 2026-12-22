use crate::combat::api::{
    AuditSeverity, CombatReplayRequest, CombatReplayResponse, CueConditionKind, GearScope,
    HoldKind, InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode,
    SlotLoadoutInput, SlotRoleReport, TierKey, TierSolutionReport,
};
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::build::roles::resolve_squad_roles;
use crate::combat::engine::world::{SquadSlotStatic, compile_squad_static};
use crate::combat::operators::OperatorId;
use crate::combat::report::audit::compare_manual_vs_benchmark;
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::loadout_opt::{LoadoutOptRequest, optimize_loadout_for_program};

pub(super) const ALL_TIERS: [TierKey; 3] = [TierKey::Easy, TierKey::Standard, TierKey::Limit];

pub(super) type ProgStepSig = (
    u8,
    InstructionActionKind,
    Option<String>,
    CueConditionKind,
    u8,
    Option<HoldKind>,
);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ProgSigKey {
    pub hyp_idx: u8,
    pub ctrl_slot: u8,
    pub cushion_milli: u16,
    pub sig: Vec<ProgStepSig>,
}

pub(super) struct WinningNative {
    pub obj: f64,
    pub report: TierSolutionReport,
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub inputs: Vec<SlotLoadoutInput>,
    pub program: Vec<ProgramInstruction>,
}

pub(super) struct CarryOverSolution {
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub inputs: Vec<SlotLoadoutInput>,
    pub program: Vec<ProgramInstruction>,
    pub dps: f64,
}

pub(super) struct TierFinalWinner {
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub opt_inputs: Vec<SlotLoadoutInput>,
    pub program: Vec<ProgramInstruction>,
}

pub(super) struct TierFinalSpec {
    pub tier: TierKey,
    pub winner: Option<TierFinalWinner>,
}

pub(super) fn tier_charge_cushion(tier: TierKey) -> f64 {
    match tier {
        TierKey::Easy => 0.09,
        TierKey::Standard => 0.04,
        TierKey::Limit => 0.0,
    }
}

pub(super) fn build_prog_sig(prog: &[ProgramInstruction]) -> Vec<ProgStepSig> {
    prog.iter()
        .map(|p| {
            (
                p.slot,
                p.action,
                p.form_id.clone(),
                p.cue,
                p.cue_value,
                p.hold_kind,
            )
        })
        .collect()
}

pub(super) fn is_clean_report(rep: &TierSolutionReport) -> bool {
    rep.feasible
        && !rep
            .issues
            .iter()
            .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error))
}

pub(super) fn tier_objective_score(
    tier: TierKey,
    scenario: ScenarioMode,
    report: &TierSolutionReport,
) -> f64 {
    let mut score = if scenario == ScenarioMode::Timed {
        report.total_damage
    } else {
        report.elapsed_dps
    };
    if scenario == ScenarioMode::Sustained
        && report
            .resolved_roles
            .iter()
            .any(|r| r.resolved == ResolvedRole::PrimaryCore)
        && !report.resolved_roles.iter().any(|r| {
            r.resolved == ResolvedRole::PrimaryCore
                && report
                    .by_operator
                    .iter()
                    .any(|o| o.slot == r.slot && o.ult_casts > 0)
        })
    {
        score *= 0.25;
    }
    let req_margin = tier.safety_margin_ms() as u32;
    if report.tightest_slack_ms < req_margin {
        let shortfall = (req_margin - report.tightest_slack_ms) as f64;
        score *= (1.0 - (shortfall / 3500.0).min(0.12)).max(0.88);
    }
    let dropped_warns = report
        .cues
        .iter()
        .filter(|c| c.coverage_warning.is_some())
        .count();
    if dropped_warns > 0 {
        score *= 0.80_f64.powi(dropped_warns as i32);
    }
    let audit_warns = report
        .issues
        .iter()
        .filter(|iss| matches!(iss.severity, AuditSeverity::Warn | AuditSeverity::Error))
        .count();
    if audit_warns > 0 {
        score *= 0.45_f64.powi(audit_warns as i32);
    }
    if !report.feasible {
        score *= 0.12;
    }
    match tier {
        TierKey::Easy => {
            let cushion = tier_charge_cushion(TierKey::Easy);
            for cr in &report.charge_by_slot {
                if cr.required_eff > 1.0005 && cr.actual_eff + 1e-4 < cr.required_eff + cushion {
                    score *= 0.88;
                }
            }
            if report.has_tail_variation {
                score *= 0.975;
            }
            score -= (report.button_press_count as f64) * 35.0;
        }
        TierKey::Standard => {
            let cushion = tier_charge_cushion(TierKey::Standard);
            for cr in &report.charge_by_slot {
                if cr.required_eff > 1.0005 && cr.actual_eff + 1e-4 < cr.required_eff + cushion {
                    score *= 0.94;
                }
            }
            score -= (report.button_press_count as f64) * 12.0;
        }
        TierKey::Limit => {}
    }
    score
}

pub(super) fn role_reports_for_squad(
    squad: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
) -> Vec<SlotRoleReport> {
    squad
        .iter()
        .map(|s| SlotRoleReport {
            slot: s.slot,
            operator_id: s.operator_id.to_string(),
            operator_name: s.operator_name.to_string(),
            intent: inputs[s.slot as usize].role_intent,
            resolved: s.role,
            badge: s.role_badge.clone(),
        })
        .collect()
}

pub(super) fn apply_carry_over_and_build_spec(
    ctx: &SolveContext<'_>,
    tier: TierKey,
    cushion: f64,
    mut best_report: Option<WinningNative>,
    carry_over_solutions: &mut Vec<CarryOverSolution>,
    sims_evaluated: &mut u32,
) -> (TierFinalSpec, Option<(usize, u8)>) {
    let req = ctx.req;
    for prev in carry_over_solutions.iter() {
        let needs_fallback = best_report
            .as_ref()
            .is_none_or(|cur| !cur.report.feasible || cur.report.elapsed_dps + 0.5 < prev.dps);
        if !needs_fallback {
            continue;
        }
        let hyp = &ctx.hypotheses[prev.hyp_idx];
        let mut warm_prev = hyp.clone();
        warm_prev.seed_inputs.clone_from(&prev.inputs);
        let carry_scope = if req.gear_scope == GearScope::LockedOnly {
            GearScope::LockedOnly
        } else {
            GearScope::KeepWeapons
        };
        let (reopt_inputs, reopt_prog, _, _) = optimize_loadout_for_program(
            &LoadoutOptRequest {
                squad_template: &ctx.squad_template,
                hyp: &warm_prev,
                gear_scope: carry_scope,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: ctx.horizon_ms,
                controller_slot: prev.ctrl_slot,
                raw_program: &prev.program,
                charge_cushion: cushion,
                preserve_exact_program: true,
                deep_polish: true,
            },
            sims_evaluated,
        );
        let eval_cand = |inps: Vec<SlotLoadoutInput>, prg: Vec<ProgramInstruction>| {
            let opt_panels = compute_squad_panels(&inps);
            let opt_squad = ctx
                .squad_template
                .instantiate_with_roles(&opt_panels, &hyp.roles);
            let opt_role_reports = role_reports_for_squad(&opt_squad, &inps);
            let rep = build_tier_solution_report(TierReportInput {
                tier,
                squad: &opt_squad,
                incumbent_inputs: &req.squad,
                chosen_inputs: &inps,
                role_reports: &opt_role_reports,
                target: &req.target,
                scenario: req.scenario,
                horizon_combat_ms: ctx.horizon_ms,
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
        let winner_pair = Some((win.hyp_idx, win.ctrl_slot));
        carry_over_solutions.push(CarryOverSolution {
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
        let spec = TierFinalSpec {
            tier,
            winner: Some(TierFinalWinner {
                hyp_idx: win.hyp_idx,
                ctrl_slot: win.ctrl_slot,
                opt_inputs,
                program: win.report.program,
            }),
        };
        (spec, winner_pair)
    } else {
        (TierFinalSpec { tier, winner: None }, None)
    }
}

pub(super) fn build_final_tier_report(
    ctx: &SolveContext<'_>,
    spec: &TierFinalSpec,
) -> TierSolutionReport {
    let req = ctx.req;
    if let Some(win) = &spec.winner {
        let hyp = &ctx.hypotheses[win.hyp_idx];
        let opt_panels = compute_squad_panels(&win.opt_inputs);
        let opt_squad = ctx
            .squad_template
            .instantiate_with_roles(&opt_panels, &hyp.roles);
        let opt_role_reports = role_reports_for_squad(&opt_squad, &win.opt_inputs);
        build_tier_solution_report(TierReportInput {
            tier: spec.tier,
            squad: &opt_squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &win.opt_inputs,
            role_reports: &opt_role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: ctx.horizon_ms,
            controller_slot: win.ctrl_slot,
            program: win.program.clone(),
            evaluate_res_curve: true,
            require_primary_ult_closure: true,
        })
    } else {
        let sq = ctx
            .squad_template
            .instantiate_with_roles(&ctx.base_panels, &ctx.base_roles);
        build_tier_solution_report(TierReportInput {
            tier: spec.tier,
            squad: &sq,
            incumbent_inputs: &req.squad,
            chosen_inputs: &req.squad,
            role_reports: &ctx.base_role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: ctx.horizon_ms,
            controller_slot: 0,
            program: Vec::new(),
            evaluate_res_curve: true,
            require_primary_ult_closure: true,
        })
    }
}

pub(crate) fn replay_combat(req: &CombatReplayRequest) -> CombatReplayResponse {
    let panels = compute_squad_panels(&req.squad);
    let (roles, role_reports, _) = resolve_squad_roles(&req.squad, &panels);
    let squad = compile_squad_static(&req.squad, &panels, &roles);
    if squad.is_empty() {
        return CombatReplayResponse::err("请至少编入 1 名干员");
    }

    let horizon_ms = if req.scenario == ScenarioMode::Timed {
        Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
    } else {
        None
    };

    let ctrl_slot = squad
        .iter()
        .position(|s| {
            let key = if !req.main_control_operator_id.trim().is_empty() {
                req.main_control_operator_id.trim()
            } else {
                req.main_control_operator.trim()
            };
            s.operator_id == key
                || s.operator_name == key
                || OperatorId::from_id_or_alias(key)
                    .is_some_and(|op| op.as_char_id() == s.operator_id)
        })
        .unwrap_or(0) as u8;

    let report = build_tier_solution_report(TierReportInput {
        tier: TierKey::Standard,
        squad: &squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &req.squad,
        role_reports: &role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: horizon_ms,
        controller_slot: ctrl_slot,
        program: req.program.clone(),
        evaluate_res_curve: true,
        require_primary_ult_closure: false,
    });

    let comparison = req.benchmark_program.as_ref().map(|bench_prog| {
        let bench_report = build_tier_solution_report(TierReportInput {
            tier: TierKey::Standard,
            squad: &squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &req.squad,
            role_reports: &role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: horizon_ms,
            controller_slot: ctrl_slot,
            program: bench_prog.clone(),
            evaluate_res_curve: false,
            require_primary_ult_closure: false,
        });
        compare_manual_vs_benchmark(&report, &bench_report)
    });

    CombatReplayResponse {
        ok: true,
        error: None,
        report: Some(report),
        comparison,
    }
}
