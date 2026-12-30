use rustc_hash::FxHashSet;

use crate::api::{
    AuditSeverity, ChargeStatusCode, CueLinkageKind, CycleSummaryKind, InstructionActionKind,
    ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode, SectionKind, SlotChargeReport,
    SlotLoadoutInput, TierKey, TierSolutionReport,
};
use crate::build::panel::compute_squad_panels;
use crate::report::energy::charge_target;
use crate::report::replay::role_reports_for_squad;
use crate::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
pub(super) const EASY_DPS_FLOOR: f64 = 0.85;
pub(super) const EASY_PRESS_COST: f64 = 0.002;
pub(super) const EASY_NON_SUSTAINED_PRESS_COST: f64 = 0.00045;
pub(super) const STANDARD_PRESS_COST: f64 = 0.00015;
pub(super) const ALL_TIERS: [TierKey; 3] = [TierKey::Easy, TierKey::Standard, TierKey::Limit];

/// Unified scale-invariant button-press cost shared by fast screening, LNS, and
/// final tier ranking. Limit (`cost == 0.0`) applies zero press penalty.
pub(super) fn apply_tier_press_cost(
    tier: TierKey,
    scenario: ScenarioMode,
    value: f64,
    presses: u32,
) -> f64 {
    let cost = match tier {
        TierKey::Easy if scenario == ScenarioMode::Sustained => EASY_PRESS_COST,
        TierKey::Easy => EASY_NON_SUSTAINED_PRESS_COST,
        TierKey::Standard => STANDARD_PRESS_COST,
        TierKey::Limit => 0.0,
    };
    if cost == 0.0 {
        value
    } else {
        value / (1.0 + cost * f64::from(presses))
    }
}

/// Continuous per-slot tight-charge risk factor in `(0.0, 1.0]` shared by loadout
/// optimization (`loadout_opt.rs`) and final tier ranking (`finalize.rs`).
/// Limit (`cushion == 0.0`) always returns `1.0`.
pub(super) fn slot_charge_risk_factor(
    status: ChargeStatusCode,
    actual_eff: f64,
    required_eff: f64,
    cushion: f64,
) -> f64 {
    if cushion <= 0.0 || status != ChargeStatusCode::Tight || required_eff <= 1.0005 {
        return 1.0;
    }
    let target = charge_target(required_eff, cushion);
    let shortfall = ((target - actual_eff) / cushion).clamp(0.0, 1.0);
    let max_penalty_base = if cushion > 0.04 { 0.94_f64 } else { 0.97_f64 };
    max_penalty_base.powf(shortfall)
}

pub(super) fn squad_charge_risk_factor(charges: &[SlotChargeReport], cushion: f64) -> f64 {
    charges.iter().fold(1.0, |acc, cr| {
        acc * slot_charge_risk_factor(cr.status, cr.actual_eff, cr.required_eff, cushion)
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ProgSigKey {
    pub hyp_idx: u8,
    pub ctrl_slot: u8,
    pub program: Vec<ProgramInstruction>,
}

impl ProgSigKey {
    pub(super) fn new(hyp_idx: usize, ctrl_slot: u8, program: Vec<ProgramInstruction>) -> Self {
        Self {
            hyp_idx: hyp_idx as u8,
            ctrl_slot,
            program,
        }
    }
}

pub(super) fn is_periodic_report(report: &TierSolutionReport) -> bool {
    report.charge_repeat_count >= 2 && !report.has_tail_variation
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

pub(super) fn is_valid_clean(w: &WinningNative) -> bool {
    w.valid && is_clean_report(&w.report)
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

pub(super) fn explicit_subcore_multiplier(tier: TierKey, count: usize) -> f64 {
    if tier == TierKey::Limit {
        1.0
    } else {
        // Modest preference honoring explicit SubCore intent without overriding
        // large real DPS losses.
        1.0 + 0.05 * count.min(2) as f64
    }
}

pub(super) fn tier_selection_metric(
    tier: TierKey,
    scenario: ScenarioMode,
    report: &TierSolutionReport,
) -> f64 {
    scenario.report_primary_metric(report)
        * explicit_subcore_multiplier(tier, explicit_subcore_ult_count(report))
}

/// Measurable execution-burden metrics used by Easy scoring and cross-tier
/// reconciliation (actual button presses, pace, memorized steps, distinct moves,
/// tail variation, controller switches, tight/precise windows, and charge margin).
#[derive(Clone, Copy, Debug)]
pub(super) struct EasyExecutionBurden {
    pub button_presses: u32,
    pub presses_per_min: f64,
    pub memorized_charge_steps: u32,
    pub distinct_charge_moves: u32,
    pub is_periodic: bool,
    pub has_tail_variation: bool,
    pub switch_count: u32,
    pub tight_window_count: u32,
    pub precise_followup_count: u32,
}

fn memorized_charge_complexity(program: &[ProgramInstruction], is_periodic: bool) -> (u32, u32) {
    let mut memorized = 0u32;
    let mut distinct = FxHashSet::default();
    for p in program {
        if p.action == InstructionActionKind::Hold {
            continue;
        }
        let in_scope = if is_periodic {
            p.section == SectionKind::Opener
                || (p.section == SectionKind::ChargeLoop && p.loop_round == 1)
        } else {
            matches!(
                p.section,
                SectionKind::Opener | SectionKind::ChargeLoop | SectionKind::ChargeTail
            )
        };
        if in_scope {
            memorized += 1;
            distinct.insert((p.slot, p.action, p.form_id.as_deref()));
        }
    }
    (memorized, distinct.len() as u32)
}

impl EasyExecutionBurden {
    pub(super) fn from_report(report: &TierSolutionReport) -> Self {
        let is_periodic = is_periodic_report(report);
        let (memorized_charge_steps, distinct_charge_moves) =
            memorized_charge_complexity(&report.program, is_periodic);
        let presses_per_min =
            f64::from(report.button_press_count) * 60_000.0 / (report.elapsed_ms.max(1000) as f64);
        let switch_count = report
            .program
            .iter()
            .filter(|p| p.action == InstructionActionKind::SwitchController)
            .count() as u32;
        let easy_margin = TierKey::Easy.safety_margin_ms() as u32;
        let mut tight_window_count = 0u32;
        let mut precise_followup_count = 0u32;
        for cue in &report.cues {
            if cue.coverage_warning.is_some() || cue.slack_ms.is_some_and(|ms| ms < easy_margin) {
                tight_window_count += 1;
            }
            if matches!(
                cue.linkage,
                Some(CueLinkageKind::DerivedFollowUp {
                    is_precise_timing: true,
                    ..
                })
            ) {
                precise_followup_count += 1;
            }
        }
        Self {
            button_presses: report.button_press_count,
            presses_per_min,
            memorized_charge_steps,
            distinct_charge_moves,
            is_periodic,
            has_tail_variation: report.has_tail_variation,
            switch_count,
            tight_window_count,
            precise_followup_count,
        }
    }
}

pub(super) fn easy_sustained_tier_multiplier(
    program: &[ProgramInstruction],
    charge_repeat_count: u8,
    has_tail_variation: bool,
    ctrl_is_pure_support_uncountered: bool,
    uncast_subcore_count: usize,
) -> f64 {
    let is_periodic = is_isomorphic_easy_loop(program, charge_repeat_count, has_tail_variation);
    let mut mult = if is_periodic {
        1.0
    } else if is_memorizable_easy_charge(program, charge_repeat_count, has_tail_variation) {
        0.95
    } else {
        0.89
    };
    let (memorized_steps, distinct_moves) = memorized_charge_complexity(program, is_periodic);
    mult /= 1.0 + 0.004 * f64::from(memorized_steps.saturating_sub(6));
    mult /= 1.0 + 0.003 * f64::from(distinct_moves.saturating_sub(5));
    let switch_count = program
        .iter()
        .filter(|p| p.action == InstructionActionKind::SwitchController)
        .count();
    if switch_count > 0 {
        mult *= 0.97_f64.powi(switch_count.min(4) as i32);
    }
    if ctrl_is_pure_support_uncountered {
        mult *= 0.88;
    }
    if uncast_subcore_count > 0 {
        mult *= 0.92_f64.powi(uncast_subcore_count as i32);
    }
    mult
}

/// Principled Easy-vs-Standard adoption decision during cross-tier reconciliation.
/// Guarantees Easy never keeps a lower-DPS route that also requires MORE button
/// presses than a clean, valid Easy-retiered Standard route.
pub(super) fn should_easy_adopt_standard(
    scenario: ScenarioMode,
    easy: &WinningNative,
    adapted: &WinningNative,
) -> bool {
    if !is_valid_clean(adapted) {
        return false;
    }
    if !is_valid_clean(easy) {
        return true;
    }
    let easy_metric = scenario.report_primary_metric(&easy.report);
    let std_metric = scenario.report_primary_metric(&adapted.report);
    if std_metric <= easy_metric {
        return false;
    }
    let easy_b = EasyExecutionBurden::from_report(&easy.report);
    let std_b = EasyExecutionBurden::from_report(&adapted.report);

    // 1. Strict no-inversion: never prefer a lower-DPS route with MORE button presses.
    if easy_b.button_presses > std_b.button_presses {
        return true;
    }
    // 2. Pareto dominance on DPS + Easy burden: Standard has <= presses, is at
    //    least as simple structurally, and is no worse on switches, tight windows,
    //    or Easy charge cushion.
    let easy_tight_chg = easy
        .report
        .charge_by_slot
        .iter()
        .filter(|c| c.status == ChargeStatusCode::Tight)
        .count();
    let std_tight_chg = adapted
        .report
        .charge_by_slot
        .iter()
        .filter(|c| c.status == ChargeStatusCode::Tight)
        .count();
    let std_at_least_as_simple = (!easy_b.is_periodic && scenario == ScenarioMode::Sustained)
        || (std_b.is_periodic && easy_b.is_periodic)
        || (scenario == ScenarioMode::Sustained
            && !std_b.has_tail_variation
            && std_b.memorized_charge_steps <= easy_b.memorized_charge_steps
            && std_b.distinct_charge_moves <= easy_b.distinct_charge_moves);
    if std_at_least_as_simple
        && std_b.button_presses <= easy_b.button_presses
        && std_b.switch_count <= easy_b.switch_count
        && std_b.tight_window_count <= easy_b.tight_window_count
        && std_tight_chg <= easy_tight_chg
    {
        return true;
    }
    // 3. DPS floor: never sacrifice > 15% DPS for periodicity (no 72% loophole).
    if easy_metric < std_metric * EASY_DPS_FLOOR {
        return true;
    }
    // 4. Principled trade-off on Easy's full measurable execution-burden objective.
    preference_score(adapted.obj, adapted.preferred_count)
        > preference_score(easy.obj, easy.preferred_count)
}

fn same_charge_step(a: &ProgramInstruction, b: &ProgramInstruction) -> bool {
    a.slot == b.slot
        && a.operator_id == b.operator_id
        && a.action == b.action
        && a.form_id == b.form_id
}

fn extract_charge_rounds(
    program: &[ProgramInstruction],
) -> Option<(Vec<&ProgramInstruction>, u8, Vec<&ProgramInstruction>)> {
    if program
        .iter()
        .any(|p| p.section == crate::api::SectionKind::ChargeTail)
    {
        return None;
    }
    let charge: Vec<&ProgramInstruction> = program
        .iter()
        .filter(|p| p.section == crate::api::SectionKind::ChargeLoop && p.loop_round >= 1)
        .collect();
    let max_round = charge.last().map(|p| p.loop_round).filter(|&r| r >= 2)?;
    let r1: Vec<&ProgramInstruction> = charge
        .iter()
        .copied()
        .filter(|p| p.loop_round == 1)
        .collect();
    if r1.is_empty() {
        return None;
    }
    Some((charge, max_round, r1))
}

pub(super) fn is_prefix_isomorphic_charge_loop(program: &[ProgramInstruction]) -> bool {
    let Some((charge, max_round, r1)) = extract_charge_rounds(program) else {
        return false;
    };
    for r in 2..max_round {
        let rk: Vec<&ProgramInstruction> = charge
            .iter()
            .copied()
            .filter(|p| p.loop_round == r)
            .collect();
        if rk.len() != r1.len() || !rk.iter().zip(&r1).all(|(a, b)| same_charge_step(a, b)) {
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
        && rlast.iter().zip(&r1).all(|(a, b)| same_charge_step(a, b))
}

fn has_strictly_isomorphic_charge_rounds(program: &[ProgramInstruction]) -> bool {
    let Some((charge, max_round, r1)) = extract_charge_rounds(program) else {
        return false;
    };
    (2..=max_round).all(|r| {
        let rk: Vec<&ProgramInstruction> = charge
            .iter()
            .copied()
            .filter(|p| p.loop_round == r)
            .collect();
        rk.len() == r1.len() && rk.iter().zip(&r1).all(|(a, b)| same_charge_step(a, b))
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
                    crate::api::SectionKind::ChargeLoop | crate::api::SectionKind::ChargeTail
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
        .any(|event| matches!(event.kind, crate::api::DefenseSupportKind::CounterTriggered))
}

pub(super) fn tier_objective_score(
    tier: TierKey,
    scenario: ScenarioMode,
    report: &TierSolutionReport,
    free_gear: bool,
) -> f64 {
    let mut score = tier_selection_metric(tier, scenario, report);
    if scenario == ScenarioMode::Sustained {
        let primary_missing_ult = report.resolved_roles.iter().any(|r| {
            r.resolved == ResolvedRole::PrimaryCore
                && !report
                    .by_operator
                    .iter()
                    .any(|o| o.slot == r.slot && o.ult_casts > 0)
        });
        if primary_missing_ult {
            score *= 0.25;
        }
    }
    if tier != TierKey::Limit
        && free_gear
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
    if req_margin > 0
        && let Some(slack) = report.tightest_slack_ms.filter(|&ms| ms < req_margin)
    {
        let shortfall = (req_margin - slack) as f64;
        score *= 1.0 - 0.02 * (shortfall / f64::from(req_margin));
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
    if tier != TierKey::Limit && scenario == ScenarioMode::Sustained {
        let mut seen_primary_ult = false;
        let mut unconsumed_post_primary_link_ults = 0i32;
        for (idx, cue) in report.cues.iter().enumerate() {
            if cue.section != SectionKind::BurstPayoff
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
                                InstructionActionKind::Ultimate | InstructionActionKind::Plunge
                            ) || (later.action == InstructionActionKind::Battle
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
    score *= squad_charge_risk_factor(&report.charge_by_slot, tier.charge_cushion());
    if tier == TierKey::Easy {
        let burden = EasyExecutionBurden::from_report(report);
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
            score *= easy_sustained_tier_multiplier(
                &report.program,
                report.charge_repeat_count,
                report.has_tail_variation,
                ctrl_is_pure_support && !counters_attack(report),
                uncast_subcores,
            );
            score /= 1.0 + 0.0015 * (burden.presses_per_min - 30.0).max(0.0);
        }
        if burden.tight_window_count > 0 {
            score *= 0.985_f64.powi(burden.tight_window_count.min(6) as i32);
        }
        if burden.precise_followup_count > 0 {
            score *= 0.98_f64.powi(burden.precise_followup_count.min(4) as i32);
        }
        // In a repeating loop a successful guard also covers an enemy attack.
        if counters_attack(report) {
            score *= 1.10;
        }
    }
    apply_tier_press_cost(tier, scenario, score, report.button_press_count)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{
        CueConditionKind, Elem, MultiLaneReport, OperatorContributionReport, SlotRoleReport,
    };

    fn dummy_inst(slot: u8, section: SectionKind, loop_round: u8) -> ProgramInstruction {
        ProgramInstruction {
            slot,
            operator_id: format!("op_{slot}"),
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section,
            loop_round,
        }
    }

    fn dummy_report(
        tier: TierKey,
        dps: f64,
        elapsed_ms: u64,
        presses: u32,
        charge_repeat_count: u8,
        has_tail_variation: bool,
        program: Vec<ProgramInstruction>,
    ) -> TierSolutionReport {
        let total_damage = dps * (elapsed_ms as f64 / 1000.0);
        TierSolutionReport {
            tier,
            feasible: true,
            infeasible_reason: None,
            cycle_kind: CycleSummaryKind::SustainedLoop,
            main_control_slot: 0,
            main_control_operator_id: "op_0".into(),
            combo_priority_slots: Vec::new(),
            combo_priority_constrained: false,
            resolved_roles: vec![
                SlotRoleReport {
                    slot: 0,
                    operator_id: "op_0".into(),
                    intent: RoleIntent::Auto,
                    resolved: ResolvedRole::PrimaryCore,
                    badge: None,
                    combo_trigger: crate::api::ComboTriggerKind::FinalStrike,
                },
                SlotRoleReport {
                    slot: 1,
                    operator_id: "op_1".into(),
                    intent: RoleIntent::Auto,
                    resolved: ResolvedRole::PureSupport,
                    badge: None,
                    combo_trigger: crate::api::ComboTriggerKind::FinalStrike,
                },
                SlotRoleReport {
                    slot: 2,
                    operator_id: "op_2".into(),
                    intent: RoleIntent::Auto,
                    resolved: ResolvedRole::PureSupport,
                    badge: None,
                    combo_trigger: crate::api::ComboTriggerKind::FinalStrike,
                },
            ],
            squad_loadout: Vec::new(),
            panels: Vec::new(),
            charge_by_slot: Vec::new(),
            tactical_item_events: Vec::new(),
            elapsed_ms,
            combat_ms: elapsed_ms,
            total_damage,
            burst_damage: total_damage * 0.5,
            elapsed_dps: dps,
            combat_dps: dps,
            burst_elapsed_dps: dps,
            enemy_hp: 1.0,
            hp_cut_pct: 100.0,
            sp_consumed_total: 0.0,
            sp_recovered_total: 0.0,
            expected_extra_sp: 0.0,
            sp_overflow_total: 0.0,
            button_press_count: presses,
            charge_repeat_count,
            has_tail_variation,
            tightest_slack_ms: Some(1500),
            program,
            sections: Vec::new(),
            cues: Vec::new(),
            multi_lane: MultiLaneReport {
                total_elapsed_ms: elapsed_ms,
                total_combat_ms: elapsed_ms,
                controller_chains: Vec::new(),
                actor_spans: Vec::new(),
                cinematic_spans: Vec::new(),
                hits: Vec::new(),
                buff_spans: Vec::new(),
                combo_prompt_spans: Vec::new(),
                controller_spans: Vec::new(),
                stance_spans: Vec::new(),
            },
            by_operator: vec![
                OperatorContributionReport {
                    slot: 0,
                    operator_id: "op_0".into(),
                    element: Elem::Physical,
                    direct_damage: total_damage,
                    reaction_damage: 0.0,
                    true_damage: 0.0,
                    total_damage,
                    share_pct: 100.0,
                    attack_chains: 1,
                    battle_casts: 1,
                    combo_casts: 1,
                    ult_casts: 1,
                },
                OperatorContributionReport {
                    slot: 1,
                    operator_id: "op_1".into(),
                    element: Elem::Physical,
                    direct_damage: 0.0,
                    reaction_damage: 0.0,
                    true_damage: 0.0,
                    total_damage: 0.0,
                    share_pct: 0.0,
                    attack_chains: 0,
                    battle_casts: 0,
                    combo_casts: 0,
                    ult_casts: 0,
                },
                OperatorContributionReport {
                    slot: 2,
                    operator_id: "op_2".into(),
                    element: Elem::Physical,
                    direct_damage: 0.0,
                    reaction_damage: 0.0,
                    true_damage: 0.0,
                    total_damage: 0.0,
                    share_pct: 0.0,
                    attack_chains: 0,
                    battle_casts: 0,
                    combo_casts: 0,
                    ult_casts: 0,
                },
            ],
            resistance_curve: Vec::new(),
            mastery_by_slot: Vec::new(),
            issues: Vec::new(),
            tail_span: None,
        }
    }

    fn winning(report: TierSolutionReport) -> WinningNative {
        let obj = tier_objective_score(report.tier, ScenarioMode::Sustained, &report, true);
        WinningNative {
            preferred_count: 0,
            obj,
            valid: true,
            report,
            hyp_idx: 0,
            ctrl_slot: 0,
            inputs: Vec::new(),
        }
    }

    #[test]
    fn slot_charge_risk_factor_is_continuous_and_zero_for_limit() {
        assert_eq!(
            slot_charge_risk_factor(ChargeStatusCode::Tight, 1.40, 1.40, 0.0),
            1.0
        );
        assert_eq!(
            slot_charge_risk_factor(ChargeStatusCode::Surplus, 1.44, 1.40, 0.04),
            1.0
        );
        let std_zero = slot_charge_risk_factor(ChargeStatusCode::Tight, 1.40, 1.40, 0.04);
        let std_half = slot_charge_risk_factor(ChargeStatusCode::Tight, 1.42, 1.40, 0.04);
        let std_near = slot_charge_risk_factor(ChargeStatusCode::Tight, 1.439, 1.40, 0.04);
        assert!((std_zero - 0.97).abs() < 1e-9);
        assert!(std_zero < std_half && std_half < std_near && std_near < 1.0);
        let easy_zero = slot_charge_risk_factor(ChargeStatusCode::Tight, 1.40, 1.40, 0.09);
        assert!((easy_zero - 0.94).abs() < 1e-9);
        assert!(easy_zero < std_zero);
    }

    #[test]
    fn limit_objective_has_no_non_dps_distortions() {
        // Two support slots with 0 ult_casts + 40 button presses must not distort Limit.
        let rep = dummy_report(TierKey::Limit, 120_000.0, 50_000, 40, 2, true, Vec::new());
        let lim = tier_objective_score(TierKey::Limit, ScenarioMode::Sustained, &rep, true);
        assert!((lim - 120_000.0).abs() < 1e-6, "got {lim}");
    }

    #[test]
    fn easy_never_wins_with_lower_dps_and_more_button_presses() {
        let periodic_prog = vec![
            dummy_inst(0, SectionKind::ChargeLoop, 1),
            dummy_inst(0, SectionKind::ChargeLoop, 2),
        ];
        // Even +1 extra button press (33 vs 32) with lower DPS must adopt Standard.
        let easy = winning(dummy_report(
            TierKey::Easy,
            46_100.0,
            72_500,
            33,
            4,
            false,
            periodic_prog.clone(),
        ));
        let adapted = winning(dummy_report(
            TierKey::Easy,
            52_500.0,
            66_800,
            32,
            3,
            true,
            vec![dummy_inst(0, SectionKind::ChargeLoop, 1)],
        ));
        assert!(should_easy_adopt_standard(
            ScenarioMode::Sustained,
            &easy,
            &adapted
        ));

        // 72% loophole is gone: periodic Easy at 80% DPS must adopt Standard.
        let low_easy = winning(dummy_report(
            TierKey::Easy,
            80_000.0,
            60_000,
            24,
            2,
            false,
            periodic_prog.clone(),
        ));
        let high_std = winning(dummy_report(
            TierKey::Easy,
            100_000.0,
            60_000,
            26,
            2,
            true,
            vec![dummy_inst(0, SectionKind::ChargeLoop, 1); 18],
        ));
        assert!(should_easy_adopt_standard(
            ScenarioMode::Sustained,
            &low_easy,
            &high_std
        ));

        // Genuine simplicity win: clean compact periodic Easy at 93% DPS with 11 fewer presses stays.
        let clean_easy = winning(dummy_report(
            TierKey::Easy,
            105_000.0,
            60_000,
            32,
            2,
            false,
            vec![
                dummy_inst(0, SectionKind::ChargeLoop, 1),
                dummy_inst(1, SectionKind::ChargeLoop, 1),
                dummy_inst(2, SectionKind::ChargeLoop, 1),
                dummy_inst(0, SectionKind::ChargeLoop, 2),
                dummy_inst(1, SectionKind::ChargeLoop, 2),
                dummy_inst(2, SectionKind::ChargeLoop, 2),
            ],
        ));
        let complex_std = winning(dummy_report(
            TierKey::Easy,
            113_000.0,
            68_000,
            43,
            3,
            true,
            (0..24)
                .map(|i| dummy_inst((i % 3) as u8, SectionKind::ChargeLoop, 1))
                .collect(),
        ));
        assert!(!should_easy_adopt_standard(
            ScenarioMode::Sustained,
            &clean_easy,
            &complex_std
        ));
    }
}
