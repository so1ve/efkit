use crate::combat::api::{
    AuditSeverity, CombatError, CombatErrorCode, CombatReplayRequest, CombatReplayResponse,
    CycleSummaryKind, ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode, SlotLoadoutInput,
    SlotRoleReport, TierKey, TierSolutionReport,
};
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::build::roles::{resolve_slot_role_badge, resolve_squad_roles};
use crate::combat::engine::world::{SquadSlotStatic, compile_squad_static};
use crate::combat::operators::OperatorId;
use crate::combat::plan::{report_primary_metric, scenario_horizon_ms};
use crate::combat::report::audit::compare_manual_vs_benchmark;
use crate::combat::report::energy::reserve_factor;
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
pub(super) const EASY_DPS_FLOOR: f64 = 0.85;
pub(super) const EASY_PERIODIC_DPS_FLOOR: f64 = 0.72;
pub(super) const ALL_TIERS: [TierKey; 3] = [TierKey::Easy, TierKey::Standard, TierKey::Limit];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ProgSigKey {
    pub hyp_idx: u8,
    pub ctrl_slot: u8,
    pub program: Vec<ProgramInstruction>,
}

#[derive(Clone)]
pub(super) struct WinningNative {
    pub preferred_count: usize,
    pub obj: f64,
    pub valid: bool,
    pub report: TierSolutionReport,
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub inputs: Vec<SlotLoadoutInput>,
}

pub(super) fn preference_score(value: f64, preferred_count: usize) -> f64 {
    value * (1.0 + 0.12 * preferred_count as f64)
}

pub(super) fn report_controller_closed(rep: &TierSolutionReport) -> bool {
    if !matches!(
        rep.cycle_kind,
        CycleSummaryKind::SustainedLoop | CycleSummaryKind::MultiChargeBurst
    ) {
        return true;
    }
    let end_ctrl = rep
        .cues
        .iter()
        .rev()
        .find(|c| c.blocked_reason.is_none())
        .map_or(rep.main_control_slot, |c| c.controller_slot_after);
    end_ctrl == rep.main_control_slot
        && rep
            .tail_span
            .as_ref()
            .is_none_or(|ts| ts.controller_slot == rep.main_control_slot)
}

pub(super) fn is_clean_report(rep: &TierSolutionReport) -> bool {
    rep.feasible
        && report_controller_closed(rep)
        && !rep
            .issues
            .iter()
            .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error))
}

pub(super) fn explicit_subcore_ult_count(report: &TierSolutionReport) -> usize {
    report
        .resolved_roles
        .iter()
        .filter(|r| {
            r.intent == RoleIntent::SubCore
                && report
                    .by_operator
                    .iter()
                    .any(|o| o.slot == r.slot && o.ult_casts > 0)
        })
        .count()
}

pub(super) fn tier_selection_metric(
    tier: TierKey,
    scenario: ScenarioMode,
    report: &TierSolutionReport,
) -> f64 {
    let base = report_primary_metric(scenario, report);
    if tier == TierKey::Limit {
        base
    } else {
        base * (1.0 + 0.14 * explicit_subcore_ult_count(report) as f64)
    }
}

pub(super) fn is_prefix_isomorphic_charge_loop(program: &[ProgramInstruction]) -> bool {
    if program
        .iter()
        .any(|p| p.section == crate::combat::api::SectionKind::ChargeTail)
    {
        return false;
    }
    let charge: Vec<&ProgramInstruction> = program
        .iter()
        .filter(|p| p.section == crate::combat::api::SectionKind::ChargeLoop && p.loop_round >= 1)
        .collect();
    let Some(max_round) = charge.last().map(|p| p.loop_round).filter(|&r| r >= 2) else {
        return false;
    };
    let same_step = |a: &ProgramInstruction, b: &ProgramInstruction| {
        a.slot == b.slot
            && a.operator_id == b.operator_id
            && a.action == b.action
            && a.form_id == b.form_id
    };
    let r1: Vec<&ProgramInstruction> = charge
        .iter()
        .copied()
        .filter(|p| p.loop_round == 1)
        .collect();
    if r1.is_empty() {
        return false;
    }
    for r in 2..max_round {
        let rk: Vec<&ProgramInstruction> = charge
            .iter()
            .copied()
            .filter(|p| p.loop_round == r)
            .collect();
        if rk.len() != r1.len() || !rk.iter().zip(&r1).all(|(a, b)| same_step(a, b)) {
            return false;
        }
    }
    let rlast_all: Vec<&ProgramInstruction> = charge
        .iter()
        .copied()
        .filter(|p| p.loop_round == max_round)
        .collect();
    if !rlast_all.iter().any(|p| p.is_base_ult()) {
        return false;
    }
    let rlast: Vec<&ProgramInstruction> =
        rlast_all.into_iter().filter(|p| !p.is_base_ult()).collect();
    !rlast.is_empty()
        && rlast.len() <= r1.len()
        && rlast.len() * 2 >= r1.len()
        && rlast.iter().zip(&r1).all(|(a, b)| same_step(a, b))
}

fn has_strictly_isomorphic_charge_rounds(program: &[ProgramInstruction]) -> bool {
    if program
        .iter()
        .any(|p| p.section == crate::combat::api::SectionKind::ChargeTail)
    {
        return false;
    }
    let charge: Vec<&ProgramInstruction> = program
        .iter()
        .filter(|p| p.section == crate::combat::api::SectionKind::ChargeLoop && p.loop_round >= 1)
        .collect();
    let Some(max_round) = charge.last().map(|p| p.loop_round).filter(|&r| r >= 2) else {
        return false;
    };
    let same_step = |a: &ProgramInstruction, b: &ProgramInstruction| {
        a.slot == b.slot
            && a.operator_id == b.operator_id
            && a.action == b.action
            && a.form_id == b.form_id
    };
    let r1: Vec<&ProgramInstruction> = charge
        .iter()
        .copied()
        .filter(|p| p.loop_round == 1)
        .collect();
    if r1.is_empty() {
        return false;
    }
    (2..=max_round).all(|r| {
        let rk: Vec<&ProgramInstruction> = charge
            .iter()
            .copied()
            .filter(|p| p.loop_round == r)
            .collect();
        rk.len() == r1.len() && rk.iter().zip(&r1).all(|(a, b)| same_step(a, b))
    })
}

pub(super) fn is_isomorphic_easy_loop(
    program: &[ProgramInstruction],
    charge_repeat_count: u8,
    has_tail_variation: bool,
) -> bool {
    (charge_repeat_count >= 2 && !has_tail_variation)
        || has_strictly_isomorphic_charge_rounds(program)
}

pub(super) fn is_memorizable_easy_charge(
    program: &[ProgramInstruction],
    charge_repeat_count: u8,
    has_tail_variation: bool,
) -> bool {
    if is_isomorphic_easy_loop(program, charge_repeat_count, has_tail_variation) {
        return true;
    }
    if charge_repeat_count >= 2 && is_prefix_isomorphic_charge_loop(program) {
        return true;
    }
    if !has_tail_variation && charge_repeat_count <= 1 {
        let charge_steps = program
            .iter()
            .filter(|p| {
                matches!(
                    p.section,
                    crate::combat::api::SectionKind::ChargeLoop
                        | crate::combat::api::SectionKind::ChargeTail
                )
            })
            .count();
        return charge_steps <= 8;
    }
    false
}

pub(super) fn counters_attack(report: &TierSolutionReport) -> bool {
    report
        .cues
        .iter()
        .flat_map(|c| &c.defense_events)
        .any(|event| {
            matches!(
                event.kind,
                crate::combat::api::DefenseSupportKind::CounterTriggered
            )
        })
}

pub(super) fn tier_objective_score(
    tier: TierKey,
    scenario: ScenarioMode,
    report: &TierSolutionReport,
    free_gear: bool,
) -> f64 {
    let mut score = tier_selection_metric(tier, scenario, report);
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
    if free_gear
        && scenario == ScenarioMode::Sustained
        && report
            .by_operator
            .iter()
            .filter(|s| s.ult_casts == 0)
            .count()
            >= 2
    {
        score *= 0.70;
    }
    let req_margin = tier.safety_margin_ms() as u32;
    if let Some(slack) = report.tightest_slack_ms.filter(|&ms| ms < req_margin) {
        let shortfall = (req_margin - slack) as f64;
        score *= 1.0 - (shortfall / 25_000.0).min(0.04);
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
    if !report.feasible
        || (scenario == ScenarioMode::Sustained && !report_controller_closed(report))
    {
        score *= 0.12;
    }
    if scenario == ScenarioMode::Sustained {
        let mut seen_primary_ult = false;
        let mut unconsumed_post_primary_link_ults = 0i32;
        for (idx, cue) in report.cues.iter().enumerate() {
            if cue.section != crate::combat::api::SectionKind::BurstPayoff
                || !cue.is_base_ult()
                || cue.blocked_reason.is_some()
            {
                continue;
            }
            let role = report
                .resolved_roles
                .iter()
                .find(|r| r.slot == cue.slot)
                .map(|r| r.resolved);
            if role == Some(ResolvedRole::PrimaryCore) {
                seen_primary_ult = true;
            } else if seen_primary_ult
                && role == Some(ResolvedRole::PureSupport)
                && cue.sp_delta <= 0.0
                && cue.active_stance_owner_slot.is_none()
                && (cue.grants_link
                    || report.multi_lane.buff_spans.iter().any(|b| {
                        b.owner_slot == Some(cue.slot)
                            && b.damage_window_end.is_some()
                            && b.start_combat_ms >= cue.press_combat_ms
                            && b.start_combat_ms <= cue.release_combat_ms.saturating_add(500)
                    }))
                && !report.cues[idx + 1..].iter().any(|later| {
                    later.blocked_reason.is_none()
                        && ((later.slot == cue.slot && later.is_derived_ult())
                            || ((matches!(
                                later.action,
                                crate::combat::api::InstructionActionKind::Ultimate
                                    | crate::combat::api::InstructionActionKind::Plunge
                            ) || (later.action
                                == crate::combat::api::InstructionActionKind::Battle
                                && later.active_stance_owner_slot.is_some()))
                                && report.resolved_roles.iter().any(|r| {
                                    r.slot == later.slot && r.resolved != ResolvedRole::PureSupport
                                })))
                })
            {
                unconsumed_post_primary_link_ults += 1;
            }
        }
        if unconsumed_post_primary_link_ults > 0 {
            score *= 0.90_f64.powi(unconsumed_post_primary_link_ults);
        }
    }
    score *= reserve_factor(&report.charge_by_slot, tier.charge_cushion()).powf(0.15);
    match tier {
        TierKey::Easy => {
            if scenario == ScenarioMode::Sustained {
                let has_core_slot = report
                    .resolved_roles
                    .iter()
                    .any(|r| r.resolved != ResolvedRole::PureSupport);
                let ctrl_is_pure_support = has_core_slot
                    && report
                        .resolved_roles
                        .iter()
                        .find(|r| r.slot == report.main_control_slot)
                        .is_some_and(|r| {
                            r.resolved == ResolvedRole::PureSupport
                                && r.intent != RoleIntent::PrimaryCore
                        });
                if ctrl_is_pure_support && !counters_attack(report) {
                    score *= 0.82;
                }
                let uncast_subcores = report
                    .resolved_roles
                    .iter()
                    .filter(|r| {
                        r.resolved == ResolvedRole::SubCore
                            && !report
                                .by_operator
                                .iter()
                                .any(|o| o.slot == r.slot && o.ult_casts > 0)
                    })
                    .count();
                if uncast_subcores > 0 {
                    score *= 0.90_f64.powi(uncast_subcores as i32);
                }
                if !is_memorizable_easy_charge(
                    &report.program,
                    report.charge_repeat_count,
                    report.has_tail_variation,
                ) {
                    score *= 0.82;
                } else if !is_isomorphic_easy_loop(
                    &report.program,
                    report.charge_repeat_count,
                    report.has_tail_variation,
                ) {
                    score *= 0.94;
                }
            }
            // In a repeating loop a successful guard also covers an enemy attack.
            if counters_attack(report) {
                score *= 1.10;
            }
            score *= 1.0 / (1.0 + 0.004 * f64::from(report.button_press_count));
        }
        TierKey::Standard => {
            score -= (report.button_press_count as f64) * 18.0;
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
            intent: inputs[s.slot as usize].role_intent,
            resolved: s.role,
            badge: s.role_badge,
            combo_trigger: s.kit.combo_trigger(),
        })
        .collect()
}

pub(super) fn build_final_tier_report(
    ctx: &SolveContext<'_>,
    win: &WinningNative,
) -> TierSolutionReport {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[win.hyp_idx];
    let opt_panels = compute_squad_panels(&win.inputs);
    let opt_squad = ctx
        .squad_template
        .instantiate_with_roles(&opt_panels, &hyp.roles);
    let opt_role_reports = role_reports_for_squad(&opt_squad, &win.inputs);
    build_tier_solution_report(TierReportInput {
        tier: win.report.tier,
        squad: &opt_squad,
        incumbent_inputs: &req.squad,
        chosen_inputs: &win.inputs,
        role_reports: &opt_role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: ctx.horizon_ms,
        controller_slot: win.ctrl_slot,
        program: win.report.program.clone(),
        include_details: true,
        require_primary_ult_closure: true,
    })
}

pub(crate) fn replay_combat(req: &CombatReplayRequest) -> CombatReplayResponse {
    let panels = compute_squad_panels(&req.squad);
    let roles = if let Some(resolved) = &req.resolved_roles {
        if resolved.len() != panels.iter().take(4).flatten().count() {
            return CombatReplayResponse::err(CombatError::invalid_input(
                "Expected one resolved role per occupied squad slot",
            ));
        }
        let mut roles = resolved.iter().copied();
        panels
            .iter()
            .take(4)
            .map(|panel| match panel {
                Some(panel) => {
                    let role = roles.next().unwrap();
                    (role, resolve_slot_role_badge(panel, role))
                }
                None => (ResolvedRole::PureSupport, None),
            })
            .collect()
    } else {
        resolve_squad_roles(&req.squad, &panels).0
    };
    let squad = compile_squad_static(&req.squad, &panels, &roles);
    if squad.is_empty() {
        return CombatReplayResponse::err(CombatError::simple(CombatErrorCode::EmptySquad));
    }

    let role_reports = role_reports_for_squad(&squad, &req.squad);
    let horizon_ms = scenario_horizon_ms(req.scenario, req.timed_seconds);

    let ctrl_key = req.main_control_operator_id.trim();
    let ctrl_slot = squad
        .iter()
        .position(|s| {
            !ctrl_key.is_empty()
                && (s.operator_id == ctrl_key
                    || OperatorId::from_id_or_alias(ctrl_key)
                        .is_some_and(|op| op.as_char_id() == s.operator_id))
        })
        .unwrap_or(0) as u8;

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
        tactical_item_events: report.tactical_item_events.clone(),
        report: Some(report),
        comparison,
    }
}
