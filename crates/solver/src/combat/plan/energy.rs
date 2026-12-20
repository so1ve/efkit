use crate::combat::api::{ChargeStatusKind, ScenarioMode, SlotChargeReport};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::plan::contract::SquadContractGraph;

pub fn compute_slot_charge_reports(
    squad: &[SquadSlotStatic],
    world: &WorldState,
    graph: &SquadContractGraph,
    scenario: ScenarioMode,
) -> Vec<SlotChargeReport> {
    let mut reports = Vec::with_capacity(squad.len());

    for (idx, s) in squad.iter().enumerate() {
        let sw = &world.slots[idx];
        let actual_eff = s.panel.report.ult_charge_eff;
        let ult_cost = s.panel.report.effective_ult_cost;
        let ult_casts = sw.stats.ult_casts.min(255) as u8;

        if scenario == ScenarioMode::HotBurst && ult_casts <= 1 {
            reports.push(SlotChargeReport {
                slot: s.slot,
                operator_id: s.operator_id.clone(),
                operator_name: s.operator_name.clone(),
                status: ChargeStatusKind::Surplus,
                label: "满能起手无需充能".to_string(),
                actual_eff,
                required_eff: 1.0,
                margin_pct_points: (actual_eff - 1.0) * 100.0,
                ult_cost,
                ult_casts,
                limiting_cast_label: "热启动首轮满能".to_string(),
                base_from_battle: (sw.spend_acc.base_battle_milli as f64) / 1000.0,
                base_from_combo: (sw.spend_acc.base_combo_milli as f64) / 1000.0,
                base_from_sp_convert: (sw.spend_acc.base_sp_convert_milli as f64) / 1000.0,
                flat_energy: (sw.spend_acc.flat_milli as f64) / 1000.0,
                accepts_sp_convert: s.accepts_sp_convert,
            });
            continue;
        }

        if !sw.completed_intervals.is_empty() {
            let mut max_req_eff = 1.0_f64;
            let mut limiting = &sw.completed_intervals[0];

            for iv in &sw.completed_intervals {
                let needed_milli =
                    (iv.ult_cost_milli - iv.acc.start_milli - iv.acc.flat_milli).max(0);
                let base_milli = iv.acc.total_base_milli();
                let req = if needed_milli == 0 {
                    1.0
                } else if base_milli > 0 {
                    ((needed_milli as f64) / (base_milli as f64)).max(1.0)
                } else {
                    9.99
                };
                if req >= max_req_eff {
                    max_req_eff = req;
                    limiting = iv;
                }
            }

            let margin_pp = (actual_eff - max_req_eff) * 100.0;
            let status = if margin_pp < -0.05 {
                ChargeStatusKind::Deficit
            } else if max_req_eff > 1.0005 && margin_pp < 5.0 {
                ChargeStatusKind::Tight
            } else {
                ChargeStatusKind::Surplus
            };
            let label = match status {
                ChargeStatusKind::Surplus => format!(
                    "需求 {:.1}% (余量 +{:.1}%)",
                    max_req_eff * 100.0,
                    margin_pp.max(0.0)
                ),
                ChargeStatusKind::Tight => format!(
                    "卡线 {:.1}% (余量 +{:.1}%)",
                    max_req_eff * 100.0,
                    margin_pp.max(0.0)
                ),
                ChargeStatusKind::Deficit => {
                    format!("缺口 {:.1}% (需 {:.1}%)", -margin_pp, max_req_eff * 100.0)
                }
                ChargeStatusKind::NoTarget => "本轮不开大".to_string(),
            };

            reports.push(SlotChargeReport {
                slot: s.slot,
                operator_id: s.operator_id.clone(),
                operator_name: s.operator_name.clone(),
                status,
                label,
                actual_eff,
                required_eff: max_req_eff,
                margin_pct_points: margin_pp,
                ult_cost,
                ult_casts,
                limiting_cast_label: format!("第{}次终结技", limiting.cast_number),
                base_from_battle: (limiting.acc.base_battle_milli as f64) / 1000.0,
                base_from_combo: (limiting.acc.base_combo_milli as f64) / 1000.0,
                base_from_sp_convert: (limiting.acc.base_sp_convert_milli as f64) / 1000.0,
                flat_energy: (limiting.acc.flat_milli as f64) / 1000.0,
                accepts_sp_convert: s.accepts_sp_convert,
            });
            continue;
        }

        // No completed ultimate cast yet: only mark Deficit if this slot is a PrimaryCore PayoffAnchor
        // that failed to charge its Ultimate in Sustained mode (optional support ults omitted in 1-cycle are NoTarget).
        let is_primary_ult_carry = s.role == crate::combat::api::ResolvedRole::PrimaryCore
            && graph.has_ult_role(idx as u8)
            && scenario == ScenarioMode::Sustained;
        if is_primary_ult_carry {
            let acc = &sw.spend_acc;
            let needed_milli = (sw.ult_cost_milli - acc.start_milli - acc.flat_milli).max(0);
            let base_milli = acc.total_base_milli();
            let req = if needed_milli == 0 {
                1.0
            } else if base_milli > 0 {
                ((needed_milli as f64) / (base_milli as f64)).max(1.0)
            } else {
                9.99
            };
            let margin_pp = (actual_eff - req) * 100.0;
            let status = if margin_pp < -0.05 {
                ChargeStatusKind::Deficit
            } else {
                ChargeStatusKind::NoTarget
            };
            let label = if status == ChargeStatusKind::Deficit {
                format!("未攒满大招 (需 {:.1}%)", req * 100.0)
            } else {
                "本轴不开终结技".to_string()
            };
            reports.push(SlotChargeReport {
                slot: s.slot,
                operator_id: s.operator_id.clone(),
                operator_name: s.operator_name.clone(),
                status,
                label,
                actual_eff,
                required_eff: req,
                margin_pct_points: margin_pp,
                ult_cost,
                ult_casts: 0,
                limiting_cast_label: "首轮终结技".to_string(),
                base_from_battle: (acc.base_battle_milli as f64) / 1000.0,
                base_from_combo: (acc.base_combo_milli as f64) / 1000.0,
                base_from_sp_convert: (acc.base_sp_convert_milli as f64) / 1000.0,
                flat_energy: (acc.flat_milli as f64) / 1000.0,
                accepts_sp_convert: s.accepts_sp_convert,
            });
        } else {
            let acc = &sw.spend_acc;
            reports.push(SlotChargeReport {
                slot: s.slot,
                operator_id: s.operator_id.clone(),
                operator_name: s.operator_name.clone(),
                status: ChargeStatusKind::NoTarget,
                label: "本轴不开终结技".to_string(),
                actual_eff,
                required_eff: 1.0,
                margin_pct_points: (actual_eff - 1.0) * 100.0,
                ult_cost,
                ult_casts: 0,
                limiting_cast_label: "无终结技需求".to_string(),
                base_from_battle: (acc.base_battle_milli as f64) / 1000.0,
                base_from_combo: (acc.base_combo_milli as f64) / 1000.0,
                base_from_sp_convert: (acc.base_sp_convert_milli as f64) / 1000.0,
                flat_energy: (acc.flat_milli as f64) / 1000.0,
                accepts_sp_convert: s.accepts_sp_convert,
            });
        }
    }

    reports
}
