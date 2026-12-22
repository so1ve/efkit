use crate::combat::api::{
    ChargeStatusKind, InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode,
    SlotChargeReport,
};
use crate::combat::engine::world::{CompletedSpendInterval, SquadSlotStatic, WorldState};
use crate::combat::operators::instruction_matches_operator;

fn interval_required_eff(iv: &CompletedSpendInterval) -> f64 {
    let needed_milli = (iv.ult_cost_milli - iv.acc.start_milli - iv.acc.flat_milli).max(0);
    let base_milli = iv.acc.total_base_milli();
    if needed_milli == 0 {
        1.0
    } else if base_milli > 0 {
        ((needed_milli as f64) / (base_milli as f64)).max(1.0)
    } else {
        9.99
    }
}

pub fn compute_slot_charge_reports(
    squad: &[SquadSlotStatic],
    world: &WorldState,
    program: &[ProgramInstruction],
    scenario: ScenarioMode,
) -> Vec<SlotChargeReport> {
    let mut reports = Vec::with_capacity(squad.len());

    for (idx, s) in squad.iter().enumerate() {
        let sw = &world.active_slots()[idx];
        let actual_eff = s.panel.report.ult_charge_eff;
        let ult_cost = s.panel.report.effective_ult_cost;
        let ult_casts = sw.stats.ult_casts.min(255) as u8;
        let scheduled_ults = program
            .iter()
            .filter(|inst| {
                inst.action == InstructionActionKind::Ultimate
                    && (instruction_matches_operator(inst, s.operator_id, s.operator_name)
                        || inst.slot == s.slot)
            })
            .count();

        let total_intervals = sw.completed_intervals.len() + sw.blocked_ult_intervals.len();

        if scenario == ScenarioMode::HotBurst
            && scheduled_ults <= 1
            && total_intervals <= 1
            && sw.blocked_ult_intervals.is_empty()
        {
            reports.push(SlotChargeReport {
                slot: s.slot,
                operator_id: s.operator_id.to_string(),
                operator_name: s.operator_name.to_string(),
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

        if total_intervals > 0 {
            let mut max_req_eff = 1.0_f64;
            let mut limiting: Option<&CompletedSpendInterval> = None;

            for iv in sw
                .completed_intervals
                .iter()
                .chain(sw.blocked_ult_intervals.iter())
            {
                let req = interval_required_eff(iv);
                if limiting.is_none() || req >= max_req_eff {
                    max_req_eff = req;
                    limiting = Some(iv);
                }
            }
            let limiting = limiting.expect("total_intervals > 0");
            let had_blocked_ult = !sw.blocked_ult_intervals.is_empty();
            let margin_pp = (actual_eff - max_req_eff) * 100.0;
            let status = if had_blocked_ult || margin_pp < -0.05 {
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
                ChargeStatusKind::Deficit => format!(
                    "缺口 {:.1}% (需 {:.1}%)",
                    (-margin_pp).max(0.1),
                    max_req_eff * 100.0
                ),
                ChargeStatusKind::NoTarget => "本轮不开大".to_string(),
            };

            reports.push(SlotChargeReport {
                slot: s.slot,
                operator_id: s.operator_id.to_string(),
                operator_name: s.operator_name.to_string(),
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

        let needs_ult = scheduled_ults > 0
            || (s.role == ResolvedRole::PrimaryCore && scenario == ScenarioMode::Sustained);
        if needs_ult {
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
            let status = if scheduled_ults > 0 || margin_pp < -0.05 {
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
                operator_id: s.operator_id.to_string(),
                operator_name: s.operator_name.to_string(),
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
                operator_id: s.operator_id.to_string(),
                operator_name: s.operator_name.to_string(),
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
