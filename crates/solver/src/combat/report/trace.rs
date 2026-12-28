use super::projection::project_events;
use crate::combat::api::{
    ChargeStatusCode, ChargeUltReport, ChargeUltRole, CueInstructionReport, CueLinkageKind,
    CueRoundReport, CueSectionReport, CueWaitKind, CueWaitReport, CycleSummaryKind, ElemResMap,
    InfeasibleReason, InstructionActionKind, MultiLaneReport, OperatorContributionReport,
    PlayerOperationKind, ProgramInstruction, ResistanceGrade, ResistanceTierEvalReport,
    ScenarioMode, SectionKind, SlotGearChoice, SlotLoadoutInput, SlotRoleReport,
    TailExecutionReport, TargetInput, TierKey, TierSolutionReport,
};
use crate::combat::api::{DefenseSupportKind, StanceWindowKind};
use crate::combat::build::panel::populate_panel_gear_contributions;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::observers::EventLogSink;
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

    let mut cues = Vec::with_capacity(program.len());
    let mut cum_dmg = 0.0_f64;

    for (idx, (inst, rec)) in program.iter().zip(trace.cue_records.iter()).enumerate() {
        let bucket = &mut trace.step_buckets[idx];
        let step_total = bucket.direct + bucket.reaction + bucket.follow_up;
        cum_dmg += step_total;

        let wait_before = rec.wait_reason.clone().and_then(|reason| {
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
                            trace
                                .tactical_item_events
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
            let mut basic_stages = 0u8;
            let mut final_strikes = 0u8;
            let mut enhanced_attacks = 0u8;
            let mut aerial_attacks = 0u8;
            let mut had_finisher = false;
            for (k, ch) in trace.controller_chains.iter().enumerate() {
                if ch.hit_combat_ms <= rec.wait_started_combat_ms
                    || ch.hit_combat_ms > rec.press_combat_ms
                {
                    continue;
                }
                if ch.is_aerial {
                    let src_prog = trace.chain_source_program.get(k).copied().flatten();
                    if ch.slot != rec.wait_controller_slot || src_prog.is_some_and(|p| p + 1 < idx)
                    {
                        continue;
                    }
                    if ch.damage > 0.0 && aerial_attacks < 5 {
                        aerial_attacks = aerial_attacks.saturating_add(1);
                        if ch.is_final_strike {
                            final_strikes = final_strikes.saturating_add(1);
                        }
                    }
                } else if ch.slot == rec.wait_controller_slot {
                    if ch.is_finisher {
                        had_finisher = true;
                    } else if ch.damage > 0.0 {
                        if ch.is_enhanced_form {
                            enhanced_attacks = enhanced_attacks.saturating_add(1);
                        } else {
                            basic_stages = basic_stages.saturating_add(1);
                        }
                        if ch.is_final_strike {
                            final_strikes = final_strikes.saturating_add(1);
                        }
                    }
                }
            }
            Some(CueWaitReport {
                reason,
                wait_combat_ms,
                wait_elapsed_ms,
                controller_slot: rec.wait_controller_slot,
                basic_stages,
                final_strikes,
                enhanced_attacks,
                aerial_attacks,
                had_finisher,
            })
        });

        let mut player_ops = Vec::new();
        if rec.blocked_reason.is_none() {
            let display = rec.display;
            if include_details && let Some(meta) = display.opens_enhanced_stance_meta {
                let sp = trace
                    .stance_spans
                    .iter()
                    .find(|sp| {
                        sp.source_program_index == Some(idx)
                            && sp.kind == StanceWindowKind::EnhancedBasicStance
                    })
                    .unwrap();
                let (start_cb, end_cb) = (sp.start_combat_ms, sp.end_combat_ms);
                let actual_duration_combat_ms =
                    end_cb.saturating_sub(start_cb).min(u64::from(u32::MAX)) as u32;
                let mut chains_completed = 0u8;
                let mut enhanced_stages = 0u8;
                for ch in &trace.controller_chains {
                    if ch.slot == rec.resolved_slot
                        && ch.is_enhanced_form
                        && !ch.is_aerial
                        && !ch.is_finisher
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
            if let Some((window_key, max_shots, duration_combat_ms)) = display.opens_aerial_volley {
                let span_idx = trace
                    .stance_spans
                    .iter()
                    .position(|sp| {
                        sp.source_program_index == Some(idx)
                            && sp.kind == StanceWindowKind::AerialVolley
                    })
                    .unwrap();
                let mut shots_fired = 0u8;
                let mut ended_with_controller_heavy = false;
                let mut first_shot: Option<(u64, u64, u64)> = None;
                let mut last_shot: Option<(u64, u64)> = None;
                for (k, ch) in trace.controller_chains.iter().enumerate() {
                    let owned = trace.chain_source_program.get(k).copied().flatten() == Some(idx);
                    if ch.slot == rec.resolved_slot && ch.is_aerial && owned {
                        shots_fired = shots_fired.saturating_add(1);
                        if ch.is_final_strike {
                            ended_with_controller_heavy = true;
                        }
                        let shot_dur = ch
                            .end_elapsed_ms
                            .saturating_sub(ch.start_elapsed_ms)
                            .max(380);
                        if first_shot.is_none() {
                            first_shot = Some((ch.hit_combat_ms, ch.hit_elapsed_ms, shot_dur));
                        }
                        last_shot = Some((ch.hit_combat_ms, ch.hit_elapsed_ms));
                    }
                }
                if shots_fired == 0 {
                    if let Some(sp) = trace.stance_spans.get_mut(span_idx) {
                        sp.end_combat_ms = sp.start_combat_ms;
                        sp.end_elapsed_ms = sp.start_elapsed_ms;
                    }
                } else {
                    let (first_cb, first_el, first_dur) =
                        first_shot.unwrap_or((rec.press_combat_ms, rec.press_elapsed_ms, 380));
                    let (last_cb, last_el) = last_shot.unwrap_or((first_cb, first_el));
                    let start_cb = first_cb.saturating_sub(first_dur).max(rec.press_combat_ms);
                    let start_el = first_el.saturating_sub(first_dur).max(rec.press_elapsed_ms);
                    let end_cb = last_cb.max(start_cb);
                    let end_el = last_el.max(start_el);
                    if let Some(sp) = trace.stance_spans.get_mut(span_idx) {
                        sp.start_combat_ms = start_cb;
                        sp.end_combat_ms = end_cb;
                        sp.start_elapsed_ms = start_el;
                        sp.end_elapsed_ms = end_el;
                    }
                    if include_details {
                        let actual_dur_ms =
                            (end_cb - start_cb).min(u64::from(duration_combat_ms)) as u32;
                        player_ops.push(PlayerOperationKind::AerialVolleyWindow {
                            window_key: window_key.to_string(),
                            shots_fired: shots_fired.min(max_shots),
                            max_shots,
                            duration_combat_ms: actual_dur_ms,
                            ended_with_controller_heavy,
                        });
                    }
                }
            }
            if include_details {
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
                if let Some(window_combat_ms) =
                    bucket.defense_events.iter().find_map(|e| match e.kind {
                        DefenseSupportKind::Guarded { window_combat_ms } => Some(window_combat_ms),
                        _ => None,
                    })
                {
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
            }
        }
        let label = |s: &str| {
            if include_details {
                s.to_owned()
            } else {
                String::new()
            }
        };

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
            visual_tag: label(rec.display.visual_tag),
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
            player_op: player_ops.first().cloned(),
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

    if include_details {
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
            let was_controlled = cues[idx].controller_slot_after == ult_slot;
            let prof = squad
                .iter()
                .find(|s| s.slot == ult_slot)
                .map(|s| s.ult_charge_profile_for(was_controlled));
            let max_ult_pickups = prof.map_or(0, |p| p.spawned_pickups);
            let mut ult_pickups_counted = 0u8;
            let bucket = &trace.step_buckets[idx];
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
                let Some(fb) = trace.step_buckets.get(j) else {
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
                if p.convertible_sp_gain_milli > 0 {
                    Some(ChargeUltRole::SpBattery)
                } else if p.ally_combo_cd_reset_ms > 0 {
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

    let mut hits = trace.hits;
    let buff_spans = trace.buff_spans;
    let sp_overflow = (sim.world.sp_overflow_total_milli as f64) / 1000.0;
    let (tightest_slack_ms, mut issues) = audit_coverage_and_slack(
        tier,
        &mut cues,
        &mut hits,
        &buff_spans,
        &charge_by_slot,
        sp_overflow,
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
        if include_details {
            let mut rep = s.panel.report.clone();
            populate_panel_gear_contributions(cur, s.panel.op_idx, &mut rep);
            panels.push(rep);
        }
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

    trace
        .stance_spans
        .retain(|s| s.end_combat_ms > s.start_combat_ms);

    let tail_span = {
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
                    .filter(|c| !c.is_aerial && c.damage > 0.0 && c.hit_combat_ms > tail_start_cb)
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
        if tail_end_cb > tail_start_cb {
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
                    h.program_index.is_none()
                        && h.combat_ms > tail_start_cb
                        && h.combat_ms <= tail_end_cb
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
        } else {
            None
        }
    };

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
