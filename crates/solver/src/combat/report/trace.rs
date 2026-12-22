use crate::combat::api::{
    ChargeStatusKind, CueInstructionReport, CueSectionReport, ElemResMap, MultiLaneReport,
    OperatorContributionReport, ProgramInstruction, ResistanceTierEvalReport, ScenarioMode,
    SectionKind, SlotGearChoice, SlotLoadoutInput, SlotRoleReport, TargetInput, TierKey,
    TierSolutionReport,
};
use crate::combat::build::panel::populate_panel_gear_contributions;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::observers::{SimObservers, TraceSink};
use crate::combat::engine::scheduler::{
    SimulationResult, execute_program, execute_program_observed,
};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::report::audit::audit_coverage_and_slack;
use crate::combat::report::energy::compute_slot_charge_reports;
use crate::combat::report::mastery::{MasteryPriorityCtx, compute_squad_mastery_priorities};

pub fn build_cue_sections(
    program: &[ProgramInstruction],
    cues: &[CueInstructionReport],
) -> (Vec<CueSectionReport>, u8, bool) {
    if program.is_empty() || cues.is_empty() {
        return (Vec::new(), 0, false);
    }

    let mut sections = Vec::new();
    let mut idx = 0usize;
    let mut max_charge_repeats = 0u8;
    let mut any_tail_var = false;

    while idx < program.len() {
        let kind = program[idx].section;
        if matches!(kind, SectionKind::ChargeLoop | SectionKind::ChargeTail) {
            // Group contiguous ChargeLoop + ChargeTail instructions into one collapsible `充能循环 ×N` section!
            let start_i = idx;
            while idx < program.len()
                && matches!(
                    program[idx].section,
                    SectionKind::ChargeLoop | SectionKind::ChargeTail
                )
            {
                idx += 1;
            }
            let end_i = idx;

            let mut rounds_map: Vec<(u8, Vec<usize>)> = Vec::new();
            let mut has_tail = false;
            for (p_i, inst) in program.iter().enumerate().take(end_i).skip(start_i) {
                if inst.section == SectionKind::ChargeTail {
                    has_tail = true;
                }
                let r = inst.loop_round;
                if let Some(last) = rounds_map.last_mut()
                    && last.0 == r
                {
                    last.1.push(p_i);
                } else {
                    rounds_map.push((r, vec![p_i]));
                }
            }

            let repeat_count = (rounds_map.len() as u8).max(1);
            max_charge_repeats = max_charge_repeats.max(repeat_count);
            let rounds_identical = rounds_map.windows(2).all(|w| {
                w[0].1.len() == w[1].1.len()
                    && w[0].1.iter().zip(w[1].1.iter()).all(|(&i0, &i1)| {
                        let a = &program[i0];
                        let b = &program[i1];
                        a.slot == b.slot
                            && a.action == b.action
                            && a.form_id == b.form_id
                            && a.cue == b.cue
                            && a.cue_value == b.cue_value
                    })
            });
            let has_round_variation = repeat_count > 1 && (has_tail || !rounds_identical);
            if has_round_variation {
                any_tail_var = true;
            }

            let template_indices = rounds_map
                .first()
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let round_program_indices: Vec<Vec<usize>> =
                rounds_map.into_iter().map(|(_, v)| v).collect();

            let start_el = cues[start_i].press_elapsed_ms;
            let end_el = cues[end_i - 1].release_elapsed_ms;
            let start_cb = cues[start_i].press_combat_ms;
            let end_cb = cues[end_i - 1].release_combat_ms;
            let total_damage: f64 = cues[start_i..end_i].iter().map(|c| c.total_damage).sum();

            let title = if repeat_count <= 1 {
                "充能铺垫".to_string()
            } else if has_round_variation {
                format!("充能铺垫 ({repeat_count}轮)")
            } else {
                format!("充能循环 x{repeat_count}")
            };

            sections.push(CueSectionReport {
                key: format!("sec_charge_{}", sections.len()),
                kind: SectionKind::ChargeLoop,
                title,
                repeat_count,
                has_tail_variation: has_round_variation,
                start_elapsed_ms: start_el,
                end_elapsed_ms: end_el,
                start_combat_ms: start_cb,
                end_combat_ms: end_cb,
                total_damage,
                template_program_indices: template_indices,
                round_program_indices,
            });
        } else {
            let start_i = idx;
            while idx < program.len() && program[idx].section == kind {
                idx += 1;
            }
            let end_i = idx;
            let indices: Vec<usize> = (start_i..end_i).collect();
            let start_el = cues[start_i].press_elapsed_ms;
            let end_el = cues[end_i - 1].release_elapsed_ms;
            let start_cb = cues[start_i].press_combat_ms;
            let end_cb = cues[end_i - 1].release_combat_ms;
            let total_damage: f64 = cues[start_i..end_i].iter().map(|c| c.total_damage).sum();

            sections.push(CueSectionReport {
                key: format!("sec_{:?}_{}", kind, sections.len()),
                kind,
                title: kind.zh_label().to_string(),
                repeat_count: 1,
                has_tail_variation: false,
                start_elapsed_ms: start_el,
                end_elapsed_ms: end_el,
                start_combat_ms: start_cb,
                end_combat_ms: end_cb,
                total_damage,
                template_program_indices: indices.clone(),
                round_program_indices: vec![indices],
            });
        }
    }

    (sections, max_charge_repeats, any_tail_var)
}

pub struct TierReportInput<'a> {
    pub tier: TierKey,
    pub squad: &'a [SquadSlotStatic],
    pub incumbent_inputs: &'a [SlotLoadoutInput],
    pub chosen_inputs: &'a [SlotLoadoutInput],
    pub role_reports: &'a [SlotRoleReport],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_combat_ms: Option<u64>,
    pub controller_slot: u8,
    pub program: Vec<ProgramInstruction>,
    pub evaluate_res_curve: bool,
    pub require_primary_ult_closure: bool,
}

pub fn build_tier_solution_report(input: TierReportInput<'_>) -> TierSolutionReport {
    let TierReportInput {
        tier,
        squad,
        incumbent_inputs,
        chosen_inputs,
        role_reports,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        program,
        evaluate_res_curve,
        require_primary_ult_closure,
    } = input;
    let mut trace = TraceSink::with_program_len(program.len());
    let sim: SimulationResult = execute_program_observed(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        &program,
        &mut SimObservers::with_trace(&mut trace),
    );

    let charge_by_slot = compute_slot_charge_reports(squad, &sim.world, &program, scenario);
    let mastery_by_slot = if evaluate_res_curve {
        compute_squad_mastery_priorities(&MasteryPriorityCtx {
            squad,
            chosen_inputs,
            base_sim: &sim,
            target,
            scenario,
            horizon_combat_ms,
            controller_slot,
            program: &program,
        })
    } else {
        Vec::new()
    };

    let mut cues = Vec::with_capacity(program.len());
    let mut cum_dmg = 0.0_f64;

    for (idx, (inst, rec)) in program.iter().zip(trace.cue_records.iter()).enumerate() {
        let bucket = trace.step_buckets.get(idx).cloned().unwrap_or_default();
        let step_total = bucket.direct + bucket.reaction + bucket.follow_up;
        cum_dmg += step_total;

        cues.push(CueInstructionReport {
            program_index: idx,
            press_number: rec.press_number,
            slot: rec.resolved_slot,
            operator_id: rec.operator_id.clone(),
            operator_name: rec.operator_name.clone(),
            action: inst.action,
            form_id: rec.form_id.clone(),
            action_label: rec.action_label.clone(),
            short_label: rec.short_label.clone(),
            icon_kind: rec.icon_kind.clone(),
            cue_badge: rec.cue_badge.clone(),
            visual_tag: rec.visual_tag.clone(),
            elem_hint: rec.elem_hint,
            section: inst.section,
            loop_round: inst.loop_round,
            is_off_field: rec.is_off_field,
            is_tail_adjustment: inst.section == SectionKind::ChargeTail,
            press_elapsed_ms: rec.press_elapsed_ms,
            release_elapsed_ms: rec.release_elapsed_ms,
            press_combat_ms: rec.press_combat_ms,
            release_combat_ms: rec.release_combat_ms,
            cinematic_ms: rec.cinematic_ms,
            sp_before: rec.sp_before,
            sp_after: rec.sp_after,
            sp_cost: rec.sp_cost,
            sp_delta_note: rec.sp_delta_note.clone(),
            ult_pct_after: rec.ult_pct_after,
            direct_damage: bucket.direct,
            reaction_damage: bucket.reaction,
            follow_up_damage: bucket.follow_up,
            follow_up_operator: bucket.follow_up_operator,
            total_damage: step_total,
            cumulative_damage: cum_dmg,
            slack_ms: 0,
            enemy_badges: rec.enemy_badges.clone(),
            covered_buffs: rec.covered_buffs.clone(),
            blocked_reason: rec.blocked_reason.clone(),
            coverage_warning: None,
            primary_breakdown: bucket.primary_breakdown,
            reaction_breakdown: bucket.reaction_breakdown,
        });
    }

    let mut hits = trace.hits;
    let buff_spans = trace.buff_spans;
    let sp_overflow = (sim.world.sp_overflow_total_milli as f64) / 1000.0;
    let (tightest_slack_ms, issues) = audit_coverage_and_slack(
        tier,
        &mut cues,
        &mut hits,
        &trace.controller_chains,
        &buff_spans,
        &charge_by_slot,
        sp_overflow,
    );

    let (sections, charge_repeat_count, has_tail_variation) = build_cue_sections(&program, &cues);

    let elapsed_ms = sim.world.clock.elapsed_ms.max(500);
    let combat_ms = sim.world.clock.combat_ms.max(500);
    let total_damage = sim.world.total_damage;
    let burst_damage = if sim.world.burst_damage > 0.0 {
        sim.world.burst_damage
    } else {
        total_damage
    };
    let elapsed_dps = total_damage / ((elapsed_ms as f64) / 1000.0);
    let combat_dps = total_damage / ((combat_ms as f64) / 1000.0);

    let burst_sum_ms: u64 = sections
        .iter()
        .filter(|s| s.kind == SectionKind::BurstPayoff)
        .map(|s| s.end_elapsed_ms.saturating_sub(s.start_elapsed_ms))
        .sum();
    let burst_elapsed_ms = if burst_sum_ms > 0 {
        burst_sum_ms.max(1000)
    } else {
        elapsed_ms
    };
    let burst_elapsed_dps = burst_damage / ((burst_elapsed_ms as f64) / 1000.0);

    let enemy_hp = CATALOG.enemy_hp(&target.enemy_id, target.level);
    let hp_cut_pct = if enemy_hp > 0.0 {
        (total_damage / enemy_hp) * 100.0
    } else {
        0.0
    };

    let mut by_operator = Vec::with_capacity(squad.len());
    for (i, s) in squad.iter().enumerate() {
        let st = &sim.world.active_slots()[i].stats;
        let op_tot = st.direct_damage + st.reaction_damage + st.true_damage;
        let share = if total_damage > 1e-6 {
            (op_tot / total_damage) * 100.0
        } else {
            0.0
        };
        by_operator.push(OperatorContributionReport {
            slot: s.slot,
            operator_id: s.operator_id.to_string(),
            operator_name: s.operator_name.to_string(),
            element: s.panel.report.element,
            direct_damage: st.direct_damage,
            reaction_damage: st.reaction_damage,
            true_damage: st.true_damage,
            total_damage: op_tot,
            share_pct: share,
            attack_chains: st.attack_chains,
            battle_casts: st.battle_casts,
            combo_casts: st.combo_casts,
            ult_casts: st.ult_casts,
        });
    }

    let mut squad_loadout = Vec::with_capacity(squad.len());
    let mut panels = Vec::with_capacity(squad.len());
    for s in squad {
        let slot_idx = s.slot as usize;
        let inc = &incumbent_inputs[slot_idx];
        let cur = &chosen_inputs[slot_idx];
        squad_loadout.push(SlotGearChoice {
            slot: s.slot,
            operator_id: s.operator_id.to_string(),
            operator_name: s.operator_name.to_string(),
            weapon_id: cur.weapon_id.clone(),
            equip_ids: cur.equip_ids.clone(),
            changed_weapon: cur.weapon_id != inc.weapon_id,
            changed_equips: cur.equip_ids != inc.equip_ids,
        });
        let mut rep = s.panel.report.clone();
        if evaluate_res_curve {
            populate_panel_gear_contributions(cur, s.panel.op_idx, &mut rep);
        }
        panels.push(rep);
    }

    let resistance_curve = if evaluate_res_curve {
        [
            ("弱点", -20.0),
            ("D级", 0.0),
            ("C级", 20.0),
            ("B级", 35.0),
            ("A级", 50.0),
            ("S级", 70.0),
        ]
        .into_iter()
        .map(|(grade, rv)| {
            let mut t_mod = target.clone();
            t_mod.res = ElemResMap::from_array([rv; 5]);
            let r_sim = execute_program(
                squad,
                &t_mod,
                scenario,
                horizon_combat_ms,
                controller_slot,
                &program,
            );
            let r_el = (r_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
            let r_cb = (r_sim.world.clock.combat_ms.max(500) as f64) / 1000.0;
            ResistanceTierEvalReport {
                grade: grade.to_string(),
                res_value: rv,
                total_damage: r_sim.world.total_damage,
                elapsed_dps: r_sim.world.total_damage / r_el,
                combat_dps: r_sim.world.total_damage / r_cb,
            }
        })
        .collect()
    } else {
        Vec::new()
    };

    let any_deficit = charge_by_slot
        .iter()
        .any(|c| c.status == ChargeStatusKind::Deficit);
    let has_any_primary = squad
        .iter()
        .any(|s| s.role == crate::combat::api::ResolvedRole::PrimaryCore);
    let primary_missing_ult = require_primary_ult_closure
        && scenario == ScenarioMode::Sustained
        && has_any_primary
        && !squad.iter().enumerate().any(|(i, s)| {
            s.role == crate::combat::api::ResolvedRole::PrimaryCore
                && sim.world.active_slots()[i].stats.ult_casts > 0
        });
    let feasible = !sim.any_blocked && !any_deficit && !primary_missing_ult;
    let infeasible_reason = if sim.any_blocked {
        cues.iter().find_map(|c| c.blocked_reason.clone())
    } else if any_deficit {
        charge_by_slot
            .iter()
            .find(|c| c.status == ChargeStatusKind::Deficit)
            .map(|c| format!("{} {}", c.operator_name, c.label))
    } else if primary_missing_ult {
        Some("核心主C未能攒满终结技能量完成爆发".to_string())
    } else {
        None
    };

    let cin_total_sec = ((elapsed_ms.saturating_sub(combat_ms)) as f64) / 1000.0;
    let cycle_badge = match scenario {
        ScenarioMode::HotBurst => format!("满能爆发 {:.1}s", elapsed_ms as f64 / 1000.0),
        ScenarioMode::Timed => format!("限时 {:.0}s 挑战", combat_ms as f64 / 1000.0),
        ScenarioMode::Sustained => {
            if charge_repeat_count > 1 {
                format!(
                    "{}轮充能+爆发 ({:.1}s)",
                    charge_repeat_count,
                    elapsed_ms as f64 / 1000.0
                )
            } else {
                format!("常态完整循环 ({:.1}s)", elapsed_ms as f64 / 1000.0)
            }
        }
    };
    let timing_note = format!(
        "实机总长 {:.1}s (停表计时 {:.1}s + 大招动画 {:.1}s)",
        elapsed_ms as f64 / 1000.0,
        combat_ms as f64 / 1000.0,
        cin_total_sec
    );

    let (ctrl_fslot, ctrl_id, ctrl_name) = squad
        .get(controller_slot as usize)
        .map(|s| {
            (
                s.slot,
                s.operator_id.to_string(),
                s.operator_name.to_string(),
            )
        })
        .unwrap_or((0, String::new(), String::new()));

    TierSolutionReport {
        tier,
        tier_label: tier.zh_label().to_string(),
        feasible,
        infeasible_reason,
        cycle_badge,
        timing_note,
        main_control_slot: ctrl_fslot,
        main_control_operator_id: ctrl_id,
        main_control_operator: ctrl_name,
        resolved_roles: role_reports.to_vec(),
        squad_loadout,
        panels,
        charge_by_slot,
        elapsed_ms,
        combat_ms,
        total_damage,
        burst_damage,
        elapsed_dps,
        combat_dps,
        burst_elapsed_dps,
        enemy_hp,
        hp_cut_pct,
        sp_consumed_total: (sim.world.sp_consumed_total_milli as f64) / 1000.0,
        sp_recovered_total: (sim.world.sp_recovered_total_milli as f64) / 1000.0,
        sp_overflow_total: sp_overflow,
        button_press_count: sim.button_press_count,
        charge_repeat_count,
        has_tail_variation,
        tightest_slack_ms,
        program,
        sections,
        cues,
        multi_lane: MultiLaneReport {
            total_elapsed_ms: elapsed_ms,
            total_combat_ms: combat_ms,
            controller_chains: trace.controller_chains,
            actor_spans: trace.actor_spans,
            cinematic_spans: trace.cinematic_spans,
            hits,
            buff_spans,
            hud_keyframes: trace.hud_keyframes,
        },
        by_operator,
        resistance_curve,
        mastery_by_slot,
        issues,
    }
}
