use super::projection::{ExecutedCueRecord, ProjectedTrace, StepDamageBucket, project_events};
use crate::api::{
    ChargeStatusCode, ChargeUltReport, ChargeUltRole, CueInstructionReport, CueLinkageKind,
    CueRoundReport, CueSectionReport, CueWaitKind, CueWaitReport, CycleSummaryKind,
    DefenseSupportKind, ElemResMap, HitTickReport, InfeasibleReason, InstructionActionKind,
    MultiLaneReport, OperatorContributionReport, OperatorPanelReport, PlayerOperationKind,
    ProgramInstruction, ResistanceGrade, ResistanceTierEvalReport, ScenarioMode, SectionKind,
    SlotCapabilityReport, SlotChargeReport, SlotGearChoice, SlotLoadoutInput, StanceWindowKind,
    TacticalItemTriggerReport, TailExecutionReport, TargetInput, TierKey, TierSolutionReport,
};
use crate::build::panel::populate_panel_gear_contributions;
use crate::catalog::CATALOG;
use crate::compile::MergedSlotIr;
use crate::engine::clock::DualClock;
use crate::engine::observers::EventLogSink;
use crate::engine::scheduler::{SimulationResult, execute_program, execute_program_observed};
use crate::engine::world::SquadSlotStatic;
use crate::report::audit::{audit_coverage_and_slack, audit_tactical_item_charges};
use crate::report::energy::program_charge_reports;
use crate::report::mastery::{MasteryPriorityCtx, compute_squad_mastery_priorities};
use crate::rules::{BlockId, BlockRange, EffectOp, EntitySelector, FormId, ScalarExpr};

fn build_cue_sections(
    program: &[ProgramInstruction],
    cues: &[CueInstructionReport],
    hits: &[HitTickReport],
    clock: DualClock,
    total_damage: f64,
    include_details: bool,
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
    if include_details && first.is_none_or(|c| c.press_elapsed_ms > 0) {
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
            if !include_details {
                continue;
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
        // Audit consumers need charge round membership, without slicing hit damage.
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
        let rounds: Vec<_> = if include_details {
            round_program_indices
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
                .collect()
        } else {
            Vec::new()
        };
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

fn build_wait_report(
    rec: &ExecutedCueRecord,
    squad: &[SquadSlotStatic],
    tactical_item_events: &[TacticalItemTriggerReport],
) -> Option<CueWaitReport> {
    let reason = rec.wait_reason.clone()?;
    let wait_combat_ms = rec
        .press_combat_ms
        .saturating_sub(rec.wait_started_combat_ms);
    let wait_elapsed_ms = rec
        .press_elapsed_ms
        .saturating_sub(rec.wait_started_elapsed_ms);
    if wait_combat_ms == 0 && wait_elapsed_ms == 0 {
        return None;
    }
    let reason = match reason {
        CueWaitKind::TacticalEnergy { .. } => {
            let accepts_tactical = squad
                .iter()
                .find(|s| s.slot == rec.resolved_slot)
                .is_some_and(|s| s.accepts_sp_convert);
            let landed_item_slot = accepts_tactical
                .then(|| {
                    tactical_item_events
                        .iter()
                        .rev()
                        .find(|ev| {
                            ev.land_combat_ms > rec.wait_started_combat_ms
                                && ev.land_combat_ms <= rec.press_combat_ms
                                && (ev.slot == rec.resolved_slot || ev.is_team)
                        })
                        .map(|ev| ev.slot)
                })
                .flatten();
            match landed_item_slot {
                Some(item_slot) => CueWaitKind::TacticalEnergy { item_slot },
                None => CueWaitKind::InflightEnergy,
            }
        }
        other => other,
    };
    let wc = rec.wait_chains;
    Some(CueWaitReport {
        reason,
        wait_combat_ms,
        wait_elapsed_ms,
        controller_slot: rec.wait_controller_slot,
        basic_stages: wc.basic_stages,
        final_strikes: wc.final_strikes,
        enhanced_attacks: wc.enhanced_attacks,
        aerial_attacks: wc.aerial_attacks,
        had_finisher: wc.had_finisher,
    })
}

fn build_player_ops(
    idx: usize,
    rec: &ExecutedCueRecord,
    bucket: &StepDamageBucket,
    stance_spans: &[crate::api::StanceWindowSpan],
    controller_chains: &[crate::api::ChainStageSpan],
    include_details: bool,
) -> Vec<PlayerOperationKind> {
    if !include_details || rec.blocked_reason.is_some() {
        return Vec::new();
    }
    let mut player_ops = Vec::new();
    let display = rec.display;

    if let Some(meta) = display.opens_enhanced_stance_meta {
        let (start_cb, end_cb) = stance_spans
            .iter()
            .find(|sp| {
                sp.source_program_index == Some(idx)
                    && sp.kind == StanceWindowKind::EnhancedBasicStance
            })
            .map_or((rec.press_combat_ms, rec.press_combat_ms), |sp| {
                (sp.start_combat_ms, sp.end_combat_ms)
            });
        let actual_duration_combat_ms =
            end_cb.saturating_sub(start_cb).min(u64::from(u32::MAX)) as u32;
        let mut chains_completed = 0u8;
        let mut enhanced_stages = 0u8;
        for ch in controller_chains {
            if ch.slot == rec.resolved_slot
                && ch.is_enhanced_form
                && !ch.is_aerial
                && !ch.is_finisher
                && ch.triggered_by_slot.is_none()
                && ch.damage > 0.0
                && ch.hit_combat_ms >= start_cb
                && ch.hit_combat_ms <= end_cb
            {
                enhanced_stages = enhanced_stages.saturating_add(1);
                if ch.is_final_strike {
                    chains_completed = chains_completed.saturating_add(1);
                }
            }
        }
        player_ops.push(PlayerOperationKind::EnhancedBasicStance {
            stance_key: meta.stance_key.to_string(),
            duration_combat_ms: meta.duration_combat_ms,
            actual_duration_combat_ms,
            takes_forced_control: meta.takes_forced_control,
            chains_completed,
            enhanced_stages,
            has_auto_finisher: meta.has_auto_finisher,
        });
    }
    if let Some((window_key, max_shots, _)) = display.opens_aerial_volley
        && let Some(volley) = bucket.aerial_volley
    {
        player_ops.push(PlayerOperationKind::AerialVolleyWindow {
            window_key: window_key.to_string(),
            shots_fired: volley.shots_fired,
            max_shots,
            duration_combat_ms: volley.actual_duration_combat_ms,
            ended_with_controller_heavy: volley.ended_with_controller_heavy,
        });
    }
    if let Some(duration_combat_ms) = display.channeled_duration_ms {
        player_ops.push(PlayerOperationKind::ChanneledCast {
            duration_combat_ms,
            grants_transient_link: bucket.grants_link,
        });
    }
    if let Some((window_key, required_final_strikes, window_combat_ms)) =
        display.opens_final_strike_window_meta
    {
        player_ops.push(PlayerOperationKind::FinalStrikeCounterWindow {
            window_key: window_key.into(),
            required_final_strikes,
            window_combat_ms,
        });
    }
    if rec.action == InstructionActionKind::SwitchController {
        player_ops.push(PlayerOperationKind::ManualControllerSwitch {
            from_slot: rec.controller_slot_at_press,
            to_slot: rec.resolved_slot,
        });
    }
    if let Some(footwork_ms) = rec.footwork_ms {
        player_ops.push(PlayerOperationKind::ControllerGroundPickup {
            controller_slot: rec.controller_slot_at_press,
            footwork_ms,
        });
    }
    if let Some(window_combat_ms) = bucket.defense_events.iter().find_map(|e| match e.kind {
        DefenseSupportKind::Guarded { window_combat_ms } => Some(window_combat_ms),
        _ => None,
    }) {
        player_ops.push(PlayerOperationKind::GuardCounterWindow {
            window_combat_ms,
            triggered_counter: bucket
                .defense_events
                .iter()
                .any(|ev| matches!(ev.kind, DefenseSupportKind::CounterTriggered)),
        });
    }
    if let Some((field_key, window_combat_ms)) = bucket.opened_plunge_field {
        player_ops.push(PlayerOperationKind::PlungeFieldWindow {
            field_key: field_key.into(),
            window_combat_ms,
        });
    }
    player_ops
}

fn build_cue_reports(
    program: &[ProgramInstruction],
    squad: &[SquadSlotStatic],
    trace: &mut ProjectedTrace,
    include_details: bool,
) -> Vec<CueInstructionReport> {
    let mut cues = Vec::with_capacity(program.len());
    let mut cum_dmg = 0.0_f64;
    let label = |s: &str| {
        if include_details {
            s.to_owned()
        } else {
            String::new()
        }
    };

    for (idx, (inst, rec)) in program.iter().zip(trace.cue_records.iter()).enumerate() {
        let bucket = &mut trace.step_buckets[idx];
        let step_total = bucket.direct + bucket.reaction + bucket.follow_up;
        cum_dmg += step_total;

        let wait_before = build_wait_report(rec, squad, &trace.tactical_item_events);
        let player_ops = build_player_ops(
            idx,
            rec,
            bucket,
            &trace.stance_spans,
            &trace.controller_chains,
            include_details,
        );

        cues.push(CueInstructionReport {
            program_index: idx,
            press_number: rec.press_number,
            slot: rec.resolved_slot,
            operator_id: if rec.operator_id.is_empty() {
                inst.operator_id.clone()
            } else {
                rec.operator_id.clone()
            },
            action: inst.action,
            form_id: if rec.form_id.is_empty() {
                inst.form_id.clone().unwrap_or_default()
            } else {
                rec.form_id.into()
            },
            action_key: label(rec.display.action_key),
            variant_key: rec.display.variant_key.map(label),
            icon_kind: label(rec.display.icon_kind),
            cue_hint_key: label(rec.display.cue_hint_key),
            cue_hint_sec: rec.cue_hint_sec,
            elem_hint: rec.display.elem_hint,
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
            follow_up_operator_id: bucket.follow_up_operator_id.take(),
            total_damage: step_total,
            cumulative_damage: cum_dmg,
            slack_ms: None,
            enemy_badges: rec.enemy_badges.clone(),
            covered_buffs: rec.covered_buffs.clone(),
            blocked_reason: rec.blocked_reason.clone(),
            coverage_warning: None,
            primary_breakdown: bucket.primary_breakdown.take(),
            reaction_breakdown: bucket.reaction_breakdown.take(),
            wait_before,
            linkage: rec.linkage.clone(),
            player_ops,
            hud_badges: std::mem::take(&mut bucket.hud_badges),
            defense_events: std::mem::take(&mut bucket.defense_events),
            secondary_summary: bucket.secondary_summary.take(),
            squad_health_shields: bucket.squad_health_shields,
            charge_ult: None,
            grants_link: bucket.grants_link,
            consumed_link_stacks: rec.consumed_link_stacks,
            controller_slot_at_press: rec.controller_slot_at_press,
            controller_slot_after: rec.controller_slot_after,
            active_stance_owner_slot: rec.active_stance_owner_slot,
        });
    }
    cues
}

#[derive(Clone, Copy, Default)]
struct IrUltChargeProfile {
    spawned_pickups: u8,
    has_sp_battery: bool,
    has_combo_cd_accelerator: bool,
    seeds_reaction_or_infliction: bool,
}

fn inspect_ult_range(
    ir: &MergedSlotIr,
    range: BlockRange,
    has_pickup_action: bool,
    visited: &mut [bool],
    out: &mut IrUltChargeProfile,
) {
    let const_i32 = |id| match *ir.exprs.get(id) {
        ScalarExpr::Const(v) => Some(v.round() as i32),
        _ => None,
    };
    for op in ir.effects.range_ops(range) {
        match *op {
            EffectOp::If {
                then_range,
                else_range,
                ..
            } => {
                inspect_ult_range(ir, then_range, has_pickup_action, visited, out);
                inspect_ult_range(ir, else_range, has_pickup_action, visited, out);
            }
            EffectOp::Repeat { body, .. }
            | EffectOp::FinishNamedTimer { range: body, .. }
            | EffectOp::WithPreservedCast { range: body, .. } => {
                inspect_ult_range(ir, body, has_pickup_action, visited, out);
            }
            EffectOp::ScheduleBlock { block, .. } => {
                inspect_ult_block(ir, block, has_pickup_action, visited, out);
            }
            EffectOp::RecoverSkillSp { .. }
            | EffectOp::RefundCastSp { .. }
            | EffectOp::ArmOneShotAllySpRefund { .. } => {
                out.has_sp_battery = true;
            }
            EffectOp::ReduceComboCd { target, .. } if !matches!(target, EntitySelector::Owner) => {
                out.has_combo_cd_accelerator = true;
            }
            EffectOp::ApplyArtsInfliction { .. }
            | EffectOp::TriggerForcedArtsAnomaly { .. }
            | EffectOp::ApplyPhysAnomaly { .. }
            | EffectOp::PhysicalControl { .. } => {
                out.seeds_reaction_or_infliction = true;
            }
            EffectOp::AddInt { delta, max, .. } if has_pickup_action => {
                let inc = const_i32(delta).unwrap_or(max).clamp(0, max);
                if inc > 0 {
                    out.spawned_pickups = out
                        .spawned_pickups
                        .saturating_add(inc.min(u8::MAX as i32) as u8);
                }
            }
            EffectOp::SetInt { value, .. } if has_pickup_action => {
                if let Some(v) = const_i32(value)
                    && v > 0
                {
                    out.spawned_pickups = out.spawned_pickups.max(v.min(u8::MAX as i32) as u8);
                }
            }
            _ => {}
        }
    }
}

fn inspect_ult_block(
    ir: &MergedSlotIr,
    block: BlockId,
    has_pickup_action: bool,
    visited: &mut [bool],
    out: &mut IrUltChargeProfile,
) {
    let idx = usize::from(block.0);
    if idx >= visited.len() || visited[idx] {
        return;
    }
    visited[idx] = true;
    inspect_ult_range(ir, ir.effects.blocks[idx], has_pickup_action, visited, out);
}

fn ult_charge_profile_from_ir(slot: &SquadSlotStatic) -> IrUltChargeProfile {
    let ir = &slot.program.ir;
    let has_pickup = ir.actions.iter().any(|a| a.form == FormId::PICKUP);
    let mut visited = vec![false; ir.effects.blocks.len()];
    let mut out = IrUltChargeProfile::default();
    for action in &ir.actions {
        if action.form == FormId::ULTIMATE {
            for sched in &action.timeline {
                inspect_ult_block(ir, sched.block, has_pickup, &mut visited, &mut out);
            }
        }
    }
    out
}

fn enrich_charge_ult_reports(
    squad: &[SquadSlotStatic],
    step_buckets: &[StepDamageBucket],
    cues: &mut [CueInstructionReport],
) {
    for idx in 0..cues.len() {
        if cues[idx].blocked_reason.is_some()
            || !cues[idx].is_base_ult()
            || !matches!(
                cues[idx].section,
                SectionKind::ChargeLoop | SectionKind::ChargeTail
            )
        {
            continue;
        }
        let ult_slot = cues[idx].slot;
        let prof = squad
            .iter()
            .find(|s| s.slot == ult_slot)
            .map(ult_charge_profile_from_ir);
        let max_ult_pickups = prof.map_or(0, |p| p.spawned_pickups);
        let mut ult_pickups_counted = 0u8;
        let bucket = &step_buckets[idx];
        let mut total_sp_milli = bucket.sp_recovered_milli;
        for (j, follow) in cues.iter().enumerate().skip(idx + 1) {
            if follow.slot != ult_slot || follow.blocked_reason.is_some() {
                continue;
            }
            if follow.is_base_ult() {
                break;
            }
            if follow.sp_cost != 0.0 {
                continue;
            }
            let Some(fb) = step_buckets.get(j) else {
                continue;
            };
            if follow.action == InstructionActionKind::Pickup {
                if fb.sp_recovered_milli <= 0 || ult_pickups_counted >= max_ult_pickups {
                    continue;
                }
                ult_pickups_counted = ult_pickups_counted.saturating_add(1);
                total_sp_milli += fb.sp_recovered_milli;
            } else if matches!(
                follow.linkage,
                Some(CueLinkageKind::DerivedFollowUp {
                    parent_program_index: Some(p),
                    ..
                }) if p == idx
            ) {
                total_sp_milli += fb.sp_recovered_milli;
            }
        }
        let role = if total_sp_milli > 0 {
            Some(ChargeUltRole::SpBattery)
        } else if bucket.combo_cd_reduced_ms > 0 {
            Some(ChargeUltRole::ComboCdAccelerator)
        } else if bucket.seeded_reaction {
            Some(ChargeUltRole::ReactionSeeder)
        } else if let Some(p) = prof {
            if p.has_sp_battery {
                Some(ChargeUltRole::SpBattery)
            } else if p.has_combo_cd_accelerator {
                Some(ChargeUltRole::ComboCdAccelerator)
            } else if p.seeds_reaction_or_infliction {
                Some(ChargeUltRole::ReactionSeeder)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(role) = role {
            cues[idx].charge_ult = Some(ChargeUltReport {
                role,
                sp_recovered: (total_sp_milli as f64) / 1000.0,
                sp_convert_team_energy: ((total_sp_milli.max(0) * 65) as f64) / 1_000_000.0,
                combo_cd_reduced_ms: bucket.combo_cd_reduced_ms,
            });
        }
    }
}

fn build_operator_contributions(
    squad: &[SquadSlotStatic],
    sim: &SimulationResult,
    total_damage: f64,
) -> Vec<OperatorContributionReport> {
    squad
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let st = &sim.world.active_slots()[i].stats;
            let op_tot = st.direct_damage + st.reaction_damage + st.true_damage;
            let share = if total_damage > 1e-6 {
                (op_tot / total_damage) * 100.0
            } else {
                0.0
            };
            OperatorContributionReport {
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
            }
        })
        .collect()
}

fn build_loadout_and_panels(
    squad: &[SquadSlotStatic],
    incumbent_inputs: &[SlotLoadoutInput],
    chosen_inputs: &[SlotLoadoutInput],
    include_details: bool,
) -> (Vec<SlotGearChoice>, Vec<OperatorPanelReport>) {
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
        if include_details {
            let mut rep = s.panel.report.clone();
            populate_panel_gear_contributions(cur, s.panel.op_idx, &mut rep);
            panels.push(rep);
        }
    }
    (squad_loadout, panels)
}

fn build_resistance_curve(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_combat_ms: Option<u64>,
    controller_slot: u8,
    program: &[ProgramInstruction],
) -> Vec<ResistanceTierEvalReport> {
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
            program,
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
}

fn resolve_feasibility(
    sim: &SimulationResult,
    cues: &[CueInstructionReport],
    charge_by_slot: &[SlotChargeReport],
) -> (bool, Option<InfeasibleReason>) {
    let any_deficit = charge_by_slot.iter().any(|c| c.status.is_shortfall());
    let feasible = !sim.any_blocked && !any_deficit;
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
    } else {
        None
    };
    (feasible, infeasible_reason)
}

fn build_tail_span(
    squad: &[SquadSlotStatic],
    sim: &SimulationResult,
    cues: &[CueInstructionReport],
    hits: &[HitTickReport],
    trace: &ProjectedTrace,
    horizon_combat_ms: Option<u64>,
) -> Option<TailExecutionReport> {
    let elapsed_ms = sim.world.clock.elapsed_ms;
    let combat_ms = sim.world.clock.combat_ms;
    let last_unblocked = cues.iter().rev().find(|c| c.blocked_reason.is_none());
    let (tail_start_el, tail_start_cb) =
        last_unblocked.map_or((0, 0), |c| (c.release_elapsed_ms, c.release_combat_ms));
    let (tail_end_el, tail_end_cb) = if combat_ms > tail_start_cb {
        if horizon_combat_ms.is_some() {
            let stance_end = trace
                .stance_spans
                .iter()
                .filter(|s| s.end_combat_ms > tail_start_cb)
                .map(|s| s.end_combat_ms)
                .max();
            let aerial_end = trace
                .controller_chains
                .iter()
                .filter(|c| c.is_aerial && c.hit_combat_ms > tail_start_cb)
                .map(|c| c.hit_combat_ms)
                .max();
            let ground_chain_end = trace
                .controller_chains
                .iter()
                .filter(|c| {
                    !c.is_aerial
                        && c.triggered_by_slot.is_none()
                        && c.damage > 0.0
                        && c.hit_combat_ms > tail_start_cb
                })
                .map(|c| c.hit_combat_ms)
                .max();
            let unattributed_hit_end = hits
                .iter()
                .filter(|h| {
                    h.program_index.is_none()
                        && h.combat_ms > tail_start_cb
                        && h.combat_ms <= combat_ms
                })
                .map(|h| h.combat_ms)
                .max();
            let payoff_hit_end = hits
                .iter()
                .filter(|h| {
                    h.combat_ms > tail_start_cb
                        && (h.is_fixed_true_dmg
                            || h.is_anchor_hit
                            || (h.program_index.is_some() && !h.is_reaction))
                })
                .map(|h| h.combat_ms)
                .max();
            match stance_end
                .max(aerial_end)
                .max(ground_chain_end)
                .max(unattributed_hit_end)
                .max(payoff_hit_end)
            {
                Some(cap_cb) => {
                    let end_cb = cap_cb.min(combat_ms);
                    let end_el =
                        (tail_start_el + end_cb.saturating_sub(tail_start_cb)).min(elapsed_ms);
                    (end_el, end_cb)
                }
                None => (tail_start_el, tail_start_cb),
            }
        } else {
            (elapsed_ms, combat_ms)
        }
    } else {
        (tail_start_el, tail_start_cb)
    };
    if tail_end_cb <= tail_start_cb {
        return None;
    }

    let dur_cb = tail_end_cb - tail_start_cb;
    let tail_ctrl_fslot = sim
        .world
        .formation_slot(sim.world.current_controller_slot());
    let tail_ctrl_op_id = squad
        .iter()
        .find(|s| s.slot == tail_ctrl_fslot)
        .map_or_else(String::new, |s| s.operator_id.to_string());
    let tail_stance = trace
        .stance_spans
        .iter()
        .rev()
        .find(|s| s.slot == tail_ctrl_fslot && s.end_combat_ms > tail_start_cb);
    let active_stance_key = tail_stance.map(|s| s.stance_key.clone());
    let stance_expects_finisher = tail_stance
        .and_then(|s| s.source_program_index)
        .and_then(|pidx| trace.cue_records.get(pidx))
        .is_some_and(|r| {
            r.display
                .opens_enhanced_stance_meta
                .is_some_and(|m| m.has_auto_finisher)
        });
    let mut basic_stages = 0u8;
    let mut enhanced_attacks = 0u8;
    let mut aerial_attacks = 0u8;
    let mut final_strikes = 0u8;
    for ch in &trace.controller_chains {
        if ch.slot != tail_ctrl_fslot
            || ch.hit_combat_ms <= tail_start_cb
            || ch.hit_combat_ms > tail_end_cb
        {
            continue;
        }
        if !ch.is_finisher && ch.damage > 0.0 {
            if ch.is_aerial {
                aerial_attacks = aerial_attacks.saturating_add(1);
            } else if ch.is_enhanced_form {
                enhanced_attacks = enhanced_attacks.saturating_add(1);
            } else {
                basic_stages = basic_stages.saturating_add(1);
            }
            if ch.is_final_strike {
                final_strikes = final_strikes.saturating_add(1);
            }
        }
    }
    let has_auto_finisher = stance_expects_finisher
        && hits.iter().any(|h| {
            h.combat_ms > tail_start_cb
                && h.combat_ms <= tail_end_cb
                && h.slot == tail_ctrl_fslot
                && h.is_final_strike
                && h.is_anchor_hit
        });
    if has_auto_finisher {
        final_strikes = final_strikes.saturating_add(1);
    }
    let tail_damage: f64 = hits
        .iter()
        .filter(|h| {
            h.program_index.is_none() && h.combat_ms > tail_start_cb && h.combat_ms <= tail_end_cb
        })
        .map(|h| h.damage)
        .sum();
    if basic_stages > 0
        || enhanced_attacks > 0
        || aerial_attacks > 0
        || has_auto_finisher
        || tail_damage > 0.0
    {
        Some(TailExecutionReport {
            controller_slot: tail_ctrl_fslot,
            controller_operator_id: tail_ctrl_op_id,
            active_stance_key,
            start_elapsed_ms: tail_start_el,
            end_elapsed_ms: tail_end_el,
            start_combat_ms: tail_start_cb,
            end_combat_ms: tail_end_cb,
            duration_combat_ms: dur_cb,
            basic_stages,
            enhanced_attacks,
            aerial_attacks,
            final_strikes,
            has_auto_finisher,
            tail_damage,
        })
    } else {
        None
    }
}

pub struct TierReportInput<'a> {
    pub tier: TierKey,
    pub squad: &'a [SquadSlotStatic],
    pub incumbent_inputs: &'a [SlotLoadoutInput],
    pub chosen_inputs: &'a [SlotLoadoutInput],
    pub slot_capabilities: &'a [SlotCapabilityReport],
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
        slot_capabilities,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        program,
        include_details,
        require_primary_ult_closure,
    } = input;
    let mut log = EventLogSink::new(include_details);
    let sim: SimulationResult = execute_program_observed(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        &program,
        &mut log,
    );
    let mut trace = project_events(&log, squad, program.len(), sim.world.clock);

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

    let mut cues = build_cue_reports(&program, squad, &mut trace, include_details);
    if include_details {
        enrich_charge_ult_reports(squad, &trace.step_buckets, &mut cues);
    }

    let mut hits = std::mem::take(&mut trace.hits);
    let buff_spans = std::mem::take(&mut trace.buff_spans);
    let sp_overflow = (sim.world.sp_overflow_total_milli as f64) / 1000.0;
    let (tightest_slack_ms, mut issues) = audit_coverage_and_slack(
        tier,
        &mut cues,
        &mut hits,
        &buff_spans,
        &charge_by_slot,
        sp_overflow,
        sim.world.combo_precedence.conflict_count,
    );
    audit_tactical_item_charges(scenario, &sim.world, &charge_by_slot, &mut issues);

    let total_damage = sim.world.total_damage;
    let (sections, charge_repeat_count, has_tail_variation) = build_cue_sections(
        &program,
        &cues,
        &hits,
        sim.world.clock,
        total_damage,
        include_details,
    );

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

    let by_operator = build_operator_contributions(squad, &sim, total_damage);
    let (squad_loadout, panels) =
        build_loadout_and_panels(squad, incumbent_inputs, chosen_inputs, include_details);
    let resistance_curve = if include_details {
        build_resistance_curve(
            squad,
            target,
            scenario,
            horizon_combat_ms,
            controller_slot,
            &program,
        )
    } else {
        Vec::new()
    };
    let (feasible, infeasible_reason) = resolve_feasibility(&sim, &cues, &charge_by_slot);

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

    let tail_span = build_tail_span(squad, &sim, &cues, &hits, &trace, horizon_combat_ms);
    let combo_priority_slots = sim
        .world
        .combo_precedence
        .resolve_total_order(squad.len(), |idx| squad[idx].slot);
    let combo_priority_constrained = sim.world.combo_precedence.has_constraints();

    TierSolutionReport {
        tier,
        feasible,
        infeasible_reason,
        cycle_kind,
        main_control_slot: ctrl_fslot,
        main_control_operator_id: ctrl_id,
        combo_priority_slots,
        combo_priority_constrained,
        slot_capabilities: slot_capabilities.to_vec(),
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
            combo_prompt_spans: trace.combo_prompt_spans,
            controller_spans: trace.controller_spans,
            stance_spans: trace.stance_spans,
        },
        by_operator,
        resistance_curve,
        mastery_by_slot,
        issues,
        tail_span,
    }
}
