use crate::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatReplayResponse, SlotCapabilityReport,
};
use crate::build::panel::compute_squad_panels;
use crate::engine::world::{
    SquadSlotStatic, apply_pinned_combo_priority, compile_squad_static, find_slot_by_operator_key,
};

use super::audit::compare_manual_vs_benchmark;
use super::trace::{TierReportInput, build_tier_solution_report};

pub(crate) fn slot_capabilities_for_squad(squad: &[SquadSlotStatic]) -> Vec<SlotCapabilityReport> {
    squad
        .iter()
        .map(|s| {
            let build_region_badge = s
                .program
                .ir
                .build_regions
                .iter()
                .find(|r| r.stance_id == s.panel.report.stance_id)
                .and_then(|r| r.badge_key)
                .map(str::to_string);
            let sum = &s.program.summary;
            SlotCapabilityReport {
                slot: s.slot,
                operator_id: s.operator_id.to_string(),
                build_region_badge,
                combo_trigger_key: sum.combo_trigger_key.to_string(),
                is_reactive_combo: sum.combo_is_reactive_telegraph || sum.combo_is_reactive_attack,
                is_final_strike_combo: sum.combo_is_final_strike,
            }
        })
        .collect()
}

pub(crate) fn replay_combat(req: &CombatReplayRequest) -> CombatReplayResponse {
    let panels = compute_squad_panels(&req.squad);
    let mut squad = compile_squad_static(&req.squad, &panels);
    if squad.is_empty() {
        return CombatReplayResponse::err(CombatError::simple(CombatErrorCode::EmptySquad));
    }
    apply_pinned_combo_priority(&mut squad, req.pinned_combo_priority.as_deref());

    let slot_capabilities = slot_capabilities_for_squad(&squad);
    let horizon_ms = req.scenario.horizon_ms(req.timed_seconds);
    let ctrl_slot =
        find_slot_by_operator_key(&squad, &req.main_control_operator_id).unwrap_or(0) as u8;

    let report = build_tier_solution_report(TierReportInput {
        tier: req.tier.unwrap_or_default(),
        squad: &squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &req.squad,
        slot_capabilities: &slot_capabilities,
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
            slot_capabilities: &slot_capabilities,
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
