use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::combat::api::{ChainStageSpan, Elem, ProgramInstruction, ScenarioMode, TargetInput};
use crate::combat::engine::damage::{deal_hit_damage, settle_fixed_true_damage};
use crate::combat::engine::world::{MAX_SP_MILLI, SquadSlotStatic, WorldState};
use crate::combat::operators::{
    CombatFact, EffectEmitter, HitOrder, HitSkillKind, LocalCueEnum, MoveList,
};

use super::instruction::make_plunge_move_descriptor;
use super::{ExecutedCueRecord, SimulationResult};

#[derive(Clone, Debug)]
pub(super) enum EventPayload {
    AttackStageHit {
        chain_gen: u32,
        slot: u8,
        stage_index: u8,
        total_stages: u8,
        is_final_strike: bool,
        elem: Elem,
        mult: f64,
        poise: f64,
        sp_gain_milli: i64,
        extra_dmg_bonus: f64,
        hit_segments: u8,
        span_trace_idx: Option<usize>,
    },
    AttackStageEnd {
        chain_gen: u32,
        next_stage_index: u8,
    },
    OperatorCue {
        slot: u8,
        cue: LocalCueEnum,
        program_index: Option<usize>,
        cast_kind: HitSkillKind,
        pending_sp_convert_milli: i64,
        drains_tail: bool,
        named_timer: Option<(u8, u16)>,
    },
    PlungeHit {
        slot: u8,
        program_index: Option<usize>,
    },
    FieldExpiry {
        owner_slot: u8,
        key: &'static str,
        opened_combat_ms: u64,
    },
    DamagePoolExpiry {
        owner_slot: u8,
        opened_combat_ms: u64,
    },
}

#[derive(Clone, Debug)]
pub(super) struct ScheduledEvent {
    at_combat_ms: u64,
    seq: u64,
    priority: u8,
    payload: EventPayload,
}

impl PartialEq for ScheduledEvent {
    fn eq(&self, other: &Self) -> bool {
        self.at_combat_ms == other.at_combat_ms
            && self.priority == other.priority
            && self.seq == other.seq
    }
}

impl Eq for ScheduledEvent {}

impl PartialOrd for ScheduledEvent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledEvent {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap order by (at_combat_ms, priority, seq)
        other
            .at_combat_ms
            .cmp(&self.at_combat_ms)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

#[derive(Clone)]
pub(super) struct SchedulerCtx<'a> {
    pub(super) squad: &'a [SquadSlotStatic],
    pub(super) horizon_combat_ms: Option<u64>,
    pub(super) queue: BinaryHeap<ScheduledEvent>,
    pub(super) next_seq: u64,
    pub(super) controller_chain_gen: u32,
    pub(super) controller_stage_idx: u8,
    pub(super) controller_swing_in_flight: bool,
    pub(super) active_chain_span_idx: Option<usize>,
    pub(super) active_chain_hit_landed: bool,
    pub(super) final_strikes_completed: u32,
    pub(super) pools_settled_completed: u32,
    pub(super) next_input_ready_elapsed_ms: u64,
    pub(super) named_timer_gen: [[u16; 4]; 4],
}

impl<'a> SchedulerCtx<'a> {
    pub(super) fn push_event(&mut self, at_combat_ms: u64, priority: u8, payload: EventPayload) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.queue.push(ScheduledEvent {
            at_combat_ms,
            seq,
            priority,
            payload,
        });
    }

    pub(super) fn cancel_controller_swing(
        &mut self,
        world: &mut WorldState,
        reset_stage_to_zero: bool,
    ) {
        self.controller_chain_gen = self.controller_chain_gen.wrapping_add(1);
        self.controller_swing_in_flight = false;
        if reset_stage_to_zero {
            self.controller_stage_idx = 0;
        }
        if let Some(span_idx) = self.active_chain_span_idx.take()
            && !self.active_chain_hit_landed
            && span_idx + 1 == world.trace.controller_chains.len()
        {
            world.trace.controller_chains.pop();
        }
        self.active_chain_hit_landed = false;
    }

    pub(super) fn ensure_controller_attacking(&mut self, world: &mut WorldState) {
        if self.controller_swing_in_flight {
            return;
        }
        if let Some(h) = self.horizon_combat_ms
            && world.clock.combat_ms >= h
        {
            return;
        }
        let ctrl_slot = world.current_controller_slot() as usize;
        let Some(ctrl_static) = self.squad.get(ctrl_slot) else {
            return;
        };
        let now = world.clock.combat_ms;
        if now < world.slots[ctrl_slot].actor_busy_until_ms {
            return;
        }

        let spec = {
            let view = world.make_world_view(ctrl_slot, self.squad);
            ctrl_static
                .kit
                .attack_chain_spec(&world.slots[ctrl_slot].local_state, view)
        };
        let count = spec.stage_count.clamp(1, 6);
        let s_idx = self.controller_stage_idx % count;
        let stage = spec.stages[s_idx as usize];
        let dur = stage.duration_combat_ms.max(120) as u64;
        let hit_off = (stage.hit_offset_combat_ms.max(50) as u64).min(dur.saturating_sub(10));

        let span_trace_idx = if world.trace.enabled {
            let idx = world.trace.controller_chains.len();
            world.trace.controller_chains.push(ChainStageSpan {
                slot: ctrl_static.slot,
                operator_name: ctrl_static.operator_name.clone(),
                stage_index: s_idx + 1,
                total_stages: count,
                is_final_strike: stage.is_final_strike,
                is_enhanced_form: spec.is_enhanced_form,
                start_elapsed_ms: world.clock.elapsed_ms,
                end_elapsed_ms: world.clock.elapsed_ms + dur,
                hit_elapsed_ms: world.clock.elapsed_ms + hit_off,
                hit_combat_ms: now + hit_off,
                damage: 0.0,
            });
            Some(idx)
        } else {
            None
        };

        self.controller_swing_in_flight = true;
        self.active_chain_span_idx = span_trace_idx;
        self.active_chain_hit_landed = false;
        let cgen = self.controller_chain_gen;

        self.push_event(
            now + hit_off,
            20,
            EventPayload::AttackStageHit {
                chain_gen: cgen,
                slot: ctrl_slot as u8,
                stage_index: s_idx,
                total_stages: count,
                is_final_strike: stage.is_final_strike,
                elem: stage.elem,
                mult: stage.mult,
                poise: stage.poise,
                sp_gain_milli: stage.sp_gain_milli,
                extra_dmg_bonus: stage.extra_dmg_bonus,
                hit_segments: stage.hit_segments,
                span_trace_idx,
            },
        );
        self.push_event(
            now + dur,
            30,
            EventPayload::AttackStageEnd {
                chain_gen: cgen,
                next_stage_index: (s_idx + 1) % count,
            },
        );
    }

    pub(super) fn shift_in_flight_chain_for_cinematic(
        &self,
        world: &mut WorldState,
        press_cb: u64,
        stop_ms: u32,
    ) {
        if stop_ms == 0 || !world.trace.enabled {
            return;
        }
        let add_el = stop_ms as u64;
        if let Some(span_idx) = self.active_chain_span_idx
            && let Some(span) = world.trace.controller_chains.get_mut(span_idx)
        {
            span.end_elapsed_ms += add_el;
            if !self.active_chain_hit_landed {
                span.hit_elapsed_ms += add_el;
            }
        }
        for sp in &mut world.trace.buff_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
        for sp in &mut world.trace.actor_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
    }

    #[inline]
    pub(super) fn is_event_live(&self, payload: &EventPayload) -> bool {
        match payload {
            EventPayload::OperatorCue {
                slot,
                named_timer: Some((tslot, gen_id)),
                ..
            } => {
                self.named_timer_gen
                    .get(*slot as usize)
                    .and_then(|arr| arr.get(*tslot as usize))
                    .copied()
                    == Some(*gen_id)
            }
            _ => true,
        }
    }

    pub(super) fn has_pending_active_cues(&self) -> bool {
        self.queue.iter().any(|ev| {
            self.is_event_live(&ev.payload)
                && matches!(
                    ev.payload,
                    EventPayload::OperatorCue {
                        drains_tail: true,
                        ..
                    } | EventPayload::PlungeHit { .. }
                )
        })
    }

    pub(super) fn fire_due_events_at_now(&mut self, world: &mut WorldState) {
        let now = world.clock.combat_ms;
        while let Some(top) = self.queue.peek() {
            if top.at_combat_ms > now {
                break;
            }
            let ev = self.queue.pop().unwrap();
            match ev.payload {
                EventPayload::AttackStageHit {
                    chain_gen,
                    slot,
                    stage_index,
                    total_stages,
                    is_final_strike,
                    elem,
                    mult,
                    poise,
                    sp_gain_milli,
                    extra_dmg_bonus,
                    hit_segments,
                    span_trace_idx,
                } => {
                    if chain_gen != self.controller_chain_gen {
                        continue;
                    }
                    self.active_chain_hit_landed = true;
                    let slot_idx = slot as usize;
                    let target_was_clean =
                        world.target.break_stacks == 0 && world.target.inflict_stacks == 0;

                    if sp_gain_milli > 0 {
                        let next_sp = world.sp_milli + sp_gain_milli;
                        if next_sp > MAX_SP_MILLI {
                            world.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
                            world.sp_milli = MAX_SP_MILLI;
                        } else {
                            world.sp_milli = next_sp;
                        }
                        world.sp_recovered_total_milli += sp_gain_milli;
                    }

                    let mut hit = HitOrder::new(
                        elem,
                        mult,
                        HitSkillKind::Attack,
                        if is_final_strike {
                            "普攻重击"
                        } else {
                            "普攻连段"
                        },
                        poise,
                    );
                    hit.extra_dmg_bonus = extra_dmg_bonus;
                    hit.hit_segments = hit_segments.max(1);
                    let _ = (stage_index, total_stages);

                    let mut facts = Vec::new();
                    let dmg = deal_hit_damage(world, slot_idx, self.squad, &hit, false, &mut facts);
                    if let Some(sidx) = span_trace_idx
                        && let Some(span) = world.trace.controller_chains.get_mut(sidx)
                    {
                        span.damage = dmg;
                    }

                    if is_final_strike {
                        world.slots[slot_idx].stats.attack_chains += 1;
                        self.final_strikes_completed += 1;
                        facts.push(CombatFact::FinalStrikeImpact {
                            controller_slot: slot,
                            target_was_clean,
                        });
                    }
                    if !facts.is_empty() {
                        self.broadcast_facts(world, facts);
                    }
                    world.record_hud_keyframe(self.squad);
                }
                EventPayload::AttackStageEnd {
                    chain_gen,
                    next_stage_index,
                } => {
                    if chain_gen != self.controller_chain_gen {
                        continue;
                    }
                    self.controller_swing_in_flight = false;
                    self.active_chain_span_idx = None;
                    self.active_chain_hit_landed = false;
                    self.controller_stage_idx = next_stage_index;
                    self.ensure_controller_attacking(world);
                }
                EventPayload::OperatorCue {
                    slot,
                    cue,
                    program_index,
                    cast_kind,
                    pending_sp_convert_milli,
                    named_timer,
                    ..
                } => {
                    if let Some((tslot, gen_id)) = named_timer
                        && self
                            .named_timer_gen
                            .get(slot as usize)
                            .and_then(|arr| arr.get(tslot as usize))
                            .copied()
                            != Some(gen_id)
                    {
                        continue;
                    }
                    let slot_idx = slot as usize;
                    let mut effects = Vec::new();
                    {
                        let view = world.make_world_view(slot_idx, self.squad);
                        let mut local_state = world.slots[slot_idx].local_state.clone();
                        let mut emitter = EffectEmitter::new(&mut effects);
                        self.squad[slot_idx].kit.resolve_cue(
                            &mut local_state,
                            cue,
                            view,
                            &mut emitter,
                        );
                        world.slots[slot_idx].local_state = local_state;
                    }
                    self.process_effects_and_facts(
                        world,
                        slot_idx,
                        program_index,
                        cast_kind,
                        pending_sp_convert_milli,
                        effects,
                    );
                    world.record_hud_keyframe(self.squad);
                    self.ensure_controller_attacking(world);
                }
                EventPayload::PlungeHit {
                    slot,
                    program_index,
                } => {
                    let slot_idx = slot as usize;
                    let s = &self.squad[slot_idx];
                    let consumed_field_key = world.consume_plunge_field();
                    if let Some(fkey) = consumed_field_key
                        && world.trace.enabled
                    {
                        let prefix = format!("field_{fkey}_");
                        for sp in &mut world.trace.buff_spans {
                            if sp.key.starts_with(&prefix) && sp.end_combat_ms > now {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                    }

                    let hit = HitOrder::new(
                        s.plunge_elem,
                        s.plunge_mult,
                        HitSkillKind::Attack,
                        "下落攻击",
                        5.0,
                    );
                    let prev_prog = world.trace.active_program_index;
                    let prev_slot = world.trace.active_press_slot;
                    if program_index.is_some() {
                        world.trace.active_program_index = program_index;
                        world.trace.active_press_slot = Some(slot);
                    }
                    let mut facts = vec![CombatFact::PlungeImpact { consumed_field_key }];
                    deal_hit_damage(world, slot_idx, self.squad, &hit, false, &mut facts);
                    self.broadcast_facts(world, facts);

                    world.trace.active_program_index = prev_prog;
                    world.trace.active_press_slot = prev_slot;
                    world.record_hud_keyframe(self.squad);
                    self.ensure_controller_attacking(world);
                }
                EventPayload::FieldExpiry {
                    owner_slot,
                    key,
                    opened_combat_ms,
                } => {
                    if let Some(pos) = world.active_fields.iter().position(|f| {
                        f.owner_slot == owner_slot
                            && f.key == key
                            && f.opened_combat_ms == opened_combat_ms
                    }) {
                        world.active_fields.remove(pos);
                        self.broadcast_facts(
                            world,
                            vec![CombatFact::FieldExpired { owner_slot, key }],
                        );
                        world.record_hud_keyframe(self.squad);
                        self.ensure_controller_attacking(world);
                    }
                }
                EventPayload::DamagePoolExpiry {
                    owner_slot,
                    opened_combat_ms,
                } => {
                    if let Some(pos) = world.target.damage_pools.iter().position(|p| {
                        p.owner_slot == owner_slot && p.opened_combat_ms == opened_combat_ms
                    }) {
                        let pool = world.target.damage_pools.remove(pos);
                        self.pools_settled_completed += 1;
                        let mut facts = Vec::new();
                        settle_fixed_true_damage(
                            world,
                            owner_slot as usize,
                            self.squad,
                            pool.accumulated,
                            5.0,
                            "真伤池自然结算",
                            &mut facts,
                        );
                        if !facts.is_empty() {
                            self.broadcast_facts(world, facts);
                        }
                        world.record_hud_keyframe(self.squad);
                    }
                }
            }
        }
    }

    pub(super) fn step_forward_until_next_tick(
        &mut self,
        world: &mut WorldState,
        max_combat_ms: u64,
    ) -> bool {
        self.ensure_controller_attacking(world);
        self.fire_due_events_at_now(world);

        let now = world.clock.combat_ms;
        if now >= max_combat_ms {
            return false;
        }

        let mut target_ms = max_combat_ms;
        if let Some(h) = self.horizon_combat_ms {
            target_ms = target_ms.min(h);
        }
        if now >= target_ms {
            return false;
        }

        if let Some(top) = self.queue.peek() {
            target_ms = target_ms.min(top.at_combat_ms);
        }
        if world.clock.elapsed_ms < self.next_input_ready_elapsed_ms {
            let need_elapsed = self.next_input_ready_elapsed_ms - world.clock.elapsed_ms;
            target_ms = target_ms.min(now + need_elapsed);
        }
        if let Some((_, until)) = world.forced_controller
            && until > now
        {
            target_ms = target_ms.min(until);
        }
        for (i, sw) in world.slots.iter().enumerate() {
            if sw.actor_busy_until_ms > now {
                target_ms = target_ms.min(sw.actor_busy_until_ms);
            }
            if sw.ult_cd_until_ms > now {
                target_ms = target_ms.min(sw.ult_cd_until_ms);
            }
            let cd_rem = world.combo_cd_remain_ms(i);
            if cd_rem > 0 {
                target_ms = target_ms.min(now + cd_rem);
            }
        }
        for sp_mark in [15_000, 25_000, 50_000, 100_000, 200_000, 300_000] {
            if world.sp_milli < sp_mark {
                let deficit = sp_mark - world.sp_milli;
                let ms_needed = (deficit + 7) / 8;
                target_ms = target_ms.min(now + (ms_needed as u64).max(1));
                break;
            }
        }
        target_ms = target_ms.min(now + 50);

        if target_ms <= now {
            self.fire_due_events_at_now(world);
            return true;
        }
        world.advance_combat_time(target_ms - now);
        self.fire_due_events_at_now(world);
        self.ensure_controller_attacking(world);
        true
    }
}

#[derive(Clone)]
pub struct SimStepper<'a> {
    pub world: WorldState,
    pub(super) ctx: SchedulerCtx<'a>,
    pub scenario: ScenarioMode,
    pub button_press_count: u32,
    pub any_blocked: bool,
    pub last_instruction_was_takeover_ult: bool,
}

impl<'a> SimStepper<'a> {
    pub fn new(
        squad: &'a [SquadSlotStatic],
        target: &TargetInput,
        scenario: ScenarioMode,
        horizon_combat_ms: Option<u64>,
        base_controller_slot: u8,
        enable_trace: bool,
        program_len: usize,
    ) -> Self {
        let mut world = WorldState::new(
            squad,
            target,
            scenario,
            base_controller_slot,
            enable_trace,
            program_len,
        );
        world.record_hud_keyframe(squad);

        let mut ctx = SchedulerCtx {
            squad,
            horizon_combat_ms,
            queue: BinaryHeap::new(),
            next_seq: 1,
            controller_chain_gen: 1,
            controller_stage_idx: 0,
            controller_swing_in_flight: false,
            active_chain_span_idx: None,
            active_chain_hit_landed: false,
            final_strikes_completed: 0,
            pools_settled_completed: 0,
            next_input_ready_elapsed_ms: 0,
            named_timer_gen: [[0; 4]; 4],
        };
        ctx.ensure_controller_attacking(&mut world);

        Self {
            world,
            ctx,
            scenario,
            button_press_count: 0,
            any_blocked: false,
            last_instruction_was_takeover_ult: false,
        }
    }

    #[inline]
    pub fn squad(&self) -> &'a [SquadSlotStatic] {
        self.ctx.squad
    }

    #[inline]
    pub fn has_pending_active_cues(&self) -> bool {
        self.ctx.has_pending_active_cues()
    }

    pub fn flush_now(&mut self) {
        self.ctx.fire_due_events_at_now(&mut self.world);
        self.ctx.ensure_controller_attacking(&mut self.world);
    }

    pub fn controller_chain_progress(&self) -> (u8, u8, bool) {
        let ctrl_slot = self.world.current_controller_slot() as usize;
        let total = if let Some(ctrl_static) = self.ctx.squad.get(ctrl_slot) {
            let view = self.world.make_world_view(ctrl_slot, self.ctx.squad);
            ctrl_static
                .kit
                .attack_chain_spec(&self.world.slots[ctrl_slot].local_state, view)
                .stage_count
                .clamp(1, 6)
        } else {
            4
        };
        (
            self.ctx.controller_stage_idx % total,
            total,
            self.ctx.controller_swing_in_flight,
        )
    }

    pub fn advance_until_next_decision_event(&mut self, max_wait_combat_ms: u64) -> bool {
        self.flush_now();
        if max_wait_combat_ms == 0 {
            return false;
        }
        let start_cb = self.world.clock.combat_ms;
        let start_fs = self.ctx.final_strikes_completed;
        let start_prompts = self.world.combo_prompts.len();
        let start_sp_bucket = self.world.sp_milli / 25_000;
        let raw_cap = start_cb.saturating_add(max_wait_combat_ms);
        let cap = self
            .ctx
            .horizon_combat_ms
            .map(|h| h.min(raw_cap))
            .unwrap_or(raw_cap);
        if start_cb >= cap {
            return false;
        }
        while self.world.clock.combat_ms < cap {
            if !self.ctx.step_forward_until_next_tick(&mut self.world, cap) {
                break;
            }
            if self.ctx.final_strikes_completed > start_fs
                || self.world.combo_prompts.len() > start_prompts
                || (self.world.sp_milli / 25_000) > start_sp_bucket
            {
                break;
            }
        }
        self.flush_now();
        self.world.clock.combat_ms > start_cb
    }

    pub fn advance_by_combat_ms(&mut self, delta_combat_ms: u64) {
        if delta_combat_ms == 0 {
            self.flush_now();
            return;
        }
        let raw_end = self.world.clock.combat_ms.saturating_add(delta_combat_ms);
        let cap = self
            .ctx
            .horizon_combat_ms
            .map(|h| h.min(raw_end))
            .unwrap_or(raw_end);
        while self.world.clock.combat_ms < cap {
            if !self.ctx.step_forward_until_next_tick(&mut self.world, cap) {
                break;
            }
        }
        self.flush_now();
    }

    pub fn describe_slot_moves(&self, slot_idx: usize, include_plunge: bool, list: &mut MoveList) {
        list.items.clear();
        let view = self.world.make_world_view(slot_idx, self.ctx.squad);
        self.ctx.squad[slot_idx].kit.describe_moves(
            &self.world.slots[slot_idx].local_state,
            view,
            list,
        );
        if include_plunge {
            list.items
                .push(make_plunge_move_descriptor(&self.world, slot_idx));
        }
    }

    pub fn finish(
        mut self,
        cue_records: Vec<ExecutedCueRecord>,
        executed_mask: Vec<bool>,
    ) -> SimulationResult {
        match self.ctx.horizon_combat_ms {
            Some(h) => {
                while self.world.clock.combat_ms < h {
                    if !self.ctx.step_forward_until_next_tick(&mut self.world, h) {
                        break;
                    }
                }
            }
            None => {
                // Dynamic tail drain:
                // Finish all active actor spans, active forced-controller takeover windows,
                // scheduled active skill/follow-up cues, unplunged water-graphic field waves,
                // and any open non-zero DamageRecordingPool at its real expiry timestamp
                // (NEVER cashing out unexpired 20s pools for free!).
                let safety_cap = self.world.clock.combat_ms.saturating_add(60_000);
                loop {
                    self.ctx.fire_due_events_at_now(&mut self.world);
                    let now = self.world.clock.combat_ms;
                    if now >= safety_cap {
                        break;
                    }

                    let mut needed_until = now;
                    for sw in &self.world.slots {
                        needed_until = needed_until.max(sw.actor_busy_until_ms);
                    }
                    // Drain remaining forced-controller takeover unless an explicit `HoldKind::EndTakeover`
                    // cleared `world.forced_controller` to exit early and start the next rotation sooner.
                    if let Some((_, until)) = self.world.forced_controller
                        && until > now
                    {
                        needed_until = needed_until.max(until);
                    }
                    for ev in &self.ctx.queue {
                        if self.ctx.is_event_live(&ev.payload)
                            && matches!(
                                ev.payload,
                                EventPayload::OperatorCue {
                                    drains_tail: true,
                                    ..
                                } | EventPayload::PlungeHit { .. }
                            )
                        {
                            needed_until = needed_until.max(ev.at_combat_ms);
                        }
                    }
                    for f in &self.world.active_fields {
                        if f.consume_on_plunge && f.expires_combat_ms > now {
                            needed_until = needed_until.max(f.expires_combat_ms);
                        }
                    }
                    for pool in &self.world.target.damage_pools {
                        if pool.accumulated > 0.0 && pool.expires_combat_ms > now {
                            needed_until = needed_until.max(pool.expires_combat_ms);
                        }
                    }

                    let cap = needed_until.min(safety_cap);
                    if cap <= now {
                        break;
                    }
                    if !self.ctx.step_forward_until_next_tick(&mut self.world, cap) {
                        break;
                    }
                }
                self.ctx.fire_due_events_at_now(&mut self.world);
                self.ctx.cancel_controller_swing(&mut self.world, false);
            }
        }

        self.world.record_hud_keyframe(self.ctx.squad);

        SimulationResult {
            world: self.world,
            cue_records,
            executed_mask,
            button_press_count: self.button_press_count,
            any_blocked: self.any_blocked,
        }
    }
}

pub fn execute_program(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_combat_ms: Option<u64>,
    base_controller_slot: u8,
    program: &[ProgramInstruction],
    enable_trace: bool,
) -> SimulationResult {
    let mut stepper = SimStepper::new(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        base_controller_slot,
        enable_trace,
        program.len(),
    );

    let mut cue_records = if enable_trace {
        Vec::with_capacity(program.len())
    } else {
        Vec::new()
    };
    let mut executed_mask = Vec::with_capacity(program.len());
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };

    for (prog_idx, inst) in program.iter().enumerate() {
        let ok = stepper.step_instruction(
            prog_idx,
            inst,
            enable_trace,
            &mut cue_records,
            &mut move_scratch,
        );
        executed_mask.push(ok);
    }

    stepper.finish(cue_records, executed_mask)
}
