pub mod beam;
pub mod contract;
pub mod solve;

use crate::combat::api::{ScenarioMode, TierSolutionReport};
use crate::combat::engine::world::SquadSlotStatic;

#[inline]
pub(crate) fn slot_can_accelerate_mid_charge(slot: &SquadSlotStatic) -> bool {
    slot.ult_charge_profile.can_accelerate_mid_charge()
}

#[inline]
pub(crate) fn slot_dual_purpose_lead_in_ms(slot: &SquadSlotStatic) -> Option<u32> {
    slot.ult_charge_profile.dual_purpose_lead_in_window_ms()
}

/// Default combat-time window (seconds) for `ScenarioMode::HotBurst` when callers omit
/// or pass `0.0` for `timed_seconds`.
pub const DEFAULT_HOT_BURST_SECONDS: f64 = 20.0;

#[inline]
pub fn scenario_horizon_ms(scenario: ScenarioMode, timed_seconds: f64) -> Option<u64> {
    match scenario {
        ScenarioMode::Timed => Some((timed_seconds.max(3.0) * 1000.0).round() as u64),
        ScenarioMode::HotBurst => {
            let sec = if timed_seconds > 0.0 {
                timed_seconds
            } else {
                DEFAULT_HOT_BURST_SECONDS
            };
            Some((sec.max(3.0) * 1000.0).round() as u64)
        }
        ScenarioMode::Sustained => None,
    }
}

#[inline]
pub fn scenario_primary_metric(scenario: ScenarioMode, total_damage: f64, elapsed_ms: u64) -> f64 {
    match scenario {
        ScenarioMode::Timed | ScenarioMode::HotBurst => total_damage,
        ScenarioMode::Sustained => {
            let sec = (elapsed_ms.max(500) as f64) / 1000.0;
            total_damage / sec
        }
    }
}

#[inline]
pub fn report_primary_metric(scenario: ScenarioMode, report: &TierSolutionReport) -> f64 {
    scenario_primary_metric(scenario, report.total_damage, report.elapsed_ms)
}
