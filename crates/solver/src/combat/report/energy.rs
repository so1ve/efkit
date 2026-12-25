use crate::combat::api::{
    ChargeStatusCode, InstructionActionKind, LimitingCastKind, ProgramInstruction, ResolvedRole,
    ScenarioMode, SlotChargeReport,
};
use crate::combat::engine::world::{
    CompletedSpendInterval, SlotWorldState, SpendIntervalAcc, SquadSlotStatic, WorldState,
};
use crate::combat::operators::resolve_instruction_slot;

/// Baseline charge needs no extra gear. A tier's reserve is a scoring
/// target above baseline, separate from whether the cast can execute.
pub fn charge_target(required: f64, cushion: f64) -> f64 {
    if required > 1.0005 {
        required + cushion
    } else {
        1.0
    }
}

pub fn reserve_factor(charges: &[SlotChargeReport], cushion: f64) -> f64 {
    tight_charge_factor(
        charges
            .iter()
            .filter(|cr| cr.status == ChargeStatusCode::Tight)
            .count() as u8,
        cushion,
    )
}

pub fn tight_charge_factor(count: u8, cushion: f64) -> f64 {
    let penalty = if cushion > 0.04 { 0.88_f64 } else { 0.94_f64 };
    penalty.powi(i32::from(count))
}
fn required_eff(cost: i64, acc: &SpendIntervalAcc) -> Option<f64> {
    let needed = cost - i64::from(acc.start_milli) - i64::from(acc.flat_milli);
    let base = acc.total_base_milli();
    if needed <= 0 {
        Some(1.0)
    } else {
        (base > 0).then(|| (needed as f64 / base as f64).max(1.0))
    }
}

fn limiting_completed_interval(
    sw: &SlotWorldState,
) -> Option<(&CompletedSpendInterval, Option<f64>)> {
    sw.ult_intervals
        .iter()
        .map(|iv| (iv, required_eff(iv.ult_cost_milli, &iv.acc)))
        .max_by(|a, b| {
            a.1.unwrap_or(f64::INFINITY)
                .total_cmp(&b.1.unwrap_or(f64::INFINITY))
        })
}

pub(super) fn tactical_dependent_interval(
    sw: &SlotWorldState,
    limiting_cast: LimitingCastKind,
    actual_eff: f64,
) -> Option<(LimitingCastKind, u8, Option<f64>)> {
    let check_acc = |cost: i64, acc: &SpendIntervalAcc, cast: LimitingCastKind| {
        if acc.tactical_item_milli <= 0 {
            return None;
        }
        let req = required_eff(
            cost,
            &SpendIntervalAcc {
                flat_milli: acc.flat_milli - acc.tactical_item_milli,
                ..*acc
            },
        );
        req.is_none_or(|eff| eff > actual_eff + 1e-6)
            .then_some((cast, acc.tactical_item_uses, req))
    };

    match limiting_cast {
        LimitingCastKind::NthCast { .. } => sw
            .ult_intervals
            .iter()
            .filter(|iv| !iv.blocked)
            .filter_map(|iv| {
                check_acc(
                    iv.ult_cost_milli,
                    &iv.acc,
                    LimitingCastKind::NthCast {
                        cast_number: iv.cast_number,
                    },
                )
            })
            .max_by(|a, b| {
                a.2.unwrap_or(f64::INFINITY)
                    .total_cmp(&b.2.unwrap_or(f64::INFINITY))
            }),
        LimitingCastKind::FirstCycle => check_acc(
            sw.ult_cost_milli,
            &sw.spend_acc,
            LimitingCastKind::FirstCycle,
        ),
        _ => None,
    }
}

pub fn program_charge_reports(
    squad: &[SquadSlotStatic],
    world: &WorldState,
    program: &[ProgramInstruction],
    scenario: ScenarioMode,
    cushion: f64,
    require_primary_ult_closure: bool,
) -> Vec<SlotChargeReport> {
    program_charge_intervals(
        squad,
        world,
        program,
        scenario,
        cushion,
        require_primary_ult_closure,
    )
    .map(|(s, sw, charge)| {
        let acc = charge.acc;
        SlotChargeReport {
            slot: s.slot,
            operator_id: s.operator_id.to_string(),
            status: charge.status,
            actual_eff: charge.actual_eff,
            required_eff: charge.required_eff,
            margin_pct_points: charge.margin_pct_points,
            ult_cost: s.panel.report.effective_ult_cost,
            ult_casts: sw.stats.ult_casts.min(255) as u8,
            limiting_cast: charge.limiting_cast,
            base_from_battle: (acc.base_battle_milli + acc.base_talent_milli) as f64 / 1000.0,
            base_from_combo: acc.base_combo_milli as f64 / 1000.0,
            base_from_sp_convert: acc.base_sp_convert_milli as f64 / 1000.0,
            flat_energy: acc.flat_milli as f64 / 1000.0,
            tactical_item_energy: acc.tactical_item_milli as f64 / 1000.0,
            tactical_item_uses: acc.tactical_item_uses,
            accepts_sp_convert: s.accepts_sp_convert,
        }
    })
    .collect()
}

pub struct ChargeInterval<'a> {
    pub status: ChargeStatusCode,
    pub actual_eff: f64,
    pub required_eff: f64,
    margin_pct_points: f64,
    limiting_cast: LimitingCastKind,
    acc: &'a SpendIntervalAcc,
}

pub fn program_charge_intervals<'a>(
    squad: &'a [SquadSlotStatic],
    world: &'a WorldState,
    program: &[ProgramInstruction],
    scenario: ScenarioMode,
    cushion: f64,
    require_primary_ult_closure: bool,
) -> impl Iterator<Item = (&'a SquadSlotStatic, &'a SlotWorldState, ChargeInterval<'a>)> + use<'a> {
    let needs_primary = require_primary_ult_closure
        && scenario == ScenarioMode::Sustained
        && !squad
            .iter()
            .zip(world.active_slots())
            .any(|(s, sw)| s.role == ResolvedRole::PrimaryCore && sw.stats.ult_casts > 0);
    let mut scheduled = [0usize; 4];
    for inst in program
        .iter()
        .filter(|i| i.action == InstructionActionKind::Ultimate)
    {
        if let Some(idx) = resolve_instruction_slot(
            squad,
            inst.slot,
            &inst.operator_id,
            |s| s.slot,
            |s| s.operator_id,
        ) {
            scheduled[idx] += 1;
        }
    }

    squad
        .iter()
        .zip(world.active_slots())
        .zip(scheduled)
        .map(move |((s, sw), scheduled_ults)| {
            let actual_eff = s.panel.report.ult_charge_eff;
            let blocked = sw.ult_intervals.iter().any(|iv| iv.blocked);
            let hot_start = scenario == ScenarioMode::HotBurst
                && scheduled_ults <= 1
                && sw.ult_intervals.len() <= 1
                && !blocked;
            let (acc, limiting_cast, required) = if hot_start {
                (&sw.spend_acc, LimitingCastKind::HotStartFirst, Some(1.0))
            } else if let Some((iv, req)) = limiting_completed_interval(sw) {
                (
                    &iv.acc,
                    LimitingCastKind::NthCast {
                        cast_number: iv.cast_number,
                    },
                    req,
                )
            } else if scheduled_ults > 0 || (needs_primary && s.role == ResolvedRole::PrimaryCore) {
                (
                    &sw.spend_acc,
                    LimitingCastKind::FirstCycle,
                    required_eff(sw.ult_cost_milli, &sw.spend_acc),
                )
            } else {
                (&sw.spend_acc, LimitingCastKind::None, Some(1.0))
            };

            let margin = required.map(|r| (actual_eff - r) * 100.0);
            let status = match (limiting_cast, required) {
                (_, None) => ChargeStatusCode::Unreachable,
                (LimitingCastKind::HotStartFirst, _) => ChargeStatusCode::HotStartFull,
                (LimitingCastKind::None, _) => ChargeStatusCode::NoTarget,
                _ if blocked
                    || scheduled_ults > sw.stats.ult_casts as usize
                    || margin.is_some_and(|m| m < -0.05) =>
                {
                    ChargeStatusCode::Deficit
                }
                (LimitingCastKind::FirstCycle, _) => ChargeStatusCode::NoTarget,
                (_, Some(req))
                    if cushion > 0.0
                        && req > 1.0005
                        && actual_eff + 1e-4 < charge_target(req, cushion) =>
                {
                    ChargeStatusCode::Tight
                }
                _ => ChargeStatusCode::Surplus,
            };
            (
                s,
                sw,
                ChargeInterval {
                    status,
                    actual_eff,
                    required_eff: required.unwrap_or_default(),
                    margin_pct_points: margin.unwrap_or_default(),
                    limiting_cast,
                    acc,
                },
            )
        })
}
