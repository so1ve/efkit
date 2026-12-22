use crate::combat::api::{
    AuditSeverity, CombatReplayRequest, CombatReplayResponse, CueConditionKind, HoldKind,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SlotLoadoutInput,
    SlotRoleReport, TierKey, TierSolutionReport,
};
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::world::{SquadSlotStatic, compile_squad_static};
use crate::combat::operators::OperatorId;
use crate::combat::plan::contract::resolve_squad_roles;
use crate::combat::report::audit::compare_manual_vs_benchmark;
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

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
    primary_slot: Option<u8>,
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
        let _ = primary_slot;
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
            operator_id: s.operator_id.clone(),
            operator_name: s.operator_name.clone(),
            intent: inputs[s.slot as usize].role_intent,
            resolved: s.role,
            badge: s.role_badge.clone(),
        })
        .collect()
}

pub(crate) fn replay_combat(
    catalog: &'static CombatCatalogIndex,
    req: &CombatReplayRequest,
) -> CombatReplayResponse {
    let panels = compute_squad_panels(catalog, &req.squad);
    let (roles, role_reports, _) = resolve_squad_roles(catalog, &req.squad, &panels);
    let squad = compile_squad_static(catalog, &req.squad, &panels, &roles);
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
        catalog,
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
            catalog,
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
