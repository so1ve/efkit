use crate::api::{
    ControllerSpanKind, CueConditionKind, CueLinkageKind, CueWaitKind, DefenseSupportKind,
    InstructionActionKind, MoveBlockReason, ProgramInstruction, TargetStateReq,
};
use crate::engine::clock::DualClock;
use crate::engine::observers::{
    NoopSink, SimEvent, SimSink, Source, StatusChangeKind, StepEnd, StepStart,
};
use crate::engine::reactions::on_skill_cast_start;
use crate::engine::world::{CastContext, NATURAL_SP_PER_COMBAT_MS, SquadSlotStatic, WorldState};
use crate::operators::{
    ActionButton, BlockDisposition, DerivedPolicyFormMeta, FormId, HitSkillKind, MoveBlock,
    MoveEntry, MoveFlags, MoveList, MovePresentation, SimCommand, SimMove, SimMoveList, StateTags,
    UnlockEvent, resolve_instruction_slot,
};

use super::hold::{snapshot_covered_buffs, snapshot_enemy_badges, snapshot_ult_pct};
use super::stepper::{EventPayload, SchedulerCtx, SimStepper};

pub(crate) struct StepRequest {
    pub command: SimCommand,
    pub cue: CueConditionKind,
    pub cue_value: u8,
}

pub const CONTROLLER_SWITCH_COOLDOWN_MS: u32 = 1_000;

pub(super) fn switch_controller_move(world: &WorldState, slot_idx: usize) -> MoveEntry {
    let mut entry = MoveEntry::new(
        ActionButton::Context,
        FormId::SWITCH_CONTROLLER,
        240,
        170,
        None,
    );
    let mv = &mut entry.mv;
    mv.blocked_by_tags = StateTags::LOCK_SWITCH;
    let cd_rem = world.controller_switch_cd_remain_ms();
    mv.block = if usize::from(world.current_controller_slot()) == slot_idx {
        Some(MoveBlock::AlreadyInStance {
            key: "active_controller",
        })
    } else if !mv.allowed_by(world.control_tags()) {
        Some(MoveBlock::AlreadyInStance {
            key: "forced_controller_lock",
        })
    } else if cd_rem > 0 {
        Some(MoveBlock::StanceSwitchCooldown {
            remain_combat_ms: cd_rem,
        })
    } else {
        None
    };
    entry
}

pub(super) fn plunge_move(world: &WorldState, slot_idx: usize) -> MoveEntry {
    let busy_rem = world.active_slots()[slot_idx]
        .actor_busy_until_ms
        .saturating_sub(world.clock.combat_ms);
    let block = if usize::from(world.current_controller_slot()) != slot_idx {
        Some(MoveBlock::RequiresOnFieldController)
    } else if !world.has_plunge_field() {
        Some(MoveBlock::NeedsField {
            key: "plunge_field",
        })
    } else if busy_rem > 0 {
        Some(MoveBlock::ActorBusy {
            remain_combat_ms: busy_rem,
        })
    } else {
        None
    };
    let mut entry = MoveEntry::new(ActionButton::Context, FormId::PLUNGE, 820, 170, block);
    entry.mv.blocked_by_tags = StateTags::LOCK_PLUNGE;
    entry
}

fn apply_world_move_blocks_iter<'a>(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    slot_idx: usize,
    moves: impl Iterator<Item = &'a mut SimMove>,
) {
    let squad = ctx.squad;
    let ctrl = usize::from(world.current_controller_slot());
    let mut tags = world.slot_state_tags(ctrl, squad) | ctx.guard_tags(ctrl, world.clock.combat_ms);
    tags.set(
        StateTags::LOCK_SWITCH,
        ctrl != slot_idx && world.control_tags().contains(StateTags::LOCK_SWITCH),
    );
    for mv in moves {
        if mv.allowed_by(tags)
            || matches!(
                mv.block,
                Some(MoveBlock::RequiresOnFieldController | MoveBlock::NeedsField { .. })
            )
        {
            continue;
        }
        let key = if (mv.blocked_by_tags & tags).contains(StateTags::LOCK_SWITCH) {
            "forced_controller_lock"
        } else {
            squad[ctrl]
                .kit
                .stance_block_key(
                    &world.active_slots()[ctrl].local_state,
                    world.clock.combat_ms,
                )
                .expect("a blocking stance must supply a diagnostic key")
        };
        mv.block = Some(MoveBlock::AlreadyInStance { key });
    }
}

pub(super) fn apply_world_move_blocks(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    slot_idx: usize,
    list: &mut MoveList,
) {
    apply_world_move_blocks_iter(
        world,
        ctx,
        slot_idx,
        list.items.iter_mut().map(|entry| &mut entry.mv),
    );
}

pub(super) fn apply_world_sim_move_blocks(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    slot_idx: usize,
    list: &mut SimMoveList,
) {
    apply_world_move_blocks_iter(world, ctx, slot_idx, list.items.iter_mut());
}

fn move_key(slot: &SquadSlotStatic, mv: &SimMove) -> &'static str {
    if mv.button == ActionButton::Context && mv.form == FormId::SWITCH_CONTROLLER {
        "switch_controller"
    } else {
        slot.kit.form_key(mv.form)
    }
}

fn presentation(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    mv: &SimMove,
) -> MovePresentation {
    match (mv.button, mv.form) {
        (ActionButton::Context, FormId::SWITCH_CONTROLLER) => MovePresentation::new(
            "switch_controller",
            "switch_controller",
            "switch_controller",
        ),
        (ActionButton::Context, FormId::PLUNGE) => {
            MovePresentation::new("plunge", "plunge", "plunge_field")
        }
        _ => squad[slot_idx].kit.describe_move_presentation(
            &world.active_slots()[slot_idx].local_state,
            world.make_world_view(slot_idx, squad),
            mv.form,
        ),
    }
}

fn find_matching_move(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    slot_idx: usize,
    command: SimCommand,
    list: &mut MoveList,
) -> Option<MoveEntry> {
    let squad = ctx.squad;
    let (button, form) = match command {
        SimCommand::SwitchController { .. } => {
            return Some(switch_controller_move(world, slot_idx));
        }
        SimCommand::Cast {
            form: FormId::PLUNGE,
            ..
        } => {
            list.items.clear();
            list.items.push(plunge_move(world, slot_idx));
            apply_world_move_blocks(world, ctx, slot_idx, list);
            return list.items.pop();
        }
        SimCommand::Cast { button, form, .. } => (button, form),
        SimCommand::Wait(_) => unreachable!("wait has no move"),
    };
    let view = world.make_move_world_view(slot_idx, squad);
    squad[slot_idx]
        .kit
        .describe_moves(&world.active_slots()[slot_idx].local_state, view, list);
    apply_world_move_blocks(world, ctx, slot_idx, list);

    let exact = |m: &SimMove| m.button == button && m.form == form;
    // Battle and Combo can temporarily replace their default press with another form.
    let index = if matches!(form, FormId::BATTLE | FormId::COMBO) {
        let ready = |m: &SimMove| {
            m.button == button
                && m.block.is_none()
                && squad[slot_idx]
                    .kit
                    .form_policy(
                        &world.active_slots()[slot_idx].local_state,
                        world.clock.combat_ms,
                        m.form,
                    )
                    .is_none()
        };
        list.iter()
            .position(|m| exact(m) && ready(m))
            .or_else(|| list.iter().position(ready))
            .or_else(|| list.iter().position(exact))
            .or_else(|| list.iter().position(|m| m.button == button))
    } else {
        list.iter().position(exact)
    }?;
    Some(list.items.swap_remove(index))
}

fn check_cue_condition(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    mv_opt: Option<&SimMove>,
    inst: &StepRequest,
    baseline_final_strikes: u32,
) -> Option<MoveBlockReason> {
    match inst.cue {
        CueConditionKind::OnReady => {
            if mv_opt.is_some_and(|m| m.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL))
                && ctx.has_pending_active_cues()
            {
                Some(MoveBlockReason::CueWaitInflightDamage)
            } else {
                None
            }
        }
        CueConditionKind::Immediate => None,
        CueConditionKind::AfterFinalStrike => {
            let needed = inst.cue_value.max(1) as u32;
            if ctx.final_strikes_completed >= baseline_final_strikes + needed {
                None
            } else {
                Some(MoveBlockReason::CueWaitFinalStrike)
            }
        }
        CueConditionKind::AtInflictStacks => {
            let needed = inst.cue_value.clamp(1, 4);
            if world.target.primary.inflict_stacks >= needed {
                None
            } else {
                Some(MoveBlockReason::NeedsTargetState {
                    state: TargetStateReq::ArtsInflict,
                    min_stacks: Some(needed),
                })
            }
        }
        CueConditionKind::AtBreakStacks => {
            let needed = inst.cue_value.clamp(1, 4);
            if world.target.break_stacks >= needed {
                None
            } else {
                Some(MoveBlockReason::NeedsTargetState {
                    state: TargetStateReq::ArmorBreak,
                    min_stacks: Some(needed),
                })
            }
        }
        CueConditionKind::InsideField => {
            if world.has_any_active_field() {
                None
            } else {
                Some(MoveBlockReason::NeedsField {
                    key: "any_field".to_string(),
                })
            }
        }
    }
}

const fn default_action_key(action: InstructionActionKind) -> &'static str {
    match action {
        InstructionActionKind::Battle => "battle",
        InstructionActionKind::Combo => "combo",
        InstructionActionKind::Ultimate => "ultimate",
        InstructionActionKind::Plunge => "plunge",
        InstructionActionKind::Pickup => "pickup",
        InstructionActionKind::SwitchController => "switch_controller",
        InstructionActionKind::Hold => "hold",
    }
}

// Unscheduled readiness thresholds were observed on the 50 ms input
// cadence. Jump directly to that sample so existing programs keep their
// press times. Scheduled events can still wake the resolver earlier.
const fn sample_wait_ms(wait_ms: u64) -> u64 {
    const INPUT_SAMPLE_MS: u64 = 50;
    wait_ms.div_ceil(INPUT_SAMPLE_MS) * INPUT_SAMPLE_MS
}

struct ResolvedWaitInfo {
    started_elapsed_ms: u64,
    started_combat_ms: u64,
    controller_slot: u8,
    reason: Option<CueWaitKind>,
}

struct BlockedResolveInfo {
    reason: Option<MoveBlockReason>,
    last_seen_key: Option<&'static str>,
    form_id: Option<&'static str>,
    wait_info: ResolvedWaitInfo,
}

#[inline]
const fn is_substantive_wait_kind(kind: &CueWaitKind) -> bool {
    !matches!(
        kind,
        CueWaitKind::GlobalInputLock | CueWaitKind::ActorAnimationLock
    )
}

impl<'a> SimStepper<'a> {
    /// Returns a bitmask of other internal slots (`v != cast_slot`) whose prompt-consuming
    /// Combo Skill is simultaneously ready on the single in-game Combo button right now.
    pub fn competing_ready_combo_mask(&self, cast_slot: usize) -> u8 {
        let squad = self.ctx.squad;
        let n = squad.len().min(4);
        let mut mask = 0u8;
        let mut moves = SimMoveList::default();
        for v in 0..n {
            if v == cast_slot
                || self.world.active_prompt_for_slot(v as u8).is_none()
                || self.world.combo_cd_remain_ms(v) > 0
            {
                continue;
            }
            let view = self.world.make_move_world_view(v, squad);
            squad[v].kit.describe_moves_only(
                &self.world.active_slots()[v].local_state,
                view,
                &mut moves,
            );
            apply_world_sim_move_blocks(&self.world, &self.ctx, v, &mut moves);
            let competes = moves.iter().any(|mv| {
                mv.button == ActionButton::Combo
                    && mv.flags.contains(MoveFlags::CONSUMES_COMBO_PROMPT)
                    && matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
            });
            if competes {
                mask |= 1u8 << v;
            }
        }
        mask
    }

    pub fn would_combo_conflict_now(&self, slot_idx: usize) -> bool {
        let mask = self.competing_ready_combo_mask(slot_idx);
        mask != 0 && self.world.combo_precedence.would_conflict(slot_idx, mask)
    }

    fn classify_wait_cause(
        &self,
        actor_ready: bool,
        slot_idx: usize,
        deadline_cb: u64,
        inst: &StepRequest,
        mv_opt: Option<&SimMove>,
        cue_err: Option<&MoveBlockReason>,
    ) -> Option<CueWaitKind> {
        let squad = self.ctx.squad;
        if let Some(block) = mv_opt.and_then(|m| m.block) {
            let block_cause = match block {
                MoveBlock::InsufficientSp { .. } => Some(CueWaitKind::SpRegen),
                MoveBlock::InsufficientEnergy { .. } => {
                    if let Some(item_slot) =
                        self.ctx
                            .pending_tactical_energy_slot(&self.world, slot_idx, deadline_cb)
                    {
                        Some(CueWaitKind::TacticalEnergy { item_slot })
                    } else {
                        Some(CueWaitKind::InflightEnergy)
                    }
                }
                MoveBlock::ActorBusy { .. } => Some(CueWaitKind::ActorAnimationLock),
                MoveBlock::SkillCooldown { skill, .. } => {
                    Some(CueWaitKind::SkillCooldown { skill })
                }
                MoveBlock::StanceSwitchCooldown { .. } => Some(CueWaitKind::StanceLockout {
                    stance_key: mv_opt
                        .map_or("stance", |m| move_key(&squad[slot_idx], m))
                        .to_string(),
                }),
                MoveBlock::AlreadyInStance { key } | MoveBlock::NeedsPriorState { key } => {
                    Some(CueWaitKind::StanceLockout {
                        stance_key: key.to_string(),
                    })
                }
                MoveBlock::NeedsFinalStrikes { remaining, .. } => {
                    Some(CueWaitKind::FinalStrikeUnlock {
                        required_strikes: remaining,
                    })
                }
                MoveBlock::NeedsField { key } => Some(CueWaitKind::FieldWindow {
                    field_key: key.to_string(),
                }),
                MoveBlock::NeedsTargetState { state, min_stacks } => {
                    if matches!(
                        inst.command,
                        SimCommand::Cast {
                            button: ActionButton::Combo,
                            ..
                        }
                    ) {
                        Some(CueWaitKind::ComboTrigger {
                            trigger: squad[slot_idx].kit.combo_trigger(),
                            source_slot: None,
                            source_program_index: None,
                        })
                    } else {
                        Some(CueWaitKind::TargetStacks {
                            state,
                            target_stacks: min_stacks.unwrap_or(1),
                        })
                    }
                }
                MoveBlock::MissingComboPrompt { trigger, .. } => {
                    if matches!(
                        block.disposition(),
                        BlockDisposition::Waitable(
                            UnlockEvent::EnemyTelegraph | UnlockEvent::EnemyAttack
                        )
                    ) {
                        Some(CueWaitKind::EnemyReactionWindow)
                    } else {
                        Some(CueWaitKind::ComboTrigger {
                            trigger,
                            source_slot: None,
                            source_program_index: None,
                        })
                    }
                }
                MoveBlock::NeedsDamagePool => Some(CueWaitKind::InflightDamageDrain),
                MoveBlock::RequiresOnFieldController
                | MoveBlock::DummyUnsupportedTrigger { .. } => None,
            };
            if block_cause.is_some() {
                return block_cause;
            }
        }
        let cue_cause = match cue_err {
            Some(MoveBlockReason::CueWaitInflightDamage) => Some(CueWaitKind::InflightDamageDrain),
            Some(MoveBlockReason::CueWaitFinalStrike) => Some(CueWaitKind::FinalStrikeUnlock {
                required_strikes: inst.cue_value.max(1),
            }),
            Some(MoveBlockReason::NeedsTargetState { state, min_stacks }) => {
                Some(CueWaitKind::TargetStacks {
                    state: *state,
                    target_stacks: min_stacks.unwrap_or(1),
                })
            }
            Some(MoveBlockReason::NeedsField { key }) => Some(CueWaitKind::FieldWindow {
                field_key: key.clone(),
            }),
            _ => None,
        };
        if cue_cause.is_some() {
            return cue_cause;
        }
        if !actor_ready {
            return Some(CueWaitKind::ActorAnimationLock);
        }
        if self.world.clock.elapsed_ms < self.ctx.next_input_ready_elapsed_ms {
            return Some(CueWaitKind::GlobalInputLock);
        }
        None
    }
    pub fn step_instruction(
        &mut self,
        prog_idx: usize,
        inst: &ProgramInstruction,
        move_scratch: &mut MoveList,
    ) -> bool {
        self.step_instruction_observed(prog_idx, inst, move_scratch, &mut NoopSink)
    }

    pub fn step_instruction_observed<S: SimSink>(
        &mut self,
        prog_idx: usize,
        inst: &ProgramInstruction,
        move_scratch: &mut MoveList,
        sink: &mut S,
    ) -> bool {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        self.last_derived_policy = None;

        let slot_idx = resolve_instruction_slot(
            squad,
            inst.slot,
            &inst.operator_id,
            |s| s.slot,
            |s| s.operator_id,
        );
        let past_horizon = horizon_combat_ms.is_some_and(|h| self.world.clock.combat_ms >= h);
        let key = inst.form_id.as_deref().unwrap_or("").trim();
        let explicit = matches!(
            inst.action,
            InstructionActionKind::Battle
                | InstructionActionKind::Combo
                | InstructionActionKind::Ultimate
        ) && !matches!(key, "" | "battle" | "combo" | "ult");
        let form = if explicit {
            slot_idx.and_then(|idx| squad[idx].kit.derived_form(key))
        } else {
            None
        };
        let unknown_form = explicit && form.is_none() && slot_idx.is_some() && !past_horizon;
        if past_horizon || slot_idx.is_none() || unknown_form {
            self.any_blocked = true;
            if unknown_form {
                self.button_press_count += 1;
            }
            if S::ENABLED {
                let reason = if unknown_form {
                    MoveBlockReason::DerivedUnavailable
                } else if past_horizon {
                    MoveBlockReason::HorizonExceeded
                } else {
                    MoveBlockReason::OperatorNotInSquad {
                        operator_id: inst.operator_id.to_owned(),
                    }
                };
                let slot = slot_idx.map_or(inst.slot, |i| squad[i].slot);
                self.emit_blocked(
                    prog_idx,
                    slot,
                    inst.action,
                    BlockedResolveInfo {
                        reason: Some(reason),
                        last_seen_key: None,
                        form_id: None,
                        wait_info: ResolvedWaitInfo {
                            started_elapsed_ms: self.world.clock.elapsed_ms,
                            started_combat_ms: self.world.clock.combat_ms,
                            controller_slot: self
                                .world
                                .formation_slot(self.world.current_controller_slot()),
                            reason: None,
                        },
                    },
                    unknown_form,
                    sink,
                );
            }
            return false;
        }
        let slot = slot_idx.unwrap() as u8;
        let request = StepRequest {
            command: inst
                .action
                .command(slot, form, inst.hold_kind, inst.hold_ms),
            cue: inst.cue,
            cue_value: inst.cue_value,
        };
        self.step_request_observed(prog_idx, &request, slot, move_scratch, sink)
    }

    pub(crate) fn step_request(
        &mut self,
        prog_idx: usize,
        inst: &StepRequest,
        move_scratch: &mut MoveList,
    ) -> bool {
        self.last_derived_policy = None;
        if self
            .ctx
            .horizon_combat_ms
            .is_some_and(|h| self.world.clock.combat_ms >= h)
        {
            self.any_blocked = true;
            return false;
        }
        self.step_request_observed(
            prog_idx,
            inst,
            self.world.current_controller_slot(),
            move_scratch,
            &mut NoopSink,
        )
    }

    fn step_request_observed<S: SimSink>(
        &mut self,
        prog_idx: usize,
        inst: &StepRequest,
        hold_slot: u8,
        move_scratch: &mut MoveList,
        sink: &mut S,
    ) -> bool {
        let squad = self.ctx.squad;
        let slot_idx = match inst.command {
            SimCommand::Wait(target) => {
                return self.step_hold_instruction(prog_idx, hold_slot as usize, target, sink);
            }
            SimCommand::Cast { slot, .. } => usize::from(slot),
            SimCommand::SwitchController { to_slot } => usize::from(to_slot),
        };
        match self.wait_and_resolve_move(slot_idx, inst, move_scratch, sink) {
            Err(blocked) => {
                self.any_blocked = true;
                self.button_press_count += 1;
                if S::ENABLED {
                    self.emit_blocked(
                        prog_idx,
                        squad[slot_idx].slot,
                        inst.command.action(),
                        blocked,
                        true,
                        sink,
                    );
                }
                false
            }
            Ok((mv, wait_info)) => {
                self.last_derived_policy = self
                    .form_policy(slot_idx, mv.mv.form)
                    .map(|p| (p.key, p.starts_chain));
                self.execute_resolved_move(prog_idx, slot_idx, mv, wait_info, sink);
                true
            }
        }
    }

    fn wait_and_resolve_move<S: SimSink>(
        &mut self,
        slot_idx: usize,
        inst: &StepRequest,
        move_scratch: &mut MoveList,
        sink: &mut S,
    ) -> Result<(MoveEntry, ResolvedWaitInfo), BlockedResolveInfo> {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        let trace_enabled = S::ENABLED;
        let baseline_fs = self.ctx.final_strikes_completed;
        let wait_started_el = self.world.clock.elapsed_ms;
        let wait_started_cb = self.world.clock.combat_ms;
        let wait_ctrl_fslot = self
            .world
            .formation_slot(self.world.current_controller_slot());
        let mut last_wait_cause: Option<CueWaitKind> = None;
        let mut actor_lock_only_since_cb: Option<u64> = None;
        let (button, form) = match inst.command {
            SimCommand::Cast { button, form, .. } => (button, form),
            SimCommand::SwitchController { .. } => {
                (ActionButton::Context, FormId::SWITCH_CONTROLLER)
            }
            SimCommand::Wait(_) => unreachable!("wait has no move"),
        };
        let max_wait_budget_ms: u64 = match button {
            ActionButton::Battle => 14_500,
            ActionButton::Combo => 12_000,
            ActionButton::Ultimate => 16_000,
            ActionButton::Context if form == FormId::SWITCH_CONTROLLER => 2_000,
            ActionButton::Context => 4_000,
        };
        let mut deadline_cb = horizon_combat_ms
            .map(|h| h.min(wait_started_cb + max_wait_budget_ms))
            .unwrap_or(wait_started_cb + max_wait_budget_ms);

        let chosen_move: Result<MoveEntry, Option<MoveBlockReason>>;
        let mut last_seen_key: Option<&'static str> = None;
        let mut max_fast_cap_ms: u64 = 0;
        let is_explicit_derived_battle = button == ActionButton::Battle && form != FormId::BATTLE;

        loop {
            self.ctx.fire_due_events_at_now(&mut self.world, sink);
            self.ctx.ensure_controller_attacking(&self.world);

            let now_cb = self.world.clock.combat_ms;
            // A takeover may start on a pending hit after the switch was queued.
            // Wait for its actual expiry, still respecting the scenario horizon.
            let waiting_for_control = form == FormId::SWITCH_CONTROLLER
                && slot_idx != usize::from(self.world.current_controller_slot())
                && inst.cue == CueConditionKind::OnReady;
            if waiting_for_control && let Some(until) = self.world.control_until_ms() {
                deadline_cb = deadline_cb.max(until.min(horizon_combat_ms.unwrap_or(u64::MAX)));
            }
            if horizon_combat_ms.is_some_and(|h| now_cb >= h) {
                chosen_move = Err(Some(MoveBlockReason::HorizonExceeded));
                break;
            }
            let input_ready = self.world.clock.elapsed_ms >= self.ctx.next_input_ready_elapsed_ms;
            let prelim_exec_slot = if form == FormId::PICKUP {
                self.world.current_controller_slot() as usize
            } else {
                slot_idx
            };
            let prelim_actor_ready =
                now_cb >= self.world.active_slots()[prelim_exec_slot].actor_busy_until_ms;

            let waiting_for_combat_event = button == ActionButton::Battle
                && !is_explicit_derived_battle
                && self.is_waiting_for_combat_event(inst, baseline_fs);
            let skip = (!input_ready || !prelim_actor_ready || waiting_for_combat_event)
                && now_cb < deadline_cb;
            // Only diagnostics need the blocked move during a mandatory wait.
            let entry = if !skip || S::ENABLED {
                find_matching_move(&self.world, &self.ctx, slot_idx, inst.command, move_scratch)
            } else {
                None
            };
            let mv_opt = entry.as_ref().map(|e| &e.mv);
            if trace_enabled && let Some(mv) = mv_opt {
                last_seen_key = Some(presentation(&self.world, squad, slot_idx, mv).action_key);
            }
            let exec_slot = if mv_opt.is_some_and(|m| m.tags.contains(StateTags::GROUND_FOOTWORK)) {
                self.world.current_controller_slot() as usize
            } else {
                slot_idx
            };
            let actor_ready = now_cb >= self.world.active_slots()[exec_slot].actor_busy_until_ms;
            let cue_err = if !skip || S::ENABLED {
                check_cue_condition(&self.world, &self.ctx, mv_opt, inst, baseline_fs)
            } else {
                None
            };

            if trace_enabled {
                update_actor_lock_wait_cause(
                    now_cb,
                    actor_ready,
                    mv_opt,
                    cue_err.as_ref(),
                    &mut actor_lock_only_since_cb,
                    &mut last_wait_cause,
                );
            }

            let mut wake_at = deadline_cb;
            if !skip && input_ready && actor_ready {
                if mv_opt.is_some_and(|m| m.disposition() == BlockDisposition::Ready)
                    && cue_err.is_none()
                {
                    let entry = entry.expect("matched move");
                    chosen_move = if squad[slot_idx].excluded_forms & entry.mv.form.local_bit() != 0
                    {
                        Err(Some(MoveBlockReason::DerivedUnavailable))
                    } else {
                        Ok(entry)
                    };
                    break;
                }
                if let Some(early_err) = self.evaluate_early_block(
                    EarlyBlockCtx {
                        slot_idx,
                        button,
                        form,
                        is_explicit_derived_battle,
                        waiting_for_control,
                        wait_started_cb,
                        now_cb,
                        deadline_cb,
                        trace_enabled,
                        inst,
                        mv_opt,
                        cue_err: cue_err.as_ref(),
                    },
                    &mut max_fast_cap_ms,
                    &mut wake_at,
                ) {
                    chosen_move = Err(early_err);
                    break;
                }
            }

            if trace_enabled
                && let Some(cause) = self.classify_wait_cause(
                    actor_ready,
                    slot_idx,
                    deadline_cb,
                    inst,
                    mv_opt,
                    cue_err.as_ref(),
                )
                && (is_substantive_wait_kind(&cause)
                    || (!last_wait_cause
                        .as_ref()
                        .is_some_and(is_substantive_wait_kind)
                        && (!matches!(cause, CueWaitKind::GlobalInputLock)
                            || last_wait_cause.is_none())))
            {
                last_wait_cause = Some(cause);
            }

            if skip
                && self
                    .ctx
                    .advance_to_next_event(&mut self.world, deadline_cb, sink)
            {
                continue;
            }
            let next_target = self.compute_next_wake_ms(
                slot_idx,
                exec_slot,
                button,
                actor_ready,
                waiting_for_control,
                now_cb,
                wake_at,
                mv_opt,
            );
            if !self
                .ctx
                .advance_to_next_event(&mut self.world, next_target, sink)
            {
                if mv_opt.is_some_and(|m| m.flags.contains(MoveFlags::SPENDS_ULT))
                    && self.world.effective_energy_milli(slot_idx)
                        < self.world.active_slots()[slot_idx].ult_cost_milli
                {
                    self.world.record_blocked_ult_attempt(slot_idx);
                }
                chosen_move = Err(if trace_enabled {
                    Some(
                        mv_opt
                            .and_then(|m| m.block.map(MoveBlock::to_reason))
                            .or(cue_err)
                            .unwrap_or(MoveBlockReason::WaitTimeout),
                    )
                } else {
                    None
                });
                break;
            }
        }
        let wait_info = ResolvedWaitInfo {
            started_elapsed_ms: wait_started_el,
            started_combat_ms: wait_started_cb,
            controller_slot: wait_ctrl_fslot,
            reason: last_wait_cause,
        };
        match chosen_move {
            Ok(mv) => Ok((mv, wait_info)),
            Err(reason) => Err(BlockedResolveInfo {
                reason,
                last_seen_key,
                form_id: form
                    .explicit()
                    .filter(|_| button != ActionButton::Context)
                    .map(|id| squad[slot_idx].kit.form_key(id)),
                wait_info,
            }),
        }
    }

    fn is_waiting_for_combat_event(&self, inst: &StepRequest, baseline_fs: u32) -> bool {
        match inst.cue {
            CueConditionKind::AfterFinalStrike => {
                self.ctx.final_strikes_completed < baseline_fs + u32::from(inst.cue_value.max(1))
            }
            CueConditionKind::AtInflictStacks => {
                self.world.target.primary.inflict_stacks < inst.cue_value.clamp(1, 4)
            }
            CueConditionKind::AtBreakStacks => {
                self.world.target.break_stacks < inst.cue_value.clamp(1, 4)
            }
            _ => false,
        }
    }

    fn evaluate_early_block(
        &mut self,
        ctx: EarlyBlockCtx<'_>,
        max_fast_cap_ms: &mut u64,
        wake_at: &mut u64,
    ) -> Option<Option<MoveBlockReason>> {
        let mk_err = |fallback: MoveBlockReason| -> Option<MoveBlockReason> {
            ctx.trace_enabled.then(|| {
                ctx.mv_opt
                    .and_then(|m| m.block.map(MoveBlock::to_reason))
                    .or_else(|| ctx.cue_err.cloned())
                    .unwrap_or(fallback)
            })
        };
        if ctx.inst.cue == CueConditionKind::Immediate {
            return Some(mk_err(MoveBlockReason::DerivedUnavailable));
        }

        let pending_active = self.ctx.has_pending_active_cues();
        let cur_block = ctx.mv_opt.and_then(|m| m.block);
        let stance_blocked_immediately = ((ctx.button == ActionButton::Context
            && (ctx.form != FormId::SWITCH_CONTROLLER
                || !pending_active && !ctx.waiting_for_control))
            || (ctx
                .mv_opt
                .is_some_and(|m| m.tags.contains(StateTags::TAKES_CONTROL))
                && self.world.control_tags().contains(StateTags::LOCK_SWITCH)
                && usize::from(self.world.current_controller_slot()) != ctx.slot_idx))
            && matches!(cur_block, Some(MoveBlock::AlreadyInStance { .. }));
        if stance_blocked_immediately {
            return Some(mk_err(MoveBlockReason::PrerequisiteNotMet));
        }

        if ctx.is_explicit_derived_battle && !pending_active {
            let waiting_sp_or_cd = matches!(
                ctx.mv_opt.map(SimMove::disposition),
                Some(BlockDisposition::Waitable(
                    UnlockEvent::TimeMs(_) | UnlockEvent::SpMilli(_)
                ))
            );
            if !waiting_sp_or_cd {
                let cap = ctx.wait_started_cb + 420;
                if ctx.now_cb >= cap {
                    return Some(mk_err(MoveBlockReason::PrerequisiteNotMet));
                }
                *wake_at = (*wake_at).min(ctx.now_cb + sample_wait_ms(cap - ctx.now_cb));
            }
        }

        let is_fast_capped_move = (ctx.button == ActionButton::Combo
            || matches!(ctx.form, FormId::PICKUP | FormId::PLUNGE))
            || ctx.mv_opt.is_some_and(SimMove::is_derived_ult);
        if is_fast_capped_move
            && !pending_active
            && self.check_combo_or_context_fast_cap(&ctx, max_fast_cap_ms, wake_at)
        {
            return Some(mk_err(MoveBlockReason::PrerequisiteNotMet));
        }

        if ctx
            .mv_opt
            .is_some_and(|m| m.flags.contains(MoveFlags::SPENDS_ULT))
            && !pending_active
            && matches!(cur_block, Some(MoveBlock::InsufficientEnergy { .. }))
            && !self
                .ctx
                .has_pending_tactical_energy(&self.world, ctx.slot_idx, ctx.deadline_cb)
        {
            self.world.record_blocked_ult_attempt(ctx.slot_idx);
            return Some(ctx.trace_enabled.then(|| {
                let sw = &self.world.active_slots()[ctx.slot_idx];
                let deficit = (sw.ult_cost_milli - sw.energy_milli) as f64 / 1000.0;
                let shown_deficit = ((deficit * 10.0).ceil() / 10.0).max(0.1);
                MoveBlockReason::InsufficientEnergy {
                    required: (sw.ult_cost_milli as f64) / 1000.0,
                    deficit: shown_deficit,
                }
            }));
        }

        None
    }

    fn check_combo_or_context_fast_cap(
        &self,
        ctx: &EarlyBlockCtx<'_>,
        max_fast_cap_ms: &mut u64,
        wake_at: &mut u64,
    ) -> bool {
        let squad = self.ctx.squad;
        let block = ctx.mv_opt.and_then(|m| m.block);
        let can_wait_for_event = (ctx.button == ActionButton::Combo
            && matches!(
                block,
                Some(
                    MoveBlock::SkillCooldown { .. }
                        | MoveBlock::StanceSwitchCooldown { .. }
                        | MoveBlock::ActorBusy { .. }
                )
            )
            && self
                .world
                .active_prompt_for_slot(ctx.slot_idx as u8)
                .is_some())
            || matches!(block, Some(MoveBlock::ActorBusy { .. }))
            || (self.world.target.conditions.enemy_attacks
                && matches!(
                    ctx.mv_opt.map(SimMove::disposition),
                    Some(BlockDisposition::Waitable(
                        UnlockEvent::EnemyTelegraph | UnlockEvent::EnemyAttack
                    ))
                ));
        if can_wait_for_event {
            return false;
        }

        let cue_waits_for_chain = if matches!(
            ctx.inst.cue,
            CueConditionKind::AfterFinalStrike
                | CueConditionKind::AtInflictStacks
                | CueConditionKind::AtBreakStacks
        ) {
            ctx.inst.cue_value.max(1)
        } else {
            0
        };
        let indirect_fs = match (ctx.button, block) {
            (ActionButton::Combo, Some(MoveBlock::MissingComboPrompt { trigger, .. }))
                if self
                    .world
                    .controller_final_strike_can_trigger(squad, trigger) =>
            {
                1
            }
            (ActionButton::Combo, Some(MoveBlock::NeedsTargetState { .. }))
                if self.world.controller_final_strike_can_trigger(
                    squad,
                    squad[ctx.slot_idx].kit.combo_trigger(),
                ) =>
            {
                1
            }
            _ => 0,
        };
        let fs_remaining = match ctx.mv_opt.map(SimMove::disposition) {
            Some(BlockDisposition::Waitable(UnlockEvent::FinalStrikes(n))) => n,
            _ => 0,
        }
        .max(cue_waits_for_chain)
        .max(indirect_fs);
        let fast_cap_ms = if fs_remaining > 0 {
            (fs_remaining.clamp(1, 3) as u64) * 4_500
        } else if matches!(block, Some(MoveBlock::NeedsPriorState { .. })) {
            1_200
        } else {
            250
        };
        *max_fast_cap_ms = (*max_fast_cap_ms).max(fast_cap_ms);
        if ctx.now_cb >= ctx.wait_started_cb + *max_fast_cap_ms {
            return true;
        }
        *wake_at = (*wake_at)
            .min(ctx.now_cb + sample_wait_ms(ctx.wait_started_cb + *max_fast_cap_ms - ctx.now_cb));
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_next_wake_ms(
        &self,
        slot_idx: usize,
        exec_slot: usize,
        button: ActionButton,
        actor_ready: bool,
        waiting_for_control: bool,
        now_cb: u64,
        mut wake_at: u64,
        mv_opt: Option<&SimMove>,
    ) -> u64 {
        let mut wake_after = match mv_opt.and_then(|m| m.block) {
            Some(MoveBlock::InsufficientSp { required_milli }) => {
                let deficit = (required_milli - self.world.sp_milli).max(1) as u64;
                sample_wait_ms(deficit.div_ceil(NATURAL_SP_PER_COMBAT_MS as u64))
            }
            Some(
                MoveBlock::SkillCooldown {
                    remain_combat_ms, ..
                }
                | MoveBlock::StanceSwitchCooldown { remain_combat_ms }
                | MoveBlock::ActorBusy { remain_combat_ms },
            ) => sample_wait_ms(remain_combat_ms.max(1)),
            // A form can change when a kit-local timer expires.
            Some(MoveBlock::AlreadyInStance { .. }) if waiting_for_control => u64::MAX,
            Some(MoveBlock::AlreadyInStance { .. } | MoveBlock::NeedsPriorState { .. }) => 50,
            None if mv_opt.is_none() => 50,
            _ => u64::MAX,
        };
        if !actor_ready {
            let busy_rem = self.world.active_slots()[exec_slot]
                .actor_busy_until_ms
                .saturating_sub(now_cb);
            if busy_rem > 0 {
                wake_after = wake_after.min(sample_wait_ms(busy_rem));
            }
        }
        // An expired prompt can make the combo's fast cap binding
        // while the skill is still on cooldown.
        if button == ActionButton::Combo
            && let Some(prompt) = self.world.active_prompt_for_slot(slot_idx as u8)
        {
            wake_at = wake_at.min(now_cb + sample_wait_ms(prompt.remain_combat_ms.max(1)));
        }
        wake_at.min(now_cb.saturating_add(wake_after))
    }

    fn emit_blocked(
        &self,
        prog_idx: usize,
        slot: u8,
        action: InstructionActionKind,
        blocked: BlockedResolveInfo,
        pressed: bool,
        sink: &mut impl SimSink,
    ) {
        let ctrl = self
            .world
            .formation_slot(self.world.current_controller_slot());
        let wait = blocked.wait_info;
        let squad = self.ctx.squad;
        let sp = self.world.sp_milli as f64 / 1000.0;
        let presentation = MovePresentation {
            action_key: blocked
                .last_seen_key
                .unwrap_or_else(|| default_action_key(action)),
            ..MovePresentation::default()
        };
        sink.emit(SimEvent::StepStarted(Box::new(StepStart {
            program_index: prog_idx,
            press_number: pressed.then_some(self.button_press_count),
            slot,
            action,
            form_id: blocked.form_id,
            presentation,
            wait_start: DualClock {
                elapsed_ms: wait.started_elapsed_ms,
                combat_ms: wait.started_combat_ms,
            },
            wait_controller_slot: wait.controller_slot,
            wait_reason: wait.reason,
            press: self.world.clock,
            sp_before: sp,
            sp_cost: 0.0,
            is_off_field: false,
            controller_slot: ctrl,
            consumed_link_stacks: 0,
            occupy_slot: slot,
            footwork_ms: None,
        })));
        sink.emit(SimEvent::StepFinished(Box::new(StepEnd {
            program_index: prog_idx,
            release: self.world.clock,
            cinematic_ms: 0,
            sp_after: sp,
            ult_pct_after: snapshot_ult_pct(&self.world, squad),
            controller_slot: ctrl,
            active_stance_owner_slot: (0..squad.len()).find_map(|i| {
                self.world
                    .active_stance_until_ms(i, squad)
                    .map(|_| squad[i].slot)
            }),
            blocked_reason: blocked.reason,
            covered_buffs: Vec::new(),
            enemy_badges: if sink.wants_step_details() {
                snapshot_enemy_badges(&self.world)
            } else {
                Vec::new()
            },
        })));
        self.world.emit_step_snapshot(squad, sink, prog_idx);
    }

    fn execute_resolved_move<S: SimSink>(
        &mut self,
        prog_idx: usize,
        slot_idx: usize,
        entry: MoveEntry,
        mut wait_info: ResolvedWaitInfo,
        sink: &mut S,
    ) {
        let squad = self.ctx.squad;
        let mv = entry.mv;
        let display = S::ENABLED.then(|| presentation(&self.world, squad, slot_idx, &mv));
        let press = self.apply_move_press_state(slot_idx, &mv, &mut wait_info, sink);

        let prev = sink.replace_source(Source {
            program_index: Some(prog_idx),
            press_slot: Some(slot_idx as u8),
        });
        if S::ENABLED {
            self.emit_step_started_trace(
                prog_idx,
                slot_idx,
                &mv,
                display.as_ref().unwrap(),
                wait_info,
                &press,
                sink,
            );
        }
        if matches!(
            press.cast_kind,
            HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
        ) {
            on_skill_cast_start(&mut self.world, slot_idx, squad, press.cast_kind, sink);
        }
        if press.cast_kind == HitSkillKind::Combo {
            self.world.active_slots_mut()[slot_idx].combo_hit_pending = true;
        }

        self.ctx.check_tactical_items(&mut self.world);
        if self
            .world
            .apply_cinematic_stop(u32::from(mv.cinematic_ms))
            .is_some()
            && S::ENABLED
        {
            for i in 0..squad.len() {
                self.world.emit_combo_prompt_ready_update(squad, i, sink);
            }
        }

        self.schedule_move_cues(prog_idx, slot_idx, entry, &press, sink);

        sink.replace_source(prev);
        self.ctx.ensure_controller_attacking(&self.world);
        if S::ENABLED {
            self.emit_step_finished_trace(
                prog_idx,
                slot_idx,
                &mv,
                display.expect("traced move"),
                &press,
                sink,
            );
        }
    }

    fn apply_move_press_state<S: SimSink>(
        &mut self,
        slot_idx: usize,
        mv: &SimMove,
        wait_info: &mut ResolvedWaitInfo,
        sink: &mut S,
    ) -> MovePressState {
        let squad = self.ctx.squad;
        self.button_press_count += 1;
        let press_cb = self.world.clock.combat_ms;
        let sp_before = (self.world.sp_milli as f64) / 1000.0;
        let ctrl_before_dense = self.world.current_controller_slot();
        let ctrl_before_fslot = self.world.formation_slot(ctrl_before_dense);
        let is_ctrl = ctrl_before_dense as usize == slot_idx;
        let is_footwork = mv.tags.contains(StateTags::GROUND_FOOTWORK);
        let occupy_slot_idx = if is_footwork {
            ctrl_before_dense as usize
        } else {
            slot_idx
        };
        let switching = mv.button == ActionButton::Context && mv.form == FormId::SWITCH_CONTROLLER;
        let is_off_field =
            !switching && !is_footwork && !is_ctrl && mv.tags.contains(StateTags::ALLOW_OFF_FIELD);

        if switching {
            self.ctx.cancel_controller_swing(true);
            self.world.base_controller_slot = slot_idx as u8;
            self.world.controller_switch_ready_ms = (press_cb
                + u64::from(CONTROLLER_SWITCH_COOLDOWN_MS))
            .min(u64::from(u32::MAX)) as u32;
        } else if is_footwork {
            self.ctx.cancel_controller_swing(true);
        } else if is_ctrl && !mv.tags.contains(StateTags::CONTINUE_SWING) {
            self.ctx
                .cancel_controller_swing(!mv.tags.contains(StateTags::PRESERVE_CHAIN));
        }

        let cost = i64::from(mv.sp_cost_milli.max(0));
        let convertible_sp = self.world.spend_sp(cost);
        if cost > 0 {
            let my_elem = squad[slot_idx].panel.report.element;
            if let Some(pos) = self.world.sp_coupons.iter().position(|c| {
                c.expires_combat_ms > press_cb
                    && (c.elem_mask & (1u8 << my_elem.idx())) != 0
                    && cost >= c.min_cost_milli
            }) {
                let coupon = self.world.sp_coupons.remove(pos);
                self.world.refund_sp(coupon.refund_milli.min(cost));
            }
        }

        if mv.flags.contains(MoveFlags::SPENDS_ULT) {
            self.world.spend_ult_energy(slot_idx);
            self.world.active_slots_mut()[slot_idx].ult_cd_until_ms =
                press_cb + u64::from(mv.cd_ms);
        }
        let consumed_prompt = if mv.flags.contains(MoveFlags::CONSUMES_COMBO_PROMPT) {
            let competing = self.competing_ready_combo_mask(slot_idx);
            if competing != 0 {
                self.world
                    .combo_precedence
                    .record_choice(slot_idx, competing);
            }
            self.world
                .consume_one_prompt_instance_for_slot(slot_idx as u8)
        } else {
            None
        };
        sink.on_cast(
            self.state_tags(slot_idx),
            consumed_prompt.and_then(|p| p.source_program_index()),
        );
        let combo_source_slot = consumed_prompt
            .and_then(|p| p.source_slot())
            .map(|source| self.world.formation_slot(source));
        if let Some(p) = consumed_prompt
            && matches!(wait_info.reason, Some(CueWaitKind::ComboTrigger { .. }))
        {
            wait_info.reason = Some(CueWaitKind::ComboTrigger {
                trigger: p.trigger,
                source_slot: combo_source_slot,
                source_program_index: p.source_program_index(),
            });
        }

        if mv.button == ActionButton::Combo && mv.cd_ms > 0 {
            let cdr = squad[slot_idx].panel.report.combo_cd_reduction;
            let eff_ms = (f64::from(mv.cd_ms) * (1.0 - cdr).max(0.1)).round();
            self.world.active_slots_mut()[slot_idx].combo_cd_work_remain_x100 =
                (eff_ms * 100.0).round() as u64;
        }

        let cast_kind = match if mv.flags.contains(MoveFlags::COUNTS_AS_COMBO) {
            ActionButton::Combo
        } else {
            mv.button
        } {
            ActionButton::Battle => {
                self.world.active_slots_mut()[slot_idx].stats.battle_casts += 1;
                HitSkillKind::Battle
            }
            ActionButton::Combo => {
                self.world.active_slots_mut()[slot_idx].stats.combo_casts += 1;
                HitSkillKind::Combo
            }
            ActionButton::Ultimate => {
                if mv.flags.contains(MoveFlags::SPENDS_ULT) {
                    self.world.active_slots_mut()[slot_idx].stats.ult_casts += 1;
                }
                HitSkillKind::Ultimate
            }
            ActionButton::Context if switching => HitSkillKind::Other,
            ActionButton::Context => {
                if mv.form == FormId::PLUNGE {
                    self.world.active_slots_mut()[slot_idx].stats.plunge_casts += 1;
                }
                HitSkillKind::Attack
            }
        };
        let cast = CastContext::begin(
            &mut self.world,
            slot_idx as u8,
            cast_kind,
            squad[slot_idx].panel.weapon_passive,
        );
        let footwork_ms = self.world.target.conditions.effective_pickup_footwork_ms();
        let occupy_cb = if is_footwork {
            u64::from(footwork_ms)
        } else {
            u64::from(mv.occupy_ms)
        };
        MovePressState {
            press_cb,
            sp_before,
            ctrl_before_fslot,
            is_footwork,
            occupy_slot_idx,
            switching,
            is_off_field,
            convertible_sp,
            consumed_prompt,
            combo_source_slot,
            cast_kind,
            cast,
            footwork_ms,
            occupy_cb,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_step_started_trace<S: SimSink>(
        &self,
        prog_idx: usize,
        slot_idx: usize,
        mv: &SimMove,
        display: &MovePresentation,
        wait_info: ResolvedWaitInfo,
        press: &MovePressState,
        sink: &mut S,
    ) {
        let squad = self.ctx.squad;
        let slot = squad[slot_idx].slot;
        sink.emit(SimEvent::StepStarted(Box::new(StepStart {
            program_index: prog_idx,
            press_number: Some(self.button_press_count),
            slot,
            action: mv.action(),
            form_id: Some(move_key(&squad[slot_idx], mv)),
            presentation: *display,
            wait_start: DualClock {
                elapsed_ms: wait_info.started_elapsed_ms,
                combat_ms: wait_info.started_combat_ms,
            },
            wait_controller_slot: wait_info.controller_slot,
            wait_reason: wait_info.reason,
            press: self.world.clock,
            sp_before: press.sp_before,
            sp_cost: mv.sp_cost_milli as f64 / 1000.0,
            is_off_field: press.is_off_field,
            controller_slot: press.ctrl_before_fslot,
            consumed_link_stacks: press.cast.link_stacks,
            occupy_slot: squad[press.occupy_slot_idx].slot,
            footwork_ms: press.is_footwork.then_some(press.footwork_ms),
        })));
        if press.switching {
            sink.emit(SimEvent::ControllerChanged {
                program_index: Some(prog_idx),
                from_slot: press.ctrl_before_fslot,
                to_slot: slot,
                kind: ControllerSpanKind::ManualSwitch,
                clock: self.world.clock,
                forced_until_ms: None,
            });
        }
        if press.cast.link_stacks > 0 {
            sink.status(
                self.world.clock,
                slot,
                StatusChangeKind::BuffClosed {
                    key: "link",
                    owner: None,
                },
            );
        }
        if let Some((key, _)) = press.cast.bonus {
            sink.status(
                self.world.clock,
                slot,
                StatusChangeKind::BuffClosed {
                    key,
                    owner: Some(slot),
                },
            );
        }
    }

    fn schedule_move_cues<S: SimSink>(
        &mut self,
        prog_idx: usize,
        slot_idx: usize,
        entry: MoveEntry,
        press: &MovePressState,
        sink: &mut S,
    ) {
        let mv = entry.mv;
        if mv.tags.contains(StateTags::GUARDING) {
            sink.defense(
                self.world.clock,
                self.ctx.squad[slot_idx].slot,
                DefenseSupportKind::Guarded {
                    window_combat_ms: press.occupy_cb as u32,
                },
            );
            self.ctx.guard_until_ms[slot_idx] = press.press_cb + press.occupy_cb;
            self.ctx.counters.retain(|(i, _)| *i != slot_idx);
            if let Some(cue) = entry.counter {
                self.ctx.counters.push((
                    slot_idx,
                    EventPayload::OperatorCue {
                        press_slot: Some(slot_idx as u8),
                        slot: slot_idx as u8,
                        cue,
                        program_index: Some(prog_idx),
                        cast: press.cast,
                        opens_damage_pool: false,
                        pending_sp_convert_milli: 0,
                        drains_tail: true,
                        named_timer: None,
                    },
                ));
            }
        }
        self.world.active_slots_mut()[press.occupy_slot_idx].actor_busy_until_ms =
            press.press_cb + press.occupy_cb;
        self.ctx.next_input_ready_elapsed_ms =
            self.world.clock.elapsed_ms + u64::from(mv.input_lock_ms);

        if mv.form == FormId::PLUNGE {
            self.ctx.push_event(
                press.press_cb + 360,
                10,
                EventPayload::PlungeHit {
                    slot: slot_idx as u8,
                    program_index: Some(prog_idx),
                },
            );
        } else {
            let footwork_hit_off = if press.footwork_ms <= 150 {
                press.footwork_ms / 2
            } else {
                press.footwork_ms - 150
            };
            for (cidx, (off_ms, cue)) in entry.cues.into_iter().enumerate() {
                let eff_off_ms = if press.is_footwork {
                    footwork_hit_off
                } else {
                    off_ms
                };
                self.ctx.push_event(
                    press.press_cb + u64::from(eff_off_ms),
                    10,
                    EventPayload::OperatorCue {
                        press_slot: Some(slot_idx as u8),
                        slot: slot_idx as u8,
                        cue,
                        program_index: Some(prog_idx),
                        cast: press.cast,
                        opens_damage_pool: mv.flags.contains(MoveFlags::OPENS_DAMAGE_POOL)
                            && cidx == 0,
                        pending_sp_convert_milli: if cidx == 0 { press.convertible_sp } else { 0 },
                        drains_tail: true,
                        named_timer: None,
                    },
                );
            }
        }
    }

    fn emit_step_finished_trace<S: SimSink>(
        &self,
        prog_idx: usize,
        slot_idx: usize,
        mv: &SimMove,
        display: MovePresentation,
        press: &MovePressState,
        sink: &mut S,
    ) {
        let squad = self.ctx.squad;
        let controller_slot_after = if mv.tags.contains(StateTags::TAKES_CONTROL) {
            squad[slot_idx].slot
        } else {
            self.world
                .formation_slot(self.world.current_controller_slot())
        };
        let active_stance_owner_slot = if mv.tags.contains(StateTags::ENHANCED_BASIC) {
            Some(squad[slot_idx].slot)
        } else {
            (0..squad.len()).find_map(|i| {
                self.world
                    .active_stance_until_ms(i, squad)
                    .map(|_| squad[i].slot)
            })
        };

        let linkage = if let Some(p) = press.consumed_prompt {
            Some(CueLinkageKind::ComboFromTrigger {
                trigger: p.trigger,
                source_slot: press.combo_source_slot,
                source_program_index: p.source_program_index(),
                trigger_event_seq: p.trigger_seq(),
            })
        } else if mv.form == FormId::PLUNGE {
            self.world
                .active_fields
                .iter()
                .find(|f| f.consume_on_plunge && f.expires_combat_ms > press.press_cb)
                .or_else(|| {
                    self.world
                        .active_fields
                        .iter()
                        .find(|f| f.expires_combat_ms > press.press_cb)
                })
                .map(|f| CueLinkageKind::FieldInteraction {
                    field_key: f.key.to_string(),
                    field_owner_slot: self.world.formation_slot(f.owner_slot),
                    field_program_index: None,
                    remain_combat_ms: (f.expires_combat_ms - press.press_cb)
                        .min(u64::from(u32::MAX)) as u32,
                })
        } else if display.followup_window_key.is_some()
            || mv.form == FormId::PICKUP
            || self.last_derived_policy.is_some_and(|(_, starts)| !starts)
        {
            Some(CueLinkageKind::DerivedFollowUp {
                parent_program_index: None,
                window_key: if sink.wants_step_details() {
                    display
                        .followup_window_key
                        .unwrap_or_else(|| move_key(&squad[slot_idx], mv))
                        .into()
                } else {
                    String::new()
                },
                is_precise_timing: mv.precise_subwindow_ms.is_some(),
                window_remain_ms: display.window_remain_ms,
            })
        } else if mv.button == ActionButton::Combo {
            Some(CueLinkageKind::ComboFromTrigger {
                trigger: squad[slot_idx].kit.combo_trigger(),
                source_slot: None,
                source_program_index: None,
                trigger_event_seq: u32::from(self.world.next_combo_trigger_seq.max(1)),
            })
        } else {
            None
        };

        if let Some(kind) = linkage {
            sink.emit(SimEvent::CausalLinkRecorded {
                consumer_program_index: prog_idx,
                kind,
            });
        }
        let details = sink.wants_step_details();
        sink.emit(SimEvent::StepFinished(Box::new(StepEnd {
            program_index: prog_idx,
            release: DualClock {
                elapsed_ms: self.world.clock.elapsed_ms + press.occupy_cb,
                combat_ms: press.press_cb + press.occupy_cb,
            },
            cinematic_ms: u32::from(mv.cinematic_ms),
            sp_after: self.world.sp_milli as f64 / 1000.0,
            ult_pct_after: snapshot_ult_pct(&self.world, squad),
            controller_slot: controller_slot_after,
            active_stance_owner_slot,
            blocked_reason: None,
            covered_buffs: if details {
                snapshot_covered_buffs(
                    &self.world,
                    slot_idx as u8,
                    squad[slot_idx].panel.report.element,
                )
            } else {
                Vec::new()
            },
            enemy_badges: if details {
                snapshot_enemy_badges(&self.world)
            } else {
                Vec::new()
            },
        })));
        self.world.emit_step_snapshot(squad, sink, prog_idx);
    }
}

struct EarlyBlockCtx<'a> {
    slot_idx: usize,
    button: ActionButton,
    form: FormId,
    is_explicit_derived_battle: bool,
    waiting_for_control: bool,
    wait_started_cb: u64,
    now_cb: u64,
    deadline_cb: u64,
    trace_enabled: bool,
    inst: &'a StepRequest,
    mv_opt: Option<&'a SimMove>,
    cue_err: Option<&'a MoveBlockReason>,
}

struct MovePressState {
    press_cb: u64,
    sp_before: f64,
    ctrl_before_fslot: u8,
    is_footwork: bool,
    occupy_slot_idx: usize,
    switching: bool,
    is_off_field: bool,
    convertible_sp: i64,
    consumed_prompt: Option<crate::engine::world::ComboOpportunityInstance>,
    combo_source_slot: Option<u8>,
    cast_kind: HitSkillKind,
    cast: CastContext,
    footwork_ms: u32,
    occupy_cb: u64,
}

fn update_actor_lock_wait_cause(
    now_cb: u64,
    actor_ready: bool,
    mv_opt: Option<&SimMove>,
    cue_err: Option<&MoveBlockReason>,
    actor_lock_only_since_cb: &mut Option<u64>,
    last_wait_cause: &mut Option<CueWaitKind>,
) {
    let has_substantive_block = !mv_opt
        .is_some_and(|m| matches!(m.block, None | Some(MoveBlock::ActorBusy { .. })))
        || cue_err.is_some();
    if has_substantive_block {
        *actor_lock_only_since_cb = None;
    } else if !actor_ready {
        let since_cb = *actor_lock_only_since_cb.get_or_insert(now_cb);
        if now_cb.saturating_sub(since_cb) > 150 {
            *last_wait_cause = Some(CueWaitKind::ActorAnimationLock);
        }
    } else if let Some(since_cb) = actor_lock_only_since_cb.take()
        && now_cb.saturating_sub(since_cb) > 150
    {
        *last_wait_cause = Some(CueWaitKind::ActorAnimationLock);
    }
}

impl SimStepper<'_> {
    pub fn form_policy(&self, slot: usize, form: FormId) -> Option<DerivedPolicyFormMeta> {
        if form == FormId::PLUNGE {
            return self
                .world
                .plunge_policy_key()
                .map(DerivedPolicyFormMeta::start);
        }
        self.squad()[slot].kit.form_policy(
            &self.world.active_slots()[slot].local_state,
            self.world.clock.combat_ms,
            form,
        )
    }

    pub fn state_tags(&self, slot: usize) -> StateTags {
        self.world.slot_state_tags(slot, self.squad())
            | self.ctx.guard_tags(slot, self.world.clock.combat_ms)
    }
}
