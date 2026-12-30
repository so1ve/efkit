use crate::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatReplayResponse, ResolvedRole,
    SlotLoadoutInput, SlotRoleReport,
};
use crate::build::panel::compute_squad_panels;
use crate::build::roles::{resolve_slot_role_badge, resolve_squad_roles};
use crate::engine::world::{
    SquadSlotStatic, apply_pinned_combo_priority, compile_squad_static, find_slot_by_operator_key,
};

use super::audit::compare_manual_vs_benchmark;
use super::trace::{TierReportInput, build_tier_solution_report};

pub(crate) fn role_reports_for_squad(
    squad: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
) -> Vec<SlotRoleReport> {
    squad
        .iter()
        .map(|s| SlotRoleReport {
            slot: s.slot,
            operator_id: s.operator_id.to_string(),
            intent: inputs[s.slot as usize].role_intent,
            resolved: s.role,
            badge: resolve_slot_role_badge(&s.panel, s.role),
            combo_trigger: s.kit.combo_trigger(),
        })
        .collect()
}

pub(crate) fn replay_combat(req: &CombatReplayRequest) -> CombatReplayResponse {
    let panels = compute_squad_panels(&req.squad);
    let roles: Vec<ResolvedRole> = if let Some(resolved) = &req.resolved_roles {
        if resolved.len() != panels.iter().take(4).flatten().count() {
            return CombatReplayResponse::err(CombatError::invalid_input(
                "Expected one resolved role per occupied squad slot",
            ));
        }
        let mut roles = resolved.iter().copied();
        panels
            .iter()
            .take(4)
            .map(|panel| {
                if panel.is_some() {
                    roles.next().unwrap()
                } else {
                    ResolvedRole::PureSupport
                }
            })
            .collect()
    } else {
        resolve_squad_roles(&req.squad, &panels)
            .0
            .into_iter()
            .map(|(r, _)| r)
            .collect()
    };
    let mut squad = compile_squad_static(&req.squad, &panels, &roles);
    if squad.is_empty() {
        return CombatReplayResponse::err(CombatError::simple(CombatErrorCode::EmptySquad));
    }
    apply_pinned_combo_priority(&mut squad, req.pinned_combo_priority.as_deref());

    let role_reports = role_reports_for_squad(&squad, &req.squad);
    let horizon_ms = req.scenario.horizon_ms(req.timed_seconds);
    let ctrl_slot =
        find_slot_by_operator_key(&squad, &req.main_control_operator_id).unwrap_or(0) as u8;

    let report = build_tier_solution_report(TierReportInput {
        tier: req.tier.unwrap_or_default(),
        squad: &squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &req.squad,
        role_reports: &role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: horizon_ms,
        controller_slot: ctrl_slot,
        program: req.program.clone(),
        include_details: true,
        require_primary_ult_closure: false,
    });

    let comparison = req.benchmark_program.as_ref().and_then(|bench_prog| {
        let bench_report = build_tier_solution_report(TierReportInput {
            tier: req.tier.unwrap_or_default(),
            squad: &squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &req.squad,
            role_reports: &role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: horizon_ms,
            controller_slot: ctrl_slot,
            program: bench_prog.clone(),
            include_details: false,
            require_primary_ult_closure: false,
        });
        bench_report
            .feasible
            .then(|| compare_manual_vs_benchmark(&report, &bench_report))
    });

    CombatReplayResponse {
        ok: true,
        error: None,
        report: Some(report),
        comparison,
    }
}
