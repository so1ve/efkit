use crate::combat::api::{
    ChargeStatusCode, CueInstructionReport, CueRoundReport, CueSectionReport, CycleSummaryKind,
    ElemResMap, InfeasibleReason, MultiLaneReport, OperatorContributionReport, ProgramInstruction,
    ResistanceGrade, ResistanceTierEvalReport, ScenarioMode, SectionKind, SlotGearChoice,
    SlotLoadoutInput, SlotRoleReport, TargetInput, TierKey, TierSolutionReport,
};
use crate::combat::build::panel::populate_panel_gear_contributions;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::observers::{SimObservers, TraceSink};
use crate::combat::engine::scheduler::{
    SimulationResult, execute_program, execute_program_observed,
};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::report::audit::{audit_coverage_and_slack, audit_tactical_item_charges};
use crate::combat::report::energy::program_charge_reports;
use crate::combat::report::mastery::{MasteryPriorityCtx, compute_squad_mastery_priorities};

fn build_cue_sections(
    program: &[ProgramInstruction],
    cues: &[CueInstructionReport],
    hits: &[crate::combat::api::HitTickReport],
    clock: crate::combat::engine::clock::DualClock,
    total_damage: f64,
) -> (Vec<CueSectionReport>, u8, bool) {
    // Round cumulative boundaries to the spacing of the final f64 total.
    // Their differences then add exactly in any grouping, even with an opener.
    let unit = total_damage.next_up() - total_damage;
    let mut hits = hits.iter().peekable();
    let mut cumulative = 0.0;
    let mut previous = 0.0;
    let mut damage_until = |next: Option<&CueInstructionReport>| {
        while let Some(hit) =
            hits.next_if(|h| next.is_none_or(|c| h.elapsed_ms < c.press_elapsed_ms))
        {
            cumulative += hit.damage;
        }
        let boundary = (cumulative / unit).round() * unit;
        let damage = boundary - previous;
        previous = boundary;
        damage
    };
    let mut sections = Vec::new();
    let first = cues.iter().find(|c| c.blocked_reason.is_none());
    if first.is_none_or(|c| c.press_elapsed_ms > 0) {
        let end_elapsed_ms = first.map_or(clock.elapsed_ms, |c| c.press_elapsed_ms);
        let total_damage = damage_until(first);
        sections.push(CueSectionReport {
            key: "sec_opener".into(),
            kind: SectionKind::Opener,
            repeat_count: 1,
            has_tail_variation: false,
            start_elapsed_ms: 0,
            end_elapsed_ms,
            start_combat_ms: 0,
            end_combat_ms: first.map_or(clock.combat_ms, |c| c.press_combat_ms),
            total_damage,
            template_program_indices: Vec::new(),
            round_program_indices: vec![Vec::new()],
            rounds: vec![CueRoundReport {
                round_index: 0,
                start_elapsed_ms: 0,
                end_elapsed_ms,
                total_damage,
                program_indices: Vec::new(),
            }],
        });
    }
    let mut idx = 0usize;
    let mut max_charge_repeats = 0u8;
    let mut any_tail_var = false;

    while idx < program.len() {
        let kind = program[idx].section;
        let start_i = idx;
        let (
            key,
            kind,
            repeat_count,
            has_tail_variation,
            template_program_indices,
            round_program_indices,
        ) = if matches!(kind, SectionKind::ChargeLoop | SectionKind::ChargeTail) {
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
                            && a.hold_kind == b.hold_kind
                            && a.hold_ms == b.hold_ms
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

            (
                format!("sec_charge_{}", sections.len()),
                SectionKind::ChargeLoop,
                repeat_count,
                has_round_variation,
                template_indices,
                round_program_indices,
            )
        } else {
            while idx < program.len() && program[idx].section == kind {
                idx += 1;
            }
            let end_i = idx;
            let indices: Vec<usize> = (start_i..end_i).collect();

            (
                format!("sec_{:?}_{}", kind, sections.len()),
                kind,
                1,
                false,
                indices.clone(),
                vec![indices],
            )
        };
        // A section starts at its first successful press. The final section
        // includes the full tail, including hits exactly at simulation end.
        let next = cues[idx..].iter().find(|c| c.blocked_reason.is_none());
        let end_elapsed_ms = next.map_or(clock.elapsed_ms, |c| c.press_elapsed_ms);
        let end_combat_ms = next.map_or(clock.combat_ms, |c| c.press_combat_ms);
        let start = cues[start_i..idx]
            .iter()
            .find(|c| c.blocked_reason.is_none());
        let start_elapsed_ms = start.map_or(end_elapsed_ms, |c| c.press_elapsed_ms);
        let start_combat_ms = start.map_or(end_combat_ms, |c| c.press_combat_ms);
        let rounds: Vec<_> = round_program_indices
            .iter()
            .enumerate()
            .map(|(round_index, indices)| {
                let first = indices
                    .iter()
                    .map(|&i| &cues[i])
                    .find(|c| c.blocked_reason.is_none());
                let after = indices.last().unwrap() + 1;
                let next = cues[after..].iter().find(|c| c.blocked_reason.is_none());
                let end_elapsed_ms = next.map_or(clock.elapsed_ms, |c| c.press_elapsed_ms);
                CueRoundReport {
                    round_index,
                    start_elapsed_ms: first.map_or(end_elapsed_ms, |c| c.press_elapsed_ms),
                    end_elapsed_ms,
                    total_damage: first.map_or(0.0, |_| damage_until(next)),
                    program_indices: indices.clone(),
                }
            })
            .collect();
        sections.push(CueSectionReport {
            key,
            kind,
            repeat_count,
            has_tail_variation,
            start_elapsed_ms,
            end_elapsed_ms,
            start_combat_ms,
            end_combat_ms,
            total_damage: rounds.iter().map(|r| r.total_damage).sum(),
            rounds,
            template_program_indices,
            round_program_indices,
        });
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
    pub include_details: bool,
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
        include_details,
        require_primary_ult_closure,
    } = input;
    let mut trace = TraceSink::with_program_len(program.len());
    trace.audit_only = !include_details;
    let sim: SimulationResult = execute_program_observed(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        &program,
        &mut SimObservers::with_trace(&mut trace),
    );

    let charge_by_slot = program_charge_reports(
        squad,
        &sim.world,
        &program,
        scenario,
        tier.charge_cushion(),
        require_primary_ult_closure,
    );
    let mastery_by_slot = if include_details {
        compute_squad_mastery_priorities(&MasteryPriorityCtx {
            squad,
            chosen_inputs,
            base_sim: &sim,
            require_primary_ult_closure,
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
            action: inst.action,
            form_id: rec.form_id.clone(),
            action_key: rec.action_key.clone(),
            variant_key: rec.variant_key.clone(),
            icon_kind: rec.icon_kind.clone(),
            cue_hint_key: rec.cue_hint_key.clone(),
            cue_hint_sec: rec.cue_hint_sec,
            visual_tag: rec.visual_tag.clone(),
            elem_hint: rec.elem_hint,
            section: inst.section,
            loop_round: inst.loop_round,
            is_off_field: rec.is_off_field,
            combo_source_slot: rec.combo_source_slot,
            is_tail_adjustment: inst.section == SectionKind::ChargeTail,
            press_elapsed_ms: rec.press_elapsed_ms,
            release_elapsed_ms: rec.release_elapsed_ms,
            press_combat_ms: rec.press_combat_ms,
            release_combat_ms: rec.release_combat_ms,
            cinematic_ms: rec.cinematic_ms,
            sp_before: rec.sp_before,
            sp_after: rec.sp_after,
            sp_cost: rec.sp_cost,
            sp_delta: rec.sp_delta,
            ult_pct_after: rec.ult_pct_after,
            direct_damage: bucket.direct,
            reaction_damage: bucket.reaction,
            follow_up_damage: bucket.follow_up,
            follow_up_operator_id: bucket.follow_up_operator_id,
            total_damage: step_total,
            cumulative_damage: cum_dmg,
            slack_ms: None,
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
    let (tightest_slack_ms, mut issues) = audit_coverage_and_slack(
        tier,
        &mut cues,
        &mut hits,
        &trace.controller_chains,
        &buff_spans,
        &charge_by_slot,
        sp_overflow,
    );
    audit_tactical_item_charges(scenario, &sim.world, &charge_by_slot, &mut issues);

    let total_damage = sim.world.total_damage;
    let (sections, charge_repeat_count, has_tail_variation) =
        build_cue_sections(&program, &cues, &hits, sim.world.clock, total_damage);

    let elapsed_ms = sim.world.clock.elapsed_ms;
    let combat_ms = sim.world.clock.combat_ms;
    let burst_damage: f64 = sections
        .iter()
        .filter(|s| s.kind == SectionKind::BurstPayoff)
        .map(|s| s.total_damage)
        .sum();
    let elapsed_dps = total_damage / ((elapsed_ms.max(500) as f64) / 1000.0);
    let combat_dps = total_damage / ((combat_ms.max(500) as f64) / 1000.0);

    let burst_sum_ms: u64 = sections
        .iter()
        .filter(|s| s.kind == SectionKind::BurstPayoff)
        .map(|s| s.end_elapsed_ms.saturating_sub(s.start_elapsed_ms))
        .sum();
    let burst_elapsed_dps = if burst_sum_ms > 0 {
        burst_damage * 1000.0 / burst_sum_ms as f64
    } else {
        0.0
    };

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
            weapon_id: cur.weapon_id.clone(),
            equip_ids: cur.equip_ids.clone(),
            tactical_item_id: cur.tactical_item_id.clone(),
            prebattle_potion_id: cur.prebattle_potion_id.clone(),
            changed_weapon: cur.weapon_id != inc.weapon_id,
            changed_equips: cur.equip_ids != inc.equip_ids,
        });
        let mut rep = s.panel.report.clone();
        if include_details {
            populate_panel_gear_contributions(cur, s.panel.op_idx, &mut rep);
        }
        panels.push(rep);
    }

    let resistance_curve = if include_details {
        [
            (ResistanceGrade::Weakness, -20.0),
            (ResistanceGrade::D, 0.0),
            (ResistanceGrade::C, 20.0),
            (ResistanceGrade::B, 35.0),
            (ResistanceGrade::A, 50.0),
            (ResistanceGrade::S, 70.0),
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
                grade,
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

    let any_deficit = charge_by_slot.iter().any(|c| c.status.is_shortfall());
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
        cues.iter().find_map(|c| {
            c.blocked_reason
                .as_ref()
                .map(|r| InfeasibleReason::ActionBlocked {
                    operator_id: c.operator_id.clone(),
                    reason: r.clone(),
                })
        })
    } else if any_deficit {
        charge_by_slot
            .iter()
            .find(|c| c.status.is_shortfall())
            .map(|c| {
                if c.status == ChargeStatusCode::Unreachable {
                    InfeasibleReason::ChargeUnreachable {
                        operator_id: c.operator_id.clone(),
                    }
                } else {
                    InfeasibleReason::ChargeDeficit {
                        operator_id: c.operator_id.clone(),
                        required_eff: c.required_eff,
                        actual_eff: c.actual_eff,
                    }
                }
            })
    } else if primary_missing_ult {
        Some(InfeasibleReason::PrimaryMissingUlt)
    } else {
        None
    };

    let cycle_kind = match scenario {
        ScenarioMode::HotBurst => CycleSummaryKind::HotBurst,
        ScenarioMode::Timed => CycleSummaryKind::Timed,
        ScenarioMode::Sustained => {
            if charge_repeat_count > 1 {
                CycleSummaryKind::MultiChargeBurst
            } else {
                CycleSummaryKind::SustainedLoop
            }
        }
    };

    let (ctrl_fslot, ctrl_id) = squad
        .get(controller_slot as usize)
        .map(|s| (s.slot, s.operator_id.to_string()))
        .unwrap_or((0, String::new()));

    TierSolutionReport {
        tier,
        feasible,
        infeasible_reason,
        cycle_kind,
        main_control_slot: ctrl_fslot,
        main_control_operator_id: ctrl_id,
        resolved_roles: role_reports.to_vec(),
        squad_loadout,
        panels,
        charge_by_slot,
        tactical_item_events: trace.tactical_item_events,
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
        expected_extra_sp: sim.world.expected_extra_sp_milli as f64 / 1000.0,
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
