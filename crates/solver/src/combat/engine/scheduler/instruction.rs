use crate::combat::api::{
    ActorActionSpan, CinematicSpan, ComboTriggerKind, ControllerSpanKind, CueConditionKind,
    CueLinkageKind, CueWaitKind, HoldKind, InstructionActionKind, MoveBlockReason,
    ProgramInstruction, StanceWindowKind, StanceWindowSpan, TargetStateReq,
};
use crate::combat::engine::observers::{ExecutedCueRecord, PendingPlayerOpSpec, SimObservers};
use crate::combat::engine::reactions::on_skill_cast_start;
use crate::combat::engine::world::{
    CastContext, NATURAL_SP_PER_COMBAT_MS, SquadSlotStatic, WorldState,
};
use crate::combat::operators::{
    HitSkillKind, InlineCues, MoveBlock, MoveDescriptor, MoveExecutionLocus, MoveList,
    MoveTacticalRole, resolve_instruction_slot,
};

use super::hold::{snapshot_covered_buffs, snapshot_enemy_badges, snapshot_ult_pct};
use super::stepper::{EventPayload, SchedulerCtx, SimStepper};

pub(crate) struct StepRequest<'a> {
    pub slot: u8,
    pub operator_id: &'a str,
    pub action: InstructionActionKind,
    pub form_id: Option<&'a str>,
    pub cue: CueConditionKind,
    pub cue_value: u8,
    pub hold_kind: Option<HoldKind>,
    pub hold_ms: Option<u32>,
}

impl<'a> From<&'a ProgramInstruction> for StepRequest<'a> {
    fn from(inst: &'a ProgramInstruction) -> Self {
        Self {
            slot: inst.slot,
            operator_id: &inst.operator_id,
            action: inst.action,
            form_id: inst.form_id.as_deref(),
            cue: inst.cue,
            cue_value: inst.cue_value,
            hold_kind: inst.hold_kind,
            hold_ms: inst.hold_ms,
        }
    }
}

pub const CONTROLLER_SWITCH_COOLDOWN_MS: u32 = 1_000;

pub fn make_switch_controller_move_descriptor(
    world: &WorldState,
    slot_idx: usize,
) -> MoveDescriptor {
    let cur_ctrl = world.current_controller_slot() as usize;
    let lock_rem = world.forced_controller_lock_remain_ms();
    let cd_rem = world.controller_switch_cd_remain_ms();
    let block = if cur_ctrl == slot_idx {
        Some(MoveBlock::AlreadyInStance {
            key: "active_controller",
        })
    } else if lock_rem > 0 {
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

    MoveDescriptor {
        action: InstructionActionKind::SwitchController,
        form_id: "switch_controller",
        form_aliases: &[],
        action_key: "switch_controller",
        variant_key: None,
        icon_kind: "switch_controller",
        cue_hint_key: "switch_controller",
        visual_tag: "",
        elem_hint: None,
        sp_cost_milli: 0,
        spends_ult_energy: false,
        fuels_charge_loop: false,
        consumes_combo_prompt: false,
        starts_combo_cd_ms: None,
        starts_ult_cd_ms: None,
        can_off_field: false,
        preserves_controller_chain: false,
        continues_controller_swing: false,
        cinematic_stop_ms: 0,
        actor_occupy_combat_ms: 240,
        input_lock_elapsed_ms: 170,
        derived_policy_key: None,
        ergonomics_cost: 6,
        consumes_team_reaction_for_self: false,
        is_armed_payoff: false,
        waits_for_inflight_damage: false,
        opens_damage_pool: false,
        guards_controller: false,
        counter: None,
        counts_as_combo: false,
        execution_locus: MoveExecutionLocus::Caster,
        opens_enhanced_stance: None,
        opens_aerial_volley: None,
        channeled_duration_ms: None,
        opens_final_strike_window: None,
        is_precise_followup: false,
        followup_window: None,
        followup_parent_action: None,
        followup_parent_form: None,
        tactical_role: MoveTacticalRole::Normal,
        block,
        cues: InlineCues::empty(),
    }
}

pub fn make_plunge_move_descriptor(world: &WorldState, slot_idx: usize) -> MoveDescriptor {
    let is_ctrl = world.current_controller_slot() as usize == slot_idx;
    let has_plunge_field = world.has_plunge_field();
    let busy_rem = world.active_slots()[slot_idx]
        .actor_busy_until_ms
        .saturating_sub(world.clock.combat_ms);
    let block = if !is_ctrl {
        Some(MoveBlock::RequiresOnFieldController)
    } else if !has_plunge_field {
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

    MoveDescriptor {
        action: InstructionActionKind::Plunge,
        form_id: "plunge",
        form_aliases: &[],
        action_key: "plunge",
        variant_key: None,
        icon_kind: "plunge",
        cue_hint_key: "plunge_field",
        visual_tag: "",
        elem_hint: None,
        sp_cost_milli: 0,
        spends_ult_energy: false,
        fuels_charge_loop: false,
        consumes_combo_prompt: false,
        starts_combo_cd_ms: None,
        starts_ult_cd_ms: None,
        can_off_field: false,
        preserves_controller_chain: false,
        continues_controller_swing: false,
        cinematic_stop_ms: 0,
        actor_occupy_combat_ms: 820,
        input_lock_elapsed_ms: 170,
        derived_policy_key: world.plunge_policy_key(),
        ergonomics_cost: 6,
        consumes_team_reaction_for_self: false,
        is_armed_payoff: false,
        waits_for_inflight_damage: false,
        opens_damage_pool: false,
        guards_controller: false,
        counter: None,
        counts_as_combo: false,
        execution_locus: MoveExecutionLocus::Caster,
        opens_enhanced_stance: None,
        opens_aerial_volley: None,
        channeled_duration_ms: None,
        opens_final_strike_window: None,
        is_precise_followup: false,
        followup_window: None,
        followup_parent_action: None,
        followup_parent_form: None,
        tactical_role: MoveTacticalRole::Normal,
        block,
        cues: InlineCues::empty(),
    }
}

pub(super) fn resolve_plunge_stance_block_key(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
) -> &'static str {
    world
        .slot_active_enhanced_stance(slot_idx, squad)
        .map(|(k, _, _)| k)
        .or_else(|| {
            squad[slot_idx].kit.blocks_ground_footwork(
                &world.active_slots()[slot_idx].local_state,
                world.clock.combat_ms,
            )
        })
        .unwrap_or("active_stance")
}

pub(super) fn apply_world_move_blocks(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    list: &mut MoveList,
) {
    let now = world.clock.combat_ms;
    let other_forced_lock = world
        .forced_controller
        .is_some_and(|(fc, until)| until > now && usize::from(fc) != slot_idx);
    let ctrl_idx = usize::from(world.current_controller_slot());
    let footwork_block_key = squad.get(ctrl_idx).and_then(|s| {
        s.kit
            .blocks_ground_footwork(&world.active_slots()[ctrl_idx].local_state, now)
    });
    if !other_forced_lock && footwork_block_key.is_none() {
        return;
    }
    for mv in &mut list.items {
        if other_forced_lock && mv.takes_forced_control() {
            mv.block = Some(MoveBlock::AlreadyInStance {
                key: "forced_controller_lock",
            });
        } else if mv.execution_locus == MoveExecutionLocus::ActiveControllerFootwork
            && let Some(key) = footwork_block_key
        {
            mv.block = Some(MoveBlock::AlreadyInStance { key });
        }
    }
}

fn find_matching_move(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    inst: &StepRequest<'_>,
    list: &mut MoveList,
) -> Option<MoveDescriptor> {
    if inst.action == InstructionActionKind::Plunge {
        let mut desc = make_plunge_move_descriptor(world, slot_idx);
        if !matches!(
            desc.block,
            Some(MoveBlock::RequiresOnFieldController | MoveBlock::NeedsField { .. })
        ) && squad[slot_idx].kit.blocks_plunge(
            &world.active_slots()[slot_idx].local_state,
            world.clock.combat_ms,
        ) {
            let key = resolve_plunge_stance_block_key(world, squad, slot_idx);
            desc.block = Some(MoveBlock::AlreadyInStance { key });
        }
        return Some(desc);
    }
    if inst.action == InstructionActionKind::SwitchController {
        return Some(make_switch_controller_move_descriptor(world, slot_idx));
    }

    list.items.clear();
    let view = world.make_world_view(slot_idx, squad);
    squad[slot_idx]
        .kit
        .describe_moves(&world.active_slots()[slot_idx].local_state, view, list);
    apply_world_move_blocks(world, squad, slot_idx, list);

    let raw_form = inst.form_id.unwrap_or("").trim();
    let is_explicit_derived =
        !raw_form.is_empty() && !matches!(raw_form, "battle" | "combo" | "ult");
    if is_explicit_derived {
        return list.items.iter().copied().find(|m| {
            m.action == inst.action && (m.form_id == raw_form || m.form_aliases.contains(&raw_form))
        });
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
    inst: &StepRequest<'_>,
    baseline_final_strikes: u32,
    list: &mut MoveList,
) -> Option<MoveBlockReason> {
    match inst.cue {
        CueConditionKind::OnReady => {
            if mv_opt.is_some_and(|m| m.waits_for_inflight_damage) && ctx.has_pending_active_cues()
            {
                Some(MoveBlockReason::CueWaitInflightDamage)
            } else {
                None
            }
        }
        CueConditionKind::Immediate => None,
        CueConditionKind::AfterP2Open => {
            if slot_has_unblocked_ult_p2(world, ctx.squad, slot_idx, list) {
                None
            } else {
                Some(MoveBlockReason::CueWaitUltP2Open)
            }
        }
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
        InstructionActionKind::UltimateP2 => "ultimate_p2",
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
    fn classify_wait_cause(
        &self,
        actor_ready: bool,
        slot_idx: usize,
        deadline_cb: u64,
        inst: &StepRequest<'_>,
        mv_opt: Option<&MoveDescriptor>,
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
                    stance_key: mv_opt.map_or("stance", |m| m.form_id).to_string(),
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
                    if inst.action == InstructionActionKind::Combo {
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
                        trigger,
                        ComboTriggerKind::ReactiveEnemyCharge
                            | ComboTriggerKind::ReactiveAllyHit
                            | ComboTriggerKind::ReactiveEnemyAttack
                            | ComboTriggerKind::ReactiveAllyLowHp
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
            Some(MoveBlockReason::CueWaitUltP2Open) => Some(CueWaitKind::StanceLockout {
                stance_key: "ult_p2".to_string(),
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
        self.step_instruction_observed(prog_idx, inst, move_scratch, &mut SimObservers::none())
    }

    pub fn step_instruction_observed(
        &mut self,
        prog_idx: usize,
        inst: &ProgramInstruction,
        move_scratch: &mut MoveList,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        self.step_request_observed(prog_idx, &inst.into(), move_scratch, observers)
    }

    pub(crate) fn step_request(
        &mut self,
        prog_idx: usize,
        inst: &StepRequest<'_>,
        move_scratch: &mut MoveList,
    ) -> bool {
        self.step_request_observed(prog_idx, inst, move_scratch, &mut SimObservers::none())
    }

    fn step_request_observed(
        &mut self,
        prog_idx: usize,
        inst: &StepRequest<'_>,
        move_scratch: &mut MoveList,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        self.last_derived_policy = None;

        if let Some(h) = horizon_combat_ms
            && self.world.clock.combat_ms >= h
        {
            self.any_blocked = true;
            if let Some(trace) = observers.trace_mut() {
                let fb_op = resolve_instruction_slot(
                    squad,
                    inst.slot,
                    inst.operator_id,
                    |s| s.slot,
                    |s| s.operator_id,
                )
                .map(|i| &squad[i]);
                let ctrl_fslot = self
                    .world
                    .formation_slot(self.world.current_controller_slot());
                trace.cue_records.push(ExecutedCueRecord {
                    press_number: None,
                    resolved_slot: fb_op.map(|s| s.slot).unwrap_or(inst.slot),
                    operator_id: fb_op
                        .map(|s| s.operator_id.to_string())
                        .unwrap_or_else(|| inst.operator_id.to_owned()),
                    action: inst.action,
                    action_key: "blocked_horizon".to_string(),
                    variant_key: Some("blocked_horizon".to_string()),
                    form_id: inst.form_id.unwrap_or_default().to_owned(),
                    icon_kind: "hold".to_string(),
                    cue_hint_key: "blocked_horizon".to_string(),
                    cue_hint_sec: None,
                    visual_tag: String::new(),
                    elem_hint: None,
                    is_off_field: false,
                    combo_source_slot: None,
                    wait_started_elapsed_ms: self.world.clock.elapsed_ms,
                    wait_started_combat_ms: self.world.clock.combat_ms,
                    wait_controller_slot: ctrl_fslot,
                    wait_reason: None,
                    linkage: None,
                    pending_player_op: None,
                    consumed_link_stacks: 0,
                    controller_slot_at_press: ctrl_fslot,
                    controller_slot_after: ctrl_fslot,
                    active_stance_owner_slot: None,
                    press_elapsed_ms: self.world.clock.elapsed_ms,
                    release_elapsed_ms: self.world.clock.elapsed_ms,
                    press_combat_ms: self.world.clock.combat_ms,
                    release_combat_ms: self.world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before: (self.world.sp_milli as f64) / 1000.0,
                    sp_after: (self.world.sp_milli as f64) / 1000.0,
                    sp_cost: 0.0,
                    sp_delta: 0.0,
                    ult_pct_after: snapshot_ult_pct(&self.world, squad),
                    enemy_badges: snapshot_enemy_badges(&self.world),
                    covered_buffs: Vec::new(),
                    blocked_reason: Some(MoveBlockReason::HorizonExceeded),
                });
            }
            return false;
        }

        let slot_idx = resolve_instruction_slot(
            squad,
            inst.slot,
            inst.operator_id,
            |s| s.slot,
            |s| s.operator_id,
        );

        let Some(slot_idx) = slot_idx else {
            self.any_blocked = true;
            if let Some(trace) = observers.trace_mut() {
                let ctrl_fslot = self
                    .world
                    .formation_slot(self.world.current_controller_slot());
                trace.cue_records.push(ExecutedCueRecord {
                    press_number: None,
                    resolved_slot: inst.slot,
                    operator_id: inst.operator_id.to_owned(),
                    action: inst.action,
                    action_key: "blocked_missing_operator".to_string(),
                    variant_key: Some("blocked_missing_operator".to_string()),
                    form_id: String::new(),
                    icon_kind: "battle".to_string(),
                    cue_hint_key: "blocked_missing_operator".to_string(),
                    cue_hint_sec: None,
                    visual_tag: String::new(),
                    elem_hint: None,
                    is_off_field: false,
                    combo_source_slot: None,
                    wait_started_elapsed_ms: self.world.clock.elapsed_ms,
                    wait_started_combat_ms: self.world.clock.combat_ms,
                    wait_controller_slot: ctrl_fslot,
                    wait_reason: None,
                    linkage: None,
                    pending_player_op: None,
                    consumed_link_stacks: 0,
                    controller_slot_at_press: ctrl_fslot,
                    controller_slot_after: ctrl_fslot,
                    active_stance_owner_slot: None,
                    press_elapsed_ms: self.world.clock.elapsed_ms,
                    release_elapsed_ms: self.world.clock.elapsed_ms,
                    press_combat_ms: self.world.clock.combat_ms,
                    release_combat_ms: self.world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before: (self.world.sp_milli as f64) / 1000.0,
                    sp_after: (self.world.sp_milli as f64) / 1000.0,
                    sp_cost: 0.0,
                    sp_delta: 0.0,
                    ult_pct_after: snapshot_ult_pct(&self.world, squad),
                    enemy_badges: snapshot_enemy_badges(&self.world),
                    covered_buffs: Vec::new(),
                    blocked_reason: Some(MoveBlockReason::OperatorNotInSquad {
                        operator_id: inst.operator_id.to_owned(),
                    }),
                });
            }
            return false;
        };

        if inst.action == InstructionActionKind::Hold {
            return self.step_hold_instruction(slot_idx, inst, observers);
        }

        match self.wait_and_resolve_move(slot_idx, inst, move_scratch, observers) {
            Err(blocked) => {
                self.record_blocked_instruction(slot_idx, inst, blocked, observers);
                false
            }
            Ok((mv, wait_info)) => {
                self.last_derived_policy = mv
                    .derived_policy_key
                    .map(|key| (key, mv.policy_start().is_some()));
                self.execute_resolved_move(prog_idx, slot_idx, mv, wait_info, observers);
                true
            }
        }
    }

    fn wait_and_resolve_move(
        &mut self,
        slot_idx: usize,
        inst: &StepRequest<'_>,
        move_scratch: &mut MoveList,
        observers: &mut SimObservers<'_>,
    ) -> Result<(MoveDescriptor, ResolvedWaitInfo), BlockedResolveInfo> {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        let trace_enabled = observers.trace_enabled();
        let baseline_fs = self.ctx.final_strikes_completed;
        let wait_started_el = self.world.clock.elapsed_ms;
        let wait_started_cb = self.world.clock.combat_ms;
        let wait_ctrl_fslot = self
            .world
            .formation_slot(self.world.current_controller_slot());
        let mut last_wait_cause: Option<CueWaitKind> = None;
        let mut actor_lock_only_since_cb: Option<u64> = None;
        let max_wait_budget_ms: u64 = match inst.action {
            InstructionActionKind::Battle => 14_500,
            InstructionActionKind::Combo => 12_000,
            InstructionActionKind::Ultimate => 16_000,
            InstructionActionKind::UltimateP2 => 10_000,
            InstructionActionKind::Plunge | InstructionActionKind::Pickup => 4_000,
            InstructionActionKind::SwitchController => 2_000,
            InstructionActionKind::Hold => 0,
        };
        let deadline_cb = horizon_combat_ms
            .map(|h| h.min(wait_started_cb + max_wait_budget_ms))
            .unwrap_or(wait_started_cb + max_wait_budget_ms);

        let chosen_move: Result<MoveDescriptor, Option<MoveBlockReason>>;
        let mut last_seen_key: Option<&'static str> = None;
        let mut max_fast_cap_ms: u64 = 0;
        let is_explicit_derived_battle = inst.action == InstructionActionKind::Battle
            && inst
                .form_id
                .is_some_and(|f| !f.trim().is_empty() && f.trim() != "battle");

        loop {
            self.ctx.fire_due_events_at_now(&mut self.world, observers);
            self.ctx
                .ensure_controller_attacking(&self.world, observers.trace_mut());

            let now_cb = self.world.clock.combat_ms;
            if horizon_combat_ms.is_some_and(|h| now_cb >= h) {
                chosen_move = Err(Some(MoveBlockReason::HorizonExceeded));
                break;
            }
            let now_el = self.world.clock.elapsed_ms;
            let input_ready = now_el >= self.ctx.next_input_ready_elapsed_ms;
            let prelim_exec_slot = if inst.action == InstructionActionKind::Pickup {
                self.world.current_controller_slot() as usize
            } else {
                slot_idx
            };
            let prelim_actor_ready =
                now_cb >= self.world.active_slots()[prelim_exec_slot].actor_busy_until_ms;

            // Ordinary battles cannot fail early while an event-based cue is pending.
            // Traced replays also sample the move for a blocked cue's diagnostic label.
            let waiting_for_combat_event = inst.action == InstructionActionKind::Battle
                && !is_explicit_derived_battle
                && match inst.cue {
                    CueConditionKind::AfterFinalStrike => {
                        self.ctx.final_strikes_completed
                            < baseline_fs + u32::from(inst.cue_value.max(1))
                    }
                    CueConditionKind::AtInflictStacks => {
                        self.world.target.primary.inflict_stacks < inst.cue_value.clamp(1, 4)
                    }
                    CueConditionKind::AtBreakStacks => {
                        self.world.target.break_stacks < inst.cue_value.clamp(1, 4)
                    }
                    _ => false,
                };
            if !trace_enabled
                && (!input_ready || !prelim_actor_ready || waiting_for_combat_event)
                && now_cb < deadline_cb
                && self
                    .ctx
                    .advance_to_next_event(&mut self.world, deadline_cb, observers)
            {
                continue;
            }

            let mv_opt = find_matching_move(&self.world, squad, slot_idx, inst, move_scratch);
            if let Some(ref mv) = mv_opt {
                last_seen_key = Some(mv.action_key);
            }
            let exec_slot = if mv_opt
                .is_some_and(|m| m.execution_locus == MoveExecutionLocus::ActiveControllerFootwork)
            {
                self.world.current_controller_slot() as usize
            } else {
                slot_idx
            };
            let actor_ready = now_cb >= self.world.active_slots()[exec_slot].actor_busy_until_ms;
            let cue_err = check_cue_condition(
                &self.world,
                &self.ctx,
                slot_idx,
                mv_opt.as_ref(),
                inst,
                baseline_fs,
                move_scratch,
            );

            if trace_enabled {
                let has_substantive_block = !mv_opt
                    .is_some_and(|m| matches!(m.block, None | Some(MoveBlock::ActorBusy { .. })))
                    || cue_err.is_some();
                if has_substantive_block {
                    actor_lock_only_since_cb = None;
                } else if !actor_ready {
                    let since_cb = *actor_lock_only_since_cb.get_or_insert(now_cb);
                    if now_cb.saturating_sub(since_cb) > 150 {
                        last_wait_cause = Some(CueWaitKind::ActorAnimationLock);
                    }
                } else if let Some(since_cb) = actor_lock_only_since_cb.take()
                    && now_cb.saturating_sub(since_cb) > 150
                {
                    last_wait_cause = Some(CueWaitKind::ActorAnimationLock);
                }
            }

            let mut wake_at = deadline_cb;
            if input_ready && actor_ready {
                if let Some(mv) = mv_opt
                    && mv.block.is_none()
                    && cue_err.is_none()
                {
                    chosen_move = Ok(mv);
                    break;
                }
                let mk_err = |fallback: MoveBlockReason| -> Option<MoveBlockReason> {
                    if trace_enabled {
                        Some(
                            mv_opt
                                .and_then(|m| m.block.map(MoveBlock::to_reason))
                                .or_else(|| cue_err.clone())
                                .unwrap_or(fallback),
                        )
                    } else {
                        None
                    }
                };
                if inst.cue == CueConditionKind::Immediate {
                    chosen_move = Err(mk_err(MoveBlockReason::DerivedUnavailable));
                    break;
                }

                let pending_active = self.ctx.has_pending_active_cues();
                let cur_block = mv_opt.as_ref().and_then(|m| m.block);

                if ((inst.action == InstructionActionKind::SwitchController && !pending_active)
                    || matches!(
                        inst.action,
                        InstructionActionKind::Plunge | InstructionActionKind::Pickup
                    )
                    || (mv_opt.is_some_and(|m| m.takes_forced_control())
                        && matches!(
                            cur_block,
                            Some(MoveBlock::AlreadyInStance {
                                key: "forced_controller_lock"
                            })
                        )))
                    && matches!(cur_block, Some(MoveBlock::AlreadyInStance { .. }))
                {
                    chosen_move = Err(mk_err(MoveBlockReason::PrerequisiteNotMet));
                    break;
                }

                if is_explicit_derived_battle && !pending_active {
                    let waiting_sp_or_cd = matches!(
                        mv_opt.as_ref().and_then(|m| m.block),
                        Some(
                            MoveBlock::InsufficientSp { .. }
                                | MoveBlock::SkillCooldown { .. }
                                | MoveBlock::StanceSwitchCooldown { .. }
                                | MoveBlock::ActorBusy { .. }
                        )
                    );
                    if !waiting_sp_or_cd {
                        let cap = wait_started_cb + 420;
                        if now_cb >= cap {
                            chosen_move = Err(mk_err(MoveBlockReason::PrerequisiteNotMet));
                            break;
                        }
                        wake_at = wake_at.min(now_cb + sample_wait_ms(cap - now_cb));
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
                    let can_wait_for_event = (inst.action == InstructionActionKind::Combo
                        && matches!(
                            block,
                            Some(
                                MoveBlock::SkillCooldown { .. }
                                    | MoveBlock::StanceSwitchCooldown { .. }
                                    | MoveBlock::ActorBusy { .. }
                            )
                        )
                        && self.world.active_prompt_for_slot(slot_idx as u8).is_some())
                        || matches!(block, Some(MoveBlock::ActorBusy { .. }))
                        || (self.world.target.conditions.enemy_attacks
                            && matches!(
                                block,
                                Some(MoveBlock::MissingComboPrompt {
                                    trigger: ComboTriggerKind::ReactiveAllyHit
                                        | ComboTriggerKind::ReactiveEnemyCharge
                                        | ComboTriggerKind::ReactiveEnemyAttack
                                        | ComboTriggerKind::ReactiveAllyLowHp,
                                    ..
                                })
                            ));

                    if !can_wait_for_event {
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
                        let indirect_fs = match (inst.action, block) {
                            (
                                InstructionActionKind::Combo,
                                Some(MoveBlock::MissingComboPrompt { trigger, .. }),
                            ) if self
                                .world
                                .controller_final_strike_can_trigger(squad, trigger) =>
                            {
                                1
                            }
                            (
                                InstructionActionKind::Combo,
                                Some(MoveBlock::NeedsTargetState { .. }),
                            ) if self.world.controller_final_strike_can_trigger(
                                squad,
                                squad[slot_idx].kit.combo_trigger(),
                            ) =>
                            {
                                1
                            }
                            _ => 0,
                        };
                        let fs_remaining = match block {
                            Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) => remaining,
                            Some(MoveBlock::MissingComboPrompt {
                                unlock_by_final_strikes,
                                ..
                            }) => unlock_by_final_strikes,
                            _ => 0,
                        }
                        .max(cue_waits_for_chain)
                        .max(indirect_fs);
                        let fast_cap_ms = if fs_remaining > 0 {
                            (fs_remaining.clamp(1, 3) as u64) * 4_500
                        } else if inst.action == InstructionActionKind::UltimateP2 {
                            1_200
                        } else {
                            250
                        };
                        max_fast_cap_ms = max_fast_cap_ms.max(fast_cap_ms);
                        if now_cb >= wait_started_cb + max_fast_cap_ms {
                            chosen_move = Err(mk_err(MoveBlockReason::PrerequisiteNotMet));
                            break;
                        }
                        wake_at = wake_at.min(
                            now_cb + sample_wait_ms(wait_started_cb + max_fast_cap_ms - now_cb),
                        );
                    }
                }

                if inst.action == InstructionActionKind::Ultimate
                    && !pending_active
                    && matches!(
                        mv_opt.as_ref().and_then(|m| m.block),
                        Some(MoveBlock::InsufficientEnergy { .. })
                    )
                    && !self
                        .ctx
                        .has_pending_tactical_energy(&self.world, slot_idx, deadline_cb)
                {
                    self.world.record_blocked_ult_attempt(slot_idx);
                    chosen_move = Err(if trace_enabled {
                        let sw = &self.world.active_slots()[slot_idx];
                        let deficit = (sw.ult_cost_milli - sw.energy_milli) as f64 / 1000.0;
                        let shown_deficit = ((deficit * 10.0).ceil() / 10.0).max(0.1);
                        Some(MoveBlockReason::InsufficientEnergy {
                            required: (sw.ult_cost_milli as f64) / 1000.0,
                            deficit: shown_deficit,
                        })
                    } else {
                        None
                    });
                    break;
                }
            }

            if trace_enabled
                && let Some(cause) = self.classify_wait_cause(
                    actor_ready,
                    slot_idx,
                    deadline_cb,
                    inst,
                    mv_opt.as_ref(),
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

            let block = mv_opt.as_ref().and_then(|m| m.block);
            let mut wake_after = match block {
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
                // A form can change when a kit-local timer expires. This is
                // also possible on another slot when waiting for a P2.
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
            if inst.cue == CueConditionKind::AfterP2Open && cue_err.is_some() {
                wake_after = wake_after.min(50);
            }
            // An expired prompt can make the combo's fast cap binding
            // while the skill is still on cooldown.
            if inst.action == InstructionActionKind::Combo
                && let Some(prompt) = self.world.active_prompt_for_slot(slot_idx as u8)
            {
                wake_at = wake_at.min(now_cb + sample_wait_ms(prompt.remain_combat_ms.max(1)));
            }
            if !self.ctx.advance_to_next_event(
                &mut self.world,
                wake_at.min(now_cb.saturating_add(wake_after)),
                observers,
            ) {
                if inst.action == InstructionActionKind::Ultimate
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
                wait_info,
            }),
        }
    }

    fn record_blocked_instruction(
        &mut self,
        slot_idx: usize,
        inst: &StepRequest<'_>,
        BlockedResolveInfo {
            reason: reason_opt,
            last_seen_key,
            wait_info,
        }: BlockedResolveInfo,
        observers: &mut SimObservers<'_>,
    ) {
        let squad = self.ctx.squad;
        self.any_blocked = true;
        self.button_press_count += 1;
        if let Some(trace) = observers.trace_mut() {
            let fallback_key = last_seen_key.unwrap_or_else(|| default_action_key(inst.action));
            let ctrl_fslot = self
                .world
                .formation_slot(self.world.current_controller_slot());
            let active_stance_owner_slot = (0..squad.len()).find_map(|i| {
                self.world
                    .slot_active_enhanced_stance(i, squad)
                    .map(|_| squad[i].slot)
            });
            trace.cue_records.push(ExecutedCueRecord {
                press_number: Some(self.button_press_count),
                resolved_slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                action: inst.action,
                action_key: fallback_key.to_string(),
                variant_key: None,
                form_id: inst.form_id.unwrap_or_default().to_owned(),
                icon_kind: match inst.action {
                    InstructionActionKind::Battle => "battle",
                    InstructionActionKind::Combo => "combo",
                    InstructionActionKind::Ultimate => "ult",
                    InstructionActionKind::UltimateP2 => "ult_sub",
                    InstructionActionKind::Plunge => "plunge",
                    InstructionActionKind::Pickup => "attack",
                    InstructionActionKind::SwitchController => "switch_controller",
                    InstructionActionKind::Hold => "hold",
                }
                .to_string(),
                cue_hint_key: "blocked".to_string(),
                cue_hint_sec: None,
                visual_tag: String::new(),
                elem_hint: None,
                is_off_field: false,
                combo_source_slot: None,
                wait_started_elapsed_ms: wait_info.started_elapsed_ms,
                wait_started_combat_ms: wait_info.started_combat_ms,
                wait_controller_slot: wait_info.controller_slot,
                wait_reason: wait_info.reason,
                linkage: None,
                pending_player_op: None,
                consumed_link_stacks: 0,
                controller_slot_at_press: ctrl_fslot,
                controller_slot_after: ctrl_fslot,
                active_stance_owner_slot,
                press_elapsed_ms: self.world.clock.elapsed_ms,
                release_elapsed_ms: self.world.clock.elapsed_ms,
                press_combat_ms: self.world.clock.combat_ms,
                release_combat_ms: self.world.clock.combat_ms,
                cinematic_ms: 0,
                sp_before: (self.world.sp_milli as f64) / 1000.0,
                sp_after: (self.world.sp_milli as f64) / 1000.0,
                sp_cost: 0.0,
                sp_delta: 0.0,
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
        mut wait_info: ResolvedWaitInfo,
        observers: &mut SimObservers<'_>,
    ) {
        let squad = self.ctx.squad;
        self.button_press_count += 1;
        let press_el = self.world.clock.elapsed_ms;
        let press_cb = self.world.clock.combat_ms;
        let sp_before = (self.world.sp_milli as f64) / 1000.0;
        let ctrl_before_dense = self.world.current_controller_slot();
        let ctrl_before_fslot = self.world.formation_slot(ctrl_before_dense);
        let is_ctrl = ctrl_before_dense as usize == slot_idx;
        let is_footwork = mv.execution_locus == MoveExecutionLocus::ActiveControllerFootwork;
        let occupy_slot_idx = if is_footwork {
            ctrl_before_dense as usize
        } else {
            slot_idx
        };
        let is_off_field = mv.action != InstructionActionKind::SwitchController
            && !is_footwork
            && !is_ctrl
            && mv.can_off_field;

        if let Some(trace) = observers.trace_mut() {
            for sp in &mut trace.stance_spans {
                if sp.slot == squad[occupy_slot_idx].slot
                    && sp.kind == StanceWindowKind::AerialVolley
                    && sp.end_combat_ms > press_cb
                {
                    sp.end_combat_ms = press_cb;
                    sp.end_elapsed_ms = press_el;
                }
            }
        }

        if mv.action == InstructionActionKind::SwitchController {
            self.ctx
                .cancel_controller_swing(true, observers.trace_mut());
            self.world.base_controller_slot = slot_idx as u8;
            self.world.controller_switch_ready_ms = (press_cb
                + u64::from(CONTROLLER_SWITCH_COOLDOWN_MS))
            .min(u64::from(u32::MAX)) as u32;
            if let Some(trace) = observers.trace_mut() {
                trace.record_controller_transition(
                    squad[slot_idx].slot,
                    squad[slot_idx].operator_id,
                    ControllerSpanKind::ManualSwitch,
                    Some(prog_idx),
                    self.world.clock,
                );
            }
        } else if is_footwork {
            self.ctx
                .cancel_controller_swing(true, observers.trace_mut());
        } else if is_ctrl && !mv.continues_controller_swing {
            self.ctx
                .cancel_controller_swing(!mv.preserves_controller_chain, observers.trace_mut());
        }

        let cost = mv.sp_cost_milli.max(0);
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

        if mv.spends_ult_energy {
            self.world.spend_ult_energy(slot_idx);
        }
        if let Some(ucd) = mv.starts_ult_cd_ms {
            self.world.active_slots_mut()[slot_idx].ult_cd_until_ms = press_cb + ucd;
        }
        let consumed_prompt = if mv.consumes_combo_prompt {
            self.world
                .consume_one_prompt_instance_for_slot(slot_idx as u8)
        } else {
            None
        };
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

        if let Some(base_ccd) = mv.starts_combo_cd_ms {
            let cdr = squad[slot_idx].panel.report.combo_cd_reduction;
            let eff_ms = ((base_ccd as f64) * (1.0 - cdr).max(0.1)).round();
            self.world.active_slots_mut()[slot_idx].combo_cd_work_remain_x100 =
                (eff_ms * 100.0).round() as u64;
        }

        let cast_kind = match if mv.counts_as_combo {
            InstructionActionKind::Combo
        } else {
            mv.action
        } {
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
                    if let Some(trace) = observers.trace_mut() {
                        trace.last_ult_program_index_by_slot[slot_idx] = Some(prog_idx);
                    }
                }
                HitSkillKind::Ultimate
            }
            InstructionActionKind::Plunge => {
                self.world.active_slots_mut()[slot_idx].stats.plunge_casts += 1;
                HitSkillKind::Attack
            }
            InstructionActionKind::Pickup => HitSkillKind::Attack,
            InstructionActionKind::SwitchController | InstructionActionKind::Hold => {
                HitSkillKind::Other
            }
        };
        let cast = CastContext::begin(
            &mut self.world,
            slot_idx as u8,
            cast_kind,
            squad[slot_idx].panel.weapon_passive,
        );
        if let Some(trace) = observers.trace_mut() {
            if cast.link_stacks > 0 {
                trace.close_buff_span("link", None, self.world.clock);
            }
            if let Some((key, _)) = cast.bonus {
                trace.close_buff_span(
                    key,
                    Some(self.world.formation_slot(slot_idx as u8)),
                    self.world.clock,
                );
            }
        }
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

        if cast_kind == HitSkillKind::Combo {
            self.world.active_slots_mut()[slot_idx].combo_hit_pending = true;
        }

        self.ctx.check_tactical_items(&mut self.world);
        if let Some((cin_start_el, cin_end_el)) =
            self.world.apply_cinematic_stop(mv.cinematic_stop_ms)
            && let Some(trace) = observers.trace_mut()
        {
            self.ctx
                .shift_in_flight_chain_for_cinematic(press_cb, mv.cinematic_stop_ms, trace);
            trace.cinematic_spans.push(CinematicSpan {
                slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                action_key: mv.action_key.to_string(),
                start_elapsed_ms: cin_start_el,
                end_elapsed_ms: cin_end_el,
                frozen_combat_ms: press_cb,
            });
        }

        let footwork_ms = self.world.target.conditions.effective_pickup_footwork_ms();
        let occupy_cb = if is_footwork {
            u64::from(footwork_ms)
        } else {
            u64::from(mv.actor_occupy_combat_ms)
        };

        if mv.guards_controller {
            self.ctx.guard_until_ms[slot_idx] = press_cb + occupy_cb;
            self.ctx.counters.retain(|(i, _)| *i != slot_idx);
            if let Some(cue) = mv.counter {
                self.ctx.counters.push((
                    slot_idx,
                    EventPayload::OperatorCue {
                        press_slot: Some(slot_idx as u8),
                        slot: slot_idx as u8,
                        cue,
                        program_index: Some(prog_idx),
                        cast,
                        opens_damage_pool: false,
                        pending_sp_convert_milli: 0,
                        drains_tail: true,
                        named_timer: None,
                    },
                ));
            }
        }
        self.world.active_slots_mut()[occupy_slot_idx].actor_busy_until_ms = press_cb + occupy_cb;
        self.ctx.next_input_ready_elapsed_ms =
            self.world.clock.elapsed_ms + (mv.input_lock_elapsed_ms as u64);

        let post_cin_el = self.world.clock.elapsed_ms;
        if let Some(trace) = observers.trace_mut() {
            trace.actor_spans.push(ActorActionSpan {
                slot: squad[occupy_slot_idx].slot,
                operator_id: squad[occupy_slot_idx].operator_id.to_string(),
                program_index: Some(prog_idx),
                press_number: Some(self.button_press_count),
                action: mv.action,
                action_key: mv.action_key.to_string(),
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
            let footwork_hit_off = if footwork_ms <= 150 {
                footwork_ms / 2
            } else {
                footwork_ms - 150
            };
            for (cidx, (off_ms, cue)) in mv.cues.iter().enumerate() {
                let eff_off_ms = if is_footwork {
                    footwork_hit_off
                } else {
                    off_ms
                };
                self.ctx.push_event(
                    press_cb + u64::from(eff_off_ms),
                    10,
                    EventPayload::OperatorCue {
                        press_slot: Some(slot_idx as u8),
                        slot: slot_idx as u8,
                        cue,
                        program_index: Some(prog_idx),
                        cast,
                        opens_damage_pool: mv.opens_damage_pool && cidx == 0,
                        pending_sp_convert_milli: if cidx == 0 { convertible_sp } else { 0 },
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

        let controller_slot_after = if mv.takes_forced_control() {
            squad[slot_idx].slot
        } else {
            self.world
                .formation_slot(self.world.current_controller_slot())
        };
        let active_stance_owner_slot = if mv.opens_enhanced_stance.is_some() {
            Some(squad[slot_idx].slot)
        } else {
            (0..squad.len()).find_map(|i| {
                self.world
                    .slot_active_enhanced_stance(i, squad)
                    .map(|_| squad[i].slot)
            })
        };

        if let Some(trace) = observers.trace_mut() {
            let linkage = if let Some(p) = consumed_prompt {
                Some(CueLinkageKind::ComboFromTrigger {
                    trigger: p.trigger,
                    source_slot: combo_source_slot,
                    source_program_index: p.source_program_index(),
                    trigger_event_seq: p.trigger_seq(),
                })
            } else if mv.action == InstructionActionKind::Plunge {
                self.world
                    .active_fields
                    .iter()
                    .find(|f| f.consume_on_plunge && f.expires_combat_ms > press_cb)
                    .or_else(|| {
                        self.world
                            .active_fields
                            .iter()
                            .find(|f| f.expires_combat_ms > press_cb)
                    })
                    .map(|f| {
                        let field_program_index = trace
                            .last_field_program_index
                            .iter()
                            .rev()
                            .find(|(k, _)| *k == f.key)
                            .map(|(_, idx)| *idx);
                        CueLinkageKind::FieldInteraction {
                            field_key: f.key.to_string(),
                            field_owner_slot: self.world.formation_slot(f.owner_slot),
                            field_program_index,
                            remain_combat_ms: (f.expires_combat_ms - press_cb)
                                .min(u64::from(u32::MAX))
                                as u32,
                        }
                    })
            } else if mv.followup_window.is_some()
                || mv.action == InstructionActionKind::UltimateP2
                || mv.action == InstructionActionKind::Pickup
                || (mv.derived_policy_key.is_some()
                    && mv.tactical_role == MoveTacticalRole::ChainContinuation)
            {
                let my_fslot = squad[slot_idx].slot;
                let expected_parent_action = mv.followup_parent_action.or_else(|| {
                    (mv.action == InstructionActionKind::UltimateP2)
                        .then_some(InstructionActionKind::Ultimate)
                });
                let parent_program_index = trace
                    .cue_records
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, r)| {
                        r.resolved_slot == my_fslot
                            && r.blocked_reason.is_none()
                            && expected_parent_action.is_none_or(|pa| r.action == pa)
                            && mv.followup_parent_form.is_none_or(|pf| r.form_id == pf)
                    })
                    .or_else(|| {
                        trace.cue_records.iter().enumerate().rev().find(|(_, r)| {
                            r.resolved_slot == my_fslot && r.blocked_reason.is_none()
                        })
                    })
                    .map(|(i, _)| i);
                let (win_key, win_rem) = mv.followup_window.unwrap_or((mv.form_id, None));
                Some(CueLinkageKind::DerivedFollowUp {
                    parent_program_index,
                    window_key: win_key.to_string(),
                    is_precise_timing: mv.is_precise_followup,
                    window_remain_ms: win_rem,
                })
            } else if mv.action == InstructionActionKind::Combo {
                Some(CueLinkageKind::ComboFromTrigger {
                    trigger: squad[slot_idx].kit.combo_trigger(),
                    source_slot: None,
                    source_program_index: None,
                    trigger_event_seq: u32::from(self.world.next_combo_trigger_seq.max(1)),
                })
            } else {
                None
            };

            let pending_player_op = if let Some(meta) = mv.opens_enhanced_stance {
                let span_idx = trace.stance_spans.len();
                let dur_u64 = u64::from(
                    mv.opens_enhanced_basic_stance_ms()
                        .unwrap_or(meta.duration_combat_ms),
                );
                trace.stance_spans.push(StanceWindowSpan {
                    slot: squad[slot_idx].slot,
                    operator_id: squad[slot_idx].operator_id.to_string(),
                    kind: StanceWindowKind::EnhancedBasicStance,
                    stance_key: meta.stance_key.to_string(),
                    takes_forced_control: meta.takes_forced_control,
                    source_program_index: Some(prog_idx),
                    start_elapsed_ms: post_cin_el,
                    end_elapsed_ms: post_cin_el + dur_u64,
                    start_combat_ms: press_cb,
                    end_combat_ms: press_cb + dur_u64,
                });
                Some(PendingPlayerOpSpec::EnhancedStance { meta, span_idx })
            } else if let Some((window_key, max_shots, duration_combat_ms)) = mv.opens_aerial_volley
            {
                let span_idx = trace.stance_spans.len();
                let dur_u64 = u64::from(duration_combat_ms);
                trace.stance_spans.push(StanceWindowSpan {
                    slot: squad[slot_idx].slot,
                    operator_id: squad[slot_idx].operator_id.to_string(),
                    kind: StanceWindowKind::AerialVolley,
                    stance_key: window_key.to_string(),
                    takes_forced_control: false,
                    source_program_index: Some(prog_idx),
                    start_elapsed_ms: post_cin_el,
                    end_elapsed_ms: post_cin_el + dur_u64,
                    start_combat_ms: press_cb,
                    end_combat_ms: press_cb + dur_u64,
                });
                Some(PendingPlayerOpSpec::AerialVolley {
                    window_key,
                    max_shots,
                    duration_combat_ms,
                    span_idx,
                })
            } else if let Some(duration_combat_ms) = mv.channeled_duration_ms {
                let dur_u64 = u64::from(duration_combat_ms);
                trace.stance_spans.push(StanceWindowSpan {
                    slot: squad[slot_idx].slot,
                    operator_id: squad[slot_idx].operator_id.to_string(),
                    kind: StanceWindowKind::ChanneledCast,
                    stance_key: mv.action_key.to_string(),
                    takes_forced_control: false,
                    source_program_index: Some(prog_idx),
                    start_elapsed_ms: post_cin_el,
                    end_elapsed_ms: post_cin_el + dur_u64,
                    start_combat_ms: press_cb,
                    end_combat_ms: press_cb + dur_u64,
                });
                Some(PendingPlayerOpSpec::ChanneledCast { duration_combat_ms })
            } else if let Some((window_key, required_final_strikes, window_combat_ms)) =
                mv.opens_final_strike_window
            {
                Some(PendingPlayerOpSpec::FinalStrikeCounter {
                    window_key,
                    required_final_strikes,
                    window_combat_ms,
                })
            } else if mv.action == InstructionActionKind::SwitchController {
                Some(PendingPlayerOpSpec::ManualSwitch {
                    from_slot: ctrl_before_fslot,
                    to_slot: squad[slot_idx].slot,
                })
            } else if is_footwork {
                Some(PendingPlayerOpSpec::GroundPickup {
                    controller_slot: ctrl_before_fslot,
                    footwork_ms,
                })
            } else if mv.guards_controller {
                Some(PendingPlayerOpSpec::GuardCounter {
                    window_combat_ms: mv.actor_occupy_combat_ms,
                })
            } else {
                None
            };

            let sp_after = (self.world.sp_milli as f64) / 1000.0;
            let sp_cost_f = (mv.sp_cost_milli as f64) / 1000.0;
            let elem = squad[slot_idx].panel.report.element;
            trace.cue_records.push(ExecutedCueRecord {
                press_number: Some(self.button_press_count),
                resolved_slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                action: mv.action,
                action_key: mv.action_key.to_string(),
                variant_key: mv.variant_key.map(str::to_string),
                form_id: mv.form_id.to_string(),
                icon_kind: mv.icon_kind.to_string(),
                cue_hint_key: mv.cue_hint_key.to_string(),
                cue_hint_sec: None,
                visual_tag: mv.visual_tag.to_string(),
                elem_hint: mv.elem_hint,
                is_off_field,
                combo_source_slot,
                wait_started_elapsed_ms: wait_info.started_elapsed_ms,
                wait_started_combat_ms: wait_info.started_combat_ms,
                wait_controller_slot: wait_info.controller_slot,
                wait_reason: wait_info.reason,
                linkage,
                pending_player_op,
                consumed_link_stacks: cast.link_stacks,
                controller_slot_at_press: ctrl_before_fslot,
                controller_slot_after,
                active_stance_owner_slot,
                press_elapsed_ms: press_el,
                release_elapsed_ms: post_cin_el + occupy_cb,
                press_combat_ms: press_cb,
                release_combat_ms: press_cb + occupy_cb,
                cinematic_ms: mv.cinematic_stop_ms,
                sp_before,
                sp_after,
                sp_cost: sp_cost_f,
                sp_delta: -sp_cost_f,
                ult_pct_after: snapshot_ult_pct(&self.world, squad),
                enemy_badges: snapshot_enemy_badges(&self.world),
                covered_buffs: snapshot_covered_buffs(&self.world, slot_idx as u8, elem),
                blocked_reason: None,
            });
        }
    }
}
