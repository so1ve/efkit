use crate::combat::api::{
    ActorActionSpan, CinematicSpan, CueConditionKind, InstructionActionKind, ProgramInstruction,
    ScenarioMode, SectionKind,
};
use crate::combat::catalog::SkillLabel;
use crate::combat::engine::observers::{ExecutedCueRecord, SimObservers};
use crate::combat::engine::reactions::on_skill_cast_start;
use crate::combat::engine::world::{MAX_SP_MILLI, SquadSlotStatic, WorldState};
use crate::combat::operators::{
    CombatFact, HitSkillKind, InlineCues, MoveBlock, MoveDescriptor, MoveList, MoveTacticalRole,
};

use super::effects::CueEffectBatch;
use super::hold::{snapshot_covered_buffs, snapshot_enemy_badges, snapshot_ult_pct};
use super::stepper::{EventPayload, SchedulerCtx, SimStepper};

pub fn make_plunge_move_descriptor(world: &WorldState, slot_idx: usize) -> MoveDescriptor {
    let is_ctrl = world.current_controller_slot() as usize == slot_idx;
    let has_plunge_field = world.has_plunge_field();
    let block = if !is_ctrl {
        Some(MoveBlock::RequiresOnFieldController)
    } else if !has_plunge_field {
        Some(MoveBlock::NeedsField {
            key: "plunge_field",
            hint: "场上无古老图形水阵，无法施放下落攻击",
        })
    } else {
        None
    };

    MoveDescriptor {
        action: InstructionActionKind::Plunge,
        form_id: "plunge",
        label: SkillLabel::plain("下落攻击"),
        short_label: "下落",
        icon_kind: "plunge",
        cue_hint: "水阵下落浪",
        visual_tag: "",
        elem_hint: None,
        sp_cost_milli: 0,
        spends_ult_energy: false,
        consumes_combo_prompt: false,
        starts_combo_cd_ms: None,
        starts_ult_cd_ms: None,
        can_off_field: false,
        preserves_controller_chain: false,
        cinematic_stop_ms: 0,
        actor_occupy_combat_ms: 820,
        input_lock_elapsed_ms: 170,
        derived_policy_key: None,
        ergonomics_cost: 6,
        consumes_team_reaction_for_self: false,
        waits_for_inflight_damage: false,
        tactical_role: MoveTacticalRole::Normal,
        block,
        cues: InlineCues::empty(),
    }
}

fn find_matching_move(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    inst: &ProgramInstruction,
    list: &mut MoveList,
) -> Option<MoveDescriptor> {
    if inst.action == InstructionActionKind::Plunge {
        return Some(make_plunge_move_descriptor(world, slot_idx));
    }

    list.items.clear();
    let view = world.make_world_view(slot_idx, squad);
    squad[slot_idx]
        .kit
        .describe_moves(&world.active_slots()[slot_idx].local_state, view, list);

    let raw_form = inst.form_id.as_deref().unwrap_or("").trim();
    let is_explicit_derived =
        !raw_form.is_empty() && !matches!(raw_form, "battle" | "combo" | "ult");
    if is_explicit_derived {
        let matches_form = |fid: &str| -> bool {
            fid == raw_form
                || (matches!(raw_form, "toggle" | "cancel") && fid.ends_with("_cancel"))
                || (raw_form == "hunt" && fid.ends_with("_hunt"))
                || (raw_form == "detonate"
                    && (fid.ends_with("_detonate") || fid.ends_with("_cancel")))
        };
        return list
            .items
            .iter()
            .copied()
            .find(|m| m.action == inst.action && matches_form(m.form_id));
    }
    let norm_form = raw_form;

    if let Some(&m) = list.items.iter().find(|m| {
        m.action == inst.action
            && m.block.is_none()
            && (norm_form.is_empty() || m.form_id == norm_form)
            && m.derived_policy_key.is_none()
    }) {
        return Some(m);
    }
    if let Some(&m) = list
        .items
        .iter()
        .find(|m| m.action == inst.action && m.block.is_none() && m.derived_policy_key.is_none())
    {
        return Some(m);
    }
    list.items
        .iter()
        .copied()
        .find(|m| m.action == inst.action && (norm_form.is_empty() || m.form_id == norm_form))
        .or_else(|| list.items.iter().copied().find(|m| m.action == inst.action))
}

fn slot_has_unblocked_ult_p2(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    list: &mut MoveList,
) -> bool {
    list.items.clear();
    let view = world.make_world_view(slot_idx, squad);
    squad[slot_idx]
        .kit
        .describe_moves(&world.active_slots()[slot_idx].local_state, view, list);
    if list
        .items
        .iter()
        .any(|m| m.action == InstructionActionKind::UltimateP2 && m.block.is_none())
    {
        return true;
    }
    for (idx, s) in squad.iter().enumerate() {
        if idx == slot_idx {
            continue;
        }
        list.items.clear();
        let v = world.make_world_view(idx, squad);
        s.kit
            .describe_moves(&world.active_slots()[idx].local_state, v, list);
        if list
            .items
            .iter()
            .any(|m| m.action == InstructionActionKind::UltimateP2 && m.block.is_none())
        {
            return true;
        }
    }
    false
}

fn check_cue_condition(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    slot_idx: usize,
    mv_opt: Option<&MoveDescriptor>,
    inst: &ProgramInstruction,
    baseline_final_strikes: u32,
    list: &mut MoveList,
) -> Option<&'static str> {
    match inst.cue {
        CueConditionKind::OnReady => {
            if mv_opt.is_some_and(|m| m.waits_for_inflight_damage) && ctx.has_pending_active_cues()
            {
                Some("等待在途多段伤害全部命中后再收笔结算")
            } else {
                None
            }
        }
        CueConditionKind::Immediate => None,
        CueConditionKind::AfterP2Open => {
            if slot_has_unblocked_ult_p2(world, ctx.squad, slot_idx, list) {
                None
            } else {
                Some("等待二段终结技窗口解锁")
            }
        }
        CueConditionKind::AfterFinalStrike => {
            let needed = inst.cue_value.max(1) as u32;
            if ctx.final_strikes_completed >= baseline_final_strikes + needed {
                None
            } else {
                Some("等待主控重击命中")
            }
        }
        CueConditionKind::AtInflictStacks => {
            let needed = inst.cue_value.clamp(1, 4);
            if world.target.primary.inflict_stacks >= needed {
                None
            } else {
                Some("目标法术附着层数不足")
            }
        }
        CueConditionKind::AtBreakStacks => {
            let needed = inst.cue_value.clamp(1, 4);
            if world.target.break_stacks >= needed {
                None
            } else {
                Some("目标破防层数不足")
            }
        }
        CueConditionKind::InsideField => {
            if world.has_any_active_field() {
                None
            } else {
                Some("当前场上无激活领域或水阵")
            }
        }
    }
}

impl<'a> SimStepper<'a> {
    pub fn step_instruction(
        &mut self,
        prog_idx: usize,
        inst: &ProgramInstruction,
        move_scratch: &mut MoveList,
    ) -> bool {
        self.step_instruction_observed(prog_idx, inst, move_scratch, &mut SimObservers::none())
    }

    pub fn step_instruction_observed(
        &mut self,
        prog_idx: usize,
        inst: &ProgramInstruction,
        move_scratch: &mut MoveList,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;

        self.world.in_burst_section =
            inst.section == SectionKind::BurstPayoff || self.scenario == ScenarioMode::HotBurst;

        // Check horizon cutoff in Timed mode
        if let Some(h) = horizon_combat_ms
            && self.world.clock.combat_ms >= h
        {
            self.any_blocked = true;
            if let Some(trace) = observers.trace_mut() {
                let fb_op = squad
                    .iter()
                    .find(|s| {
                        crate::combat::operators::instruction_matches_operator(
                            inst,
                            s.operator_id,
                            s.operator_name,
                        )
                    })
                    .or_else(|| squad.iter().find(|s| s.slot == inst.slot));
                trace.cue_records.push(ExecutedCueRecord {
                    press_number: None,
                    resolved_slot: fb_op.map(|s| s.slot).unwrap_or(inst.slot),
                    operator_id: fb_op
                        .map(|s| s.operator_id.to_string())
                        .unwrap_or_else(|| inst.operator_id.clone()),
                    operator_name: fb_op
                        .map(|s| s.operator_name.to_string())
                        .unwrap_or_else(|| inst.operator_name.clone()),
                    action_label: "超出限时".to_string(),
                    short_label: "超时".to_string(),
                    form_id: inst.form_id.clone().unwrap_or_default(),
                    icon_kind: "hold".to_string(),
                    cue_badge: "超出限时".to_string(),
                    visual_tag: String::new(),
                    elem_hint: None,
                    is_off_field: false,
                    press_elapsed_ms: self.world.clock.elapsed_ms,
                    release_elapsed_ms: self.world.clock.elapsed_ms,
                    press_combat_ms: self.world.clock.combat_ms,
                    release_combat_ms: self.world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before: (self.world.sp_milli as f64) / 1000.0,
                    sp_after: (self.world.sp_milli as f64) / 1000.0,
                    sp_cost: 0.0,
                    sp_delta_note: "0".to_string(),
                    ult_pct_after: snapshot_ult_pct(&self.world, squad),
                    enemy_badges: snapshot_enemy_badges(&self.world),
                    covered_buffs: Vec::new(),
                    blocked_reason: Some("超出设定的限时挑战窗口，动作未能施放".to_string()),
                });
            }
            return false;
        }

        // Resolve slot index (prefer matching canonical operator_id / alias, fallback to formation slot `inst.slot`)
        let slot_idx = squad
            .iter()
            .position(|s| {
                crate::combat::operators::instruction_matches_operator(
                    inst,
                    s.operator_id,
                    s.operator_name,
                )
            })
            .or_else(|| squad.iter().position(|s| s.slot == inst.slot));

        let Some(slot_idx) = slot_idx else {
            self.any_blocked = true;
            if let Some(trace) = observers.trace_mut() {
                let missing_label = if !inst.operator_name.is_empty() {
                    inst.operator_name.as_str()
                } else {
                    inst.operator_id.as_str()
                };
                trace.cue_records.push(ExecutedCueRecord {
                    press_number: None,
                    resolved_slot: inst.slot,
                    operator_id: inst.operator_id.clone(),
                    operator_name: inst.operator_name.clone(),
                    action_label: "不在队伍中".to_string(),
                    short_label: "缺失".to_string(),
                    form_id: String::new(),
                    icon_kind: "battle".to_string(),
                    cue_badge: "干员缺失".to_string(),
                    visual_tag: String::new(),
                    elem_hint: None,
                    is_off_field: false,
                    press_elapsed_ms: self.world.clock.elapsed_ms,
                    release_elapsed_ms: self.world.clock.elapsed_ms,
                    press_combat_ms: self.world.clock.combat_ms,
                    release_combat_ms: self.world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before: (self.world.sp_milli as f64) / 1000.0,
                    sp_after: (self.world.sp_milli as f64) / 1000.0,
                    sp_cost: 0.0,
                    sp_delta_note: "0".to_string(),
                    ult_pct_after: snapshot_ult_pct(&self.world, squad),
                    enemy_badges: snapshot_enemy_badges(&self.world),
                    covered_buffs: Vec::new(),
                    blocked_reason: Some(format!("干员 {missing_label} 不在当前编队中")),
                });
            }
            return false;
        };

        // Semantic Hold Node
        if inst.action == InstructionActionKind::Hold {
            return self.step_hold_instruction(slot_idx, inst, observers);
        }

        match self.wait_and_resolve_move(slot_idx, inst, move_scratch, observers) {
            Err(blocked) => {
                self.record_blocked_instruction(slot_idx, inst, blocked, observers);
                false
            }
            Ok(mv) => {
                self.execute_resolved_move(prog_idx, slot_idx, mv, observers);
                true
            }
        }
    }

    fn wait_and_resolve_move(
        &mut self,
        slot_idx: usize,
        inst: &ProgramInstruction,
        move_scratch: &mut MoveList,
        observers: &mut SimObservers<'_>,
    ) -> Result<MoveDescriptor, (Option<String>, Option<SkillLabel>)> {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        let trace_enabled = observers.trace_enabled();
        let baseline_fs = self.ctx.final_strikes_completed;
        let wait_started_cb = self.world.clock.combat_ms;
        let max_wait_budget_ms: u64 = match inst.action {
            InstructionActionKind::Battle => 14_500,
            InstructionActionKind::Combo => 12_000,
            InstructionActionKind::Ultimate => 16_000,
            InstructionActionKind::UltimateP2 => 10_000,
            InstructionActionKind::Plunge | InstructionActionKind::Pickup => 4_000,
            InstructionActionKind::Hold => 0,
        };
        let deadline_cb = horizon_combat_ms
            .map(|h| h.min(wait_started_cb + max_wait_budget_ms))
            .unwrap_or(wait_started_cb + max_wait_budget_ms);

        let chosen_move: Result<MoveDescriptor, Option<String>>;
        let mut last_seen_label: Option<SkillLabel> = None;
        let mut max_fast_cap_ms: u64 = 0;
        let is_explicit_derived_battle = inst.action == InstructionActionKind::Battle
            && inst
                .form_id
                .as_deref()
                .is_some_and(|f| !f.trim().is_empty() && f.trim() != "battle");

        loop {
            self.ctx.fire_due_events_at_now(&mut self.world, observers);
            self.ctx
                .ensure_controller_attacking(&self.world, observers.trace_mut());

            let now_cb = self.world.clock.combat_ms;
            let now_el = self.world.clock.elapsed_ms;
            let input_ready = now_el >= self.ctx.next_input_ready_elapsed_ms;
            let actor_ready = now_cb >= self.world.active_slots()[slot_idx].actor_busy_until_ms;

            let mv_opt = find_matching_move(&self.world, squad, slot_idx, inst, move_scratch);
            if let Some(ref mv) = mv_opt {
                last_seen_label = Some(mv.label);
            }
            let cue_err = check_cue_condition(
                &self.world,
                &self.ctx,
                slot_idx,
                mv_opt.as_ref(),
                inst,
                baseline_fs,
                move_scratch,
            );

            if input_ready && actor_ready {
                if let Some(mv) = mv_opt
                    && mv.block.is_none()
                    && cue_err.is_none()
                {
                    chosen_move = Ok(mv);
                    break;
                }
                let mk_err = |fallback: &'static str| -> Option<String> {
                    if trace_enabled {
                        Some(
                            mv_opt
                                .and_then(|m| m.block.map(|b| b.display_reason().to_string()))
                                .or_else(|| cue_err.map(String::from))
                                .unwrap_or_else(|| fallback.to_string()),
                        )
                    } else {
                        None
                    }
                };
                if inst.cue == CueConditionKind::Immediate {
                    chosen_move = Err(mk_err("当前状态无法派生该动作"));
                    break;
                }

                let pending_active = self.ctx.has_pending_active_cues();

                if is_explicit_derived_battle && !pending_active && now_cb >= wait_started_cb + 420
                {
                    let waiting_sp_or_cd = matches!(
                        mv_opt.as_ref().and_then(|m| m.block),
                        Some(
                            MoveBlock::InsufficientSp { .. }
                                | MoveBlock::Cooldown { .. }
                                | MoveBlock::ActorBusy { .. }
                        )
                    );
                    if !waiting_sp_or_cd {
                        chosen_move = Err(mk_err("前置条件未满足，该派生动作未解锁"));
                        break;
                    }
                }

                if matches!(
                    inst.action,
                    InstructionActionKind::Combo
                        | InstructionActionKind::UltimateP2
                        | InstructionActionKind::Pickup
                        | InstructionActionKind::Plunge
                ) && !pending_active
                {
                    let block = mv_opt.as_ref().and_then(|m| m.block);
                    let can_just_wait_cd = (inst.action == InstructionActionKind::Combo
                        && matches!(
                            block,
                            Some(MoveBlock::Cooldown { .. } | MoveBlock::ActorBusy { .. })
                        )
                        && self.world.active_prompt_for_slot(slot_idx as u8).is_some())
                        || matches!(block, Some(MoveBlock::ActorBusy { .. }));

                    if !can_just_wait_cd {
                        let cue_waits_for_chain = if matches!(
                            inst.cue,
                            CueConditionKind::AfterFinalStrike
                                | CueConditionKind::AtInflictStacks
                                | CueConditionKind::AtBreakStacks
                        ) {
                            inst.cue_value.max(1)
                        } else {
                            0
                        };
                        let fs_remaining = match block {
                            Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) => remaining,
                            Some(MoveBlock::MissingComboPrompt {
                                unlock_by_final_strikes,
                                ..
                            }) => unlock_by_final_strikes,
                            _ => 0,
                        }
                        .max(cue_waits_for_chain);
                        let fast_cap_ms = if fs_remaining > 0 {
                            (fs_remaining.clamp(1, 3) as u64) * 4_500
                        } else if inst.action == InstructionActionKind::UltimateP2 {
                            1_200
                        } else {
                            250
                        };
                        max_fast_cap_ms = max_fast_cap_ms.max(fast_cap_ms);
                        if now_cb >= wait_started_cb + max_fast_cap_ms {
                            chosen_move = Err(mk_err("前置条件未满足，该派生动作未解锁"));
                            break;
                        }
                    }
                }

                // Ultimate waiting for energy with no pending active cues: record blocked interval & fail fast!
                if inst.action == InstructionActionKind::Ultimate
                    && !pending_active
                    && matches!(
                        mv_opt.as_ref().and_then(|m| m.block),
                        Some(MoveBlock::InsufficientEnergy { .. })
                    )
                {
                    self.world.record_blocked_ult_attempt(slot_idx);
                    chosen_move = Err(if trace_enabled {
                        let sw = &self.world.active_slots()[slot_idx];
                        let deficit = (sw.ult_cost_milli - sw.energy_milli) as f64 / 1000.0;
                        let shown_deficit = ((deficit * 10.0).ceil() / 10.0).max(0.1);
                        Some(format!(
                            "终结技能量差 {:.1} 点（需前置补充战技/连携或提高充能效率）",
                            shown_deficit
                        ))
                    } else {
                        None
                    });
                    break;
                }
            }

            if now_cb >= deadline_cb
                || !self
                    .ctx
                    .step_forward_until_next_tick(&mut self.world, deadline_cb, observers)
            {
                if inst.action == InstructionActionKind::Ultimate
                    && self.world.effective_energy_milli(slot_idx)
                        < self.world.active_slots()[slot_idx].ult_cost_milli
                {
                    self.world.record_blocked_ult_attempt(slot_idx);
                }
                chosen_move = Err(if trace_enabled {
                    Some(
                        mv_opt
                            .and_then(|m| m.block.map(|b| b.display_reason().to_string()))
                            .or_else(|| cue_err.map(String::from))
                            .unwrap_or_else(|| "动作超时未能满足触发条件".to_string()),
                    )
                } else {
                    None
                });
                break;
            }
        }
        chosen_move.map_err(|reason| (reason, last_seen_label))
    }

    fn record_blocked_instruction(
        &mut self,
        slot_idx: usize,
        inst: &ProgramInstruction,
        (reason_opt, last_seen_label): (Option<String>, Option<SkillLabel>),
        observers: &mut SimObservers<'_>,
    ) {
        let squad = self.ctx.squad;
        self.any_blocked = true;
        self.button_press_count += 1;
        if let Some(trace) = observers.trace_mut() {
            let fallback_lbl = last_seen_label.unwrap_or_else(|| {
                SkillLabel::plain(match inst.action {
                    InstructionActionKind::Battle => "战技",
                    InstructionActionKind::Combo => "连携技",
                    InstructionActionKind::Ultimate => "终结技",
                    InstructionActionKind::UltimateP2 => "二段终结技",
                    InstructionActionKind::Plunge => "下落攻击",
                    InstructionActionKind::Pickup => "场地拾取",
                    InstructionActionKind::Hold => "战术停手",
                })
            });
            let fallback_short = match inst.action {
                InstructionActionKind::Battle => "战技",
                InstructionActionKind::Combo => "连携",
                InstructionActionKind::Ultimate => "终结",
                InstructionActionKind::UltimateP2 => "二段",
                InstructionActionKind::Plunge => "下落",
                InstructionActionKind::Pickup => "拾取",
                InstructionActionKind::Hold => "停手",
            };
            trace.cue_records.push(ExecutedCueRecord {
                press_number: Some(self.button_press_count),
                resolved_slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                operator_name: squad[slot_idx].operator_name.to_string(),
                action_label: fallback_lbl.to_owned_string(),
                short_label: fallback_short.to_string(),
                form_id: inst.form_id.clone().unwrap_or_default(),
                icon_kind: match inst.action {
                    InstructionActionKind::Battle => "battle",
                    InstructionActionKind::Combo => "combo",
                    InstructionActionKind::Ultimate => "ult",
                    InstructionActionKind::UltimateP2 => "ult_sub",
                    InstructionActionKind::Plunge => "plunge",
                    InstructionActionKind::Pickup => "attack",
                    InstructionActionKind::Hold => "hold",
                }
                .to_string(),
                cue_badge: "触发受阻".to_string(),
                visual_tag: String::new(),
                elem_hint: None,
                is_off_field: self.world.current_controller_slot() as usize != slot_idx,
                press_elapsed_ms: self.world.clock.elapsed_ms,
                release_elapsed_ms: self.world.clock.elapsed_ms,
                press_combat_ms: self.world.clock.combat_ms,
                release_combat_ms: self.world.clock.combat_ms,
                cinematic_ms: 0,
                sp_before: (self.world.sp_milli as f64) / 1000.0,
                sp_after: (self.world.sp_milli as f64) / 1000.0,
                sp_cost: 0.0,
                sp_delta_note: "受阻".to_string(),
                ult_pct_after: snapshot_ult_pct(&self.world, squad),
                enemy_badges: snapshot_enemy_badges(&self.world),
                covered_buffs: Vec::new(),
                blocked_reason: reason_opt,
            });
        }
    }

    fn execute_resolved_move(
        &mut self,
        prog_idx: usize,
        slot_idx: usize,
        mv: MoveDescriptor,
        observers: &mut SimObservers<'_>,
    ) {
        let squad = self.ctx.squad;
        self.button_press_count += 1;
        self.last_instruction_was_takeover_ult =
            mv.action == InstructionActionKind::Ultimate && !mv.can_off_field;
        let press_el = self.world.clock.elapsed_ms;
        let press_cb = self.world.clock.combat_ms;
        let sp_before = (self.world.sp_milli as f64) / 1000.0;
        let is_ctrl = self.world.current_controller_slot() as usize == slot_idx;
        let is_off_field = !is_ctrl && mv.can_off_field;

        if is_ctrl {
            self.ctx
                .cancel_controller_swing(!mv.preserves_controller_chain, observers.trace_mut());
        }

        // Deduct SP & check one-shot ally SP refund coupons
        let mut gross_minus_coupon = mv.sp_cost_milli.max(0);
        if gross_minus_coupon > 0 {
            self.world.sp_milli = (self.world.sp_milli - gross_minus_coupon).max(0);
            self.world.sp_consumed_total_milli += gross_minus_coupon;

            let my_elem = squad[slot_idx].panel.report.element;
            if let Some(cpos) = self.world.sp_coupons.iter().position(|c| {
                c.owner_slot != slot_idx as u8
                    && c.expires_combat_ms > press_cb
                    && (c.elem_mask & (1u8 << my_elem.idx())) != 0
                    && gross_minus_coupon >= c.min_cost_milli
            }) {
                let coupon = self.world.sp_coupons.remove(cpos);
                let refund = coupon.refund_milli.min(gross_minus_coupon);
                gross_minus_coupon -= refund;
                self.world.sp_consumed_total_milli -= refund;
                self.world.sp_milli = (self.world.sp_milli + refund).min(MAX_SP_MILLI);
            }
        }

        if mv.spends_ult_energy {
            self.world.spend_ult_energy(slot_idx);
        }
        if let Some(ucd) = mv.starts_ult_cd_ms {
            self.world.active_slots_mut()[slot_idx].ult_cd_until_ms = press_cb + ucd;
        }
        if mv.consumes_combo_prompt {
            self.world.consume_one_prompt_for_slot(slot_idx as u8);
        }
        if let Some(base_ccd) = mv.starts_combo_cd_ms {
            let cdr = squad[slot_idx].panel.report.combo_cd_reduction;
            let eff_ms = ((base_ccd as f64) * (1.0 - cdr).max(0.1)).round();
            self.world.active_slots_mut()[slot_idx].combo_cd_work_remain_x100 =
                (eff_ms * 100.0).round() as u64;
        }

        let cast_kind = match mv.action {
            InstructionActionKind::Battle => {
                self.world.active_slots_mut()[slot_idx].stats.battle_casts += 1;
                HitSkillKind::Battle
            }
            InstructionActionKind::Combo => {
                self.world.active_slots_mut()[slot_idx].stats.combo_casts += 1;
                HitSkillKind::Combo
            }
            InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2 => {
                if mv.action == InstructionActionKind::Ultimate {
                    self.world.active_slots_mut()[slot_idx].stats.ult_casts += 1;
                }
                HitSkillKind::Ultimate
            }
            InstructionActionKind::Plunge | InstructionActionKind::Pickup => HitSkillKind::Attack,
            InstructionActionKind::Hold => HitSkillKind::Other,
        };
        if matches!(
            cast_kind,
            HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
        ) {
            let prev_trace_ctx = if let Some(trace) = observers.trace_mut() {
                let prev = (trace.active_program_index, trace.active_press_slot);
                trace.active_program_index = Some(prog_idx);
                trace.active_press_slot = Some(slot_idx as u8);
                Some(prev)
            } else {
                None
            };
            on_skill_cast_start(
                &mut self.world,
                slot_idx,
                squad,
                cast_kind,
                observers.trace_mut(),
            );
            if let (Some((prev_prog, prev_slot)), Some(trace)) =
                (prev_trace_ctx, observers.trace_mut())
            {
                trace.active_program_index = prev_prog;
                trace.active_press_slot = prev_slot;
            }
        }

        if mv.action == InstructionActionKind::Combo {
            self.ctx.process_effects_and_facts(
                &mut self.world,
                CueEffectBatch {
                    origin_slot: slot_idx,
                    program_index: Some(prog_idx),
                    cast_kind: HitSkillKind::Combo,
                    pending_sp_convert_milli: 0,
                    effects: Vec::new(),
                },
                observers,
            );
            self.ctx.broadcast_facts(
                &mut self.world,
                vec![CombatFact::AllyComboExecuted {
                    source_slot: slot_idx as u8,
                }],
                observers,
            );
        }

        if let Some((cin_start_el, cin_end_el)) =
            self.world.clock.apply_cinematic_stop(mv.cinematic_stop_ms)
            && let Some(trace) = observers.trace_mut()
        {
            self.ctx
                .shift_in_flight_chain_for_cinematic(press_cb, mv.cinematic_stop_ms, trace);
            trace.cinematic_spans.push(CinematicSpan {
                slot: squad[slot_idx].slot,
                operator_name: squad[slot_idx].operator_name.to_string(),
                label: format!("{} 动画特写", mv.label),
                start_elapsed_ms: cin_start_el,
                end_elapsed_ms: cin_end_el,
                frozen_combat_ms: press_cb,
            });
        }

        let occupy_cb = mv.actor_occupy_combat_ms as u64;
        self.world.active_slots_mut()[slot_idx].actor_busy_until_ms = press_cb + occupy_cb;
        self.ctx.next_input_ready_elapsed_ms =
            self.world.clock.elapsed_ms + (mv.input_lock_elapsed_ms as u64);

        let post_cin_el = self.world.clock.elapsed_ms;
        if let Some(trace) = observers.trace_mut() {
            trace.actor_spans.push(ActorActionSpan {
                slot: squad[slot_idx].slot,
                operator_name: squad[slot_idx].operator_name.to_string(),
                program_index: Some(prog_idx),
                press_number: Some(self.button_press_count),
                action: mv.action,
                label: mv.label.to_owned_string(),
                is_off_field,
                start_elapsed_ms: press_el,
                end_elapsed_ms: post_cin_el + occupy_cb,
                start_combat_ms: press_cb,
                end_combat_ms: press_cb + occupy_cb,
            });
        }

        if mv.action == InstructionActionKind::Plunge {
            self.ctx.push_event(
                press_cb + 360,
                10,
                EventPayload::PlungeHit {
                    slot: slot_idx as u8,
                    program_index: Some(prog_idx),
                },
            );
        } else {
            for (cidx, (off_ms, cue)) in mv.cues.iter().enumerate() {
                self.ctx.push_event(
                    press_cb + (off_ms as u64),
                    10,
                    EventPayload::OperatorCue {
                        slot: slot_idx as u8,
                        cue,
                        program_index: Some(prog_idx),
                        cast_kind,
                        pending_sp_convert_milli: if cidx == 0 { gross_minus_coupon } else { 0 },
                        drains_tail: true,
                        named_timer: None,
                    },
                );
            }
        }

        if let Some(trace) = observers.trace_mut() {
            self.world.record_hud_keyframe(squad, trace);
        }
        self.ctx
            .ensure_controller_attacking(&self.world, observers.trace_mut());

        if let Some(trace) = observers.trace_mut() {
            let sp_after = (self.world.sp_milli as f64) / 1000.0;
            let sp_cost_f = (mv.sp_cost_milli as f64) / 1000.0;
            let sp_delta_note = if sp_cost_f > 0.0 {
                format!("-{:.0}", sp_cost_f)
            } else {
                "0".to_string()
            };
            let elem = squad[slot_idx].panel.report.element;
            trace.cue_records.push(ExecutedCueRecord {
                press_number: Some(self.button_press_count),
                resolved_slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                operator_name: squad[slot_idx].operator_name.to_string(),
                action_label: mv.label.to_owned_string(),
                short_label: mv.short_label.to_string(),
                form_id: mv.form_id.to_string(),
                icon_kind: mv.icon_kind.to_string(),
                cue_badge: mv.cue_hint.to_string(),
                visual_tag: mv.visual_tag.to_string(),
                elem_hint: mv.elem_hint,
                is_off_field,
                press_elapsed_ms: press_el,
                release_elapsed_ms: post_cin_el + occupy_cb,
                press_combat_ms: press_cb,
                release_combat_ms: press_cb + occupy_cb,
                cinematic_ms: mv.cinematic_stop_ms,
                sp_before,
                sp_after,
                sp_cost: sp_cost_f,
                sp_delta_note,
                ult_pct_after: snapshot_ult_pct(&self.world, squad),
                enemy_badges: snapshot_enemy_badges(&self.world),
                covered_buffs: snapshot_covered_buffs(&self.world, slot_idx as u8, elem),
                blocked_reason: None,
            });
        }
    }
}
