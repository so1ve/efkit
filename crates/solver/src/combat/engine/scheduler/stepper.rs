use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::combat::api::{
    ChainStageSpan, ControllerSpanKind, Elem, ProgramInstruction, ScenarioMode,
    TacticalItemTriggerReport, TargetInput,
};
use crate::combat::engine::damage::{
    BuffOrigin, DamageKind, FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage,
    upsert_buff,
};
use crate::combat::engine::observers::{SimObservers, TraceSink};
use crate::combat::engine::world::{CastContext, MAX_SP_MILLI, SquadSlotStatic, WorldState};
use crate::combat::operators::{
    CombatFact, EffectEmitter, EnergySourceTag, HitOrder, HitSkillKind, LocalCueEnum, MoveList,
};

use super::SimulationResult;
use super::effects::CueEffectBatch;
use super::instruction::{
    apply_world_move_blocks, make_plunge_move_descriptor, make_switch_controller_move_descriptor,
    resolve_plunge_stance_block_key,
};

const ENEMY_ATTACK_PERIOD_MS: u64 = 3_000;
const FINISHER_DURATION_MS: u64 = 950;
const FINISHER_HIT_OFFSET_MS: u64 = 480;

#[derive(Clone, Debug)]
pub(super) enum EventPayload {
    EnemyAttack,
    TeamHeal {
        healer: usize,
        amount: f64,
    },
    EnemyCharge,
    TacticalItemFinish {
        slot: u8,
        trigger_elapsed_ms: u64,
        trigger_combat_ms: u64,
        charge_index: u8,
    },
    AttackStageHit {
        chain_gen: u32,
        slot: u8,
        swing_started_combat_ms: u64,
        enhanced_stage: Option<u8>,
        next_stage_index: u8,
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
    },
    OperatorCue {
        slot: u8,
        cue: LocalCueEnum,
        press_slot: Option<u8>,
        program_index: Option<usize>,
        cast: CastContext,
        opens_damage_pool: bool,
        pending_sp_convert_milli: i64,
        drains_tail: bool,
        named_timer: Option<(u8, u16)>,
    },
    PlungeHit {
        slot: u8,
        program_index: Option<usize>,
    },
    FieldExpiry {
        program_index: Option<usize>,
        press_slot: Option<u8>,
        owner_slot: u8,
        key: &'static str,
        opened_combat_ms: u64,
    },
    DamagePoolExpiry {
        program_index: Option<usize>,
        press_slot: Option<u8>,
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

pub(super) struct SchedulerCtx<'a> {
    pub(super) squad: &'a [SquadSlotStatic],
    scenario: ScenarioMode,
    pub(super) horizon_combat_ms: Option<u64>,
    pub(super) queue: BinaryHeap<ScheduledEvent>,
    pub(super) next_seq: u64,
    pub(super) controller_chain_gen: u32,
    pub(super) controller_stage_idx: u8,
    pub(super) controller_swing_in_flight: bool,
    pub(super) active_chain_span_idx: Option<usize>,
    pub(super) stage_hit_settled: bool,
    pub(super) guard_until_ms: [u64; 4],
    pub(super) counters: Vec<(usize, EventPayload)>,
    pub(super) final_strikes_completed: u32,
    pub(super) pools_settled_completed: u32,
    pub(super) next_input_ready_elapsed_ms: u64,
    pub(super) named_timer_gen: [[u16; 4]; 4],
}

impl<'a> Clone for SchedulerCtx<'a> {
    fn clone(&self) -> Self {
        Self {
            squad: self.squad,
            scenario: self.scenario,
            horizon_combat_ms: self.horizon_combat_ms,
            queue: self.queue.clone(),
            next_seq: self.next_seq,
            controller_chain_gen: self.controller_chain_gen,
            controller_stage_idx: self.controller_stage_idx,
            controller_swing_in_flight: self.controller_swing_in_flight,
            active_chain_span_idx: self.active_chain_span_idx,
            stage_hit_settled: self.stage_hit_settled,
            guard_until_ms: self.guard_until_ms,
            counters: self.counters.clone(),
            final_strikes_completed: self.final_strikes_completed,
            pools_settled_completed: self.pools_settled_completed,
            next_input_ready_elapsed_ms: self.next_input_ready_elapsed_ms,
            named_timer_gen: self.named_timer_gen,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.squad = source.squad;
        self.scenario = source.scenario;
        self.horizon_combat_ms = source.horizon_combat_ms;
        self.queue.clone_from(&source.queue);
        self.next_seq = source.next_seq;
        self.controller_chain_gen = source.controller_chain_gen;
        self.controller_stage_idx = source.controller_stage_idx;
        self.controller_swing_in_flight = source.controller_swing_in_flight;
        self.active_chain_span_idx = source.active_chain_span_idx;
        self.stage_hit_settled = source.stage_hit_settled;
        self.guard_until_ms = source.guard_until_ms;
        self.counters.clone_from(&source.counters);
        self.final_strikes_completed = source.final_strikes_completed;
        self.pools_settled_completed = source.pools_settled_completed;
        self.next_input_ready_elapsed_ms = source.next_input_ready_elapsed_ms;
        self.named_timer_gen = source.named_timer_gen;
    }
}

impl<'a> SchedulerCtx<'a> {
    pub(super) fn finish_named_cue(&mut self, owner: usize, timer_slot: u8) -> CastContext {
        let generation = &mut self.named_timer_gen[owner][timer_slot as usize];
        let cast = self
            .queue
            .iter()
            .find_map(|ev| match &ev.payload {
                EventPayload::OperatorCue {
                    slot,
                    cast,
                    named_timer: Some(timer),
                    ..
                } if *slot as usize == owner && *timer == (timer_slot, *generation) => Some(*cast),
                _ => None,
            })
            .expect("active named timer must have a scheduled cue");
        *generation = generation.wrapping_add(1);
        cast
    }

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
        reset_stage_to_zero: bool,
        trace: Option<&mut TraceSink>,
    ) {
        self.controller_chain_gen = self.controller_chain_gen.wrapping_add(1);
        self.controller_swing_in_flight = false;
        if reset_stage_to_zero {
            self.controller_stage_idx = 0;
        }
        if let Some(span_idx) = self.active_chain_span_idx.take()
            && !self.stage_hit_settled
            && let Some(trace) = trace
            && span_idx + 1 == trace.controller_chains.len()
        {
            trace.controller_chains.pop();
            trace.chain_source_program.pop();
        }
        self.stage_hit_settled = false;
    }

    pub(super) fn ensure_controller_attacking(
        &mut self,
        world: &WorldState,
        trace: Option<&mut TraceSink>,
    ) {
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
        if now < world.active_slots()[ctrl_slot].actor_busy_until_ms {
            return;
        }

        let spec = ctrl_static
            .kit
            .attack_chain_spec(&world.active_slots()[ctrl_slot].local_state, now);
        if spec.stage_count == 0 {
            return;
        }
        let count = spec.stage_count;
        let s_idx = self.controller_stage_idx % count;
        let stage = spec.stages[s_idx as usize];
        let is_finisher_swing = ctrl_static.finisher_mult.is_some() && world.target.finisher_ready;
        let (dur, hit_off) = if is_finisher_swing {
            (FINISHER_DURATION_MS, FINISHER_HIT_OFFSET_MS)
        } else {
            let d = stage.duration_combat_ms.max(120) as u64;
            let h = (stage.hit_offset_combat_ms as u64).clamp(50, d.saturating_sub(10));
            (d, h)
        };

        let span_trace_idx = if let Some(trace) = trace {
            let idx = trace.controller_chains.len();
            trace.chain_source_program.push(None);
            trace.controller_chains.push(ChainStageSpan {
                slot: ctrl_static.slot,
                operator_id: ctrl_static.operator_id.to_string(),
                stage_index: s_idx + 1,
                total_stages: count,
                // Only a settled hit can be a final strike. The horizon may cut this stage short.
                is_final_strike: false,
                is_enhanced_form: !is_finisher_swing && spec.is_enhanced_form,
                is_finisher: is_finisher_swing,
                is_aerial: false,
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
        self.stage_hit_settled = false;
        let cgen = self.controller_chain_gen;

        self.push_event(
            now + hit_off,
            20,
            EventPayload::AttackStageHit {
                chain_gen: cgen,
                slot: ctrl_slot as u8,
                swing_started_combat_ms: now,
                enhanced_stage: spec.is_enhanced_form.then_some(s_idx + 1),
                next_stage_index: (s_idx + 1) % count,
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
            EventPayload::AttackStageEnd { chain_gen: cgen },
        );
    }

    pub(super) fn shift_in_flight_chain_for_cinematic(
        &self,
        press_cb: u64,
        stop_ms: u32,
        trace: &mut TraceSink,
    ) {
        if stop_ms == 0 {
            return;
        }
        let add_el = stop_ms as u64;
        if let Some(span_idx) = self.active_chain_span_idx
            && let Some(span) = trace.controller_chains.get_mut(span_idx)
        {
            span.end_elapsed_ms += add_el;
            if !self.stage_hit_settled {
                span.hit_elapsed_ms += add_el;
            }
        }
        for sp in &mut trace.buff_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
        for record in &mut trace.cue_records {
            if record.release_combat_ms > press_cb {
                record.release_elapsed_ms += add_el;
            }
        }
        for sp in &mut trace.actor_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
        for sp in &mut trace.stance_spans {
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

    pub(super) fn has_pending_pool(&self) -> bool {
        self.queue.iter().any(|ev| {
            matches!(
                ev.payload,
                EventPayload::OperatorCue {
                    opens_damage_pool: true,
                    ..
                }
            )
        })
    }

    pub(super) fn has_pending_active_cues(&self) -> bool {
        self.queue.iter().any(|ev| {
            matches!(
                ev.payload,
                EventPayload::OperatorCue {
                    drains_tail: true,
                    ..
                } | EventPayload::PlungeHit { .. }
            ) && self.is_event_live(&ev.payload)
        })
    }

    pub(super) fn pending_tactical_energy_slot(
        &self,
        world: &WorldState,
        slot_idx: usize,
        deadline_cb: u64,
    ) -> Option<u8> {
        if !self.squad[slot_idx].accepts_sp_convert {
            return None;
        }
        let items = world.tactical_items()?;
        let now = world.clock.combat_ms;
        let slot_has_pending = |i: usize| -> bool {
            let holder = &self.squad[i];
            let rt = &items[i];
            let Some(item) = holder.panel.tactical_item else {
                return false;
            };
            if i != slot_idx && !item.is_team {
                return false;
            }
            if !holder.accepts_sp_convert {
                return false;
            }
            if rt.in_flight {
                return self.queue.iter().any(|ev| {
                    ev.at_combat_ms <= deadline_cb
                        && matches!(
                            ev.payload,
                            EventPayload::TacticalItemFinish { slot, .. }
                                if usize::from(slot) == i
                        )
                });
            }
            if world.effective_energy_milli(i).saturating_mul(1000)
                >= world.active_slots()[i]
                    .ult_cost_milli
                    .saturating_mul(i64::from(item.threshold_ratio_milli))
            {
                return false;
            }
            let charge_ready_ms = if rt.charges_left > 0 {
                now
            } else if rt.recover_at_ms > 0 && item.recover_upper_count > 0 {
                u64::from(rt.recover_at_ms)
            } else {
                return false;
            };
            let trigger_ms = now
                .max(charge_ready_ms)
                .max(u64::from(rt.cooldown_until_ms))
                .max(world.active_slots()[i].energy_lock_until_ms);
            let land_ms = trigger_ms.saturating_add(u64::from(item.cast_time_ms));
            land_ms <= deadline_cb
        };
        if slot_has_pending(slot_idx) {
            return Some(self.squad[slot_idx].slot);
        }
        (0..self.squad.len())
            .find(|&i| i != slot_idx && slot_has_pending(i))
            .map(|i| self.squad[i].slot)
    }

    pub(super) fn has_pending_tactical_energy(
        &self,
        world: &WorldState,
        slot_idx: usize,
        deadline_cb: u64,
    ) -> bool {
        self.pending_tactical_energy_slot(world, slot_idx, deadline_cb)
            .is_some()
    }

    pub(super) fn check_tactical_items(&mut self, world: &mut WorldState) {
        if world.tactical_items().is_none() {
            return;
        }
        let now = world.clock.combat_ms;
        let trigger_elapsed_ms = world.clock.elapsed_ms;
        for (i, slot) in self.squad.iter().enumerate() {
            let Some(item) = slot.panel.tactical_item else {
                continue;
            };
            let energy_lock_until_ms = world.active_slots()[i].energy_lock_until_ms;
            let rt = &mut world.tactical_items_mut().unwrap()[i];
            if rt.charges_left == 0 && rt.recover_at_ms > 0 && now >= u64::from(rt.recover_at_ms) {
                rt.charges_left = item.recover_upper_count.min(item.max_charges);
                rt.recover_at_ms = 0;
            }
            if !slot.accepts_sp_convert
                || now < energy_lock_until_ms
                || rt.in_flight
                || rt.charges_left == 0
                || now < u64::from(rt.cooldown_until_ms)
                || world.effective_energy_milli(i).saturating_mul(1000)
                    >= world.active_slots()[i]
                        .ult_cost_milli
                        .saturating_mul(i64::from(item.threshold_ratio_milli))
            {
                continue;
            }
            let rt = &mut world.tactical_items_mut().unwrap()[i];
            rt.in_flight = true;
            rt.charges_left -= 1;
            self.push_event(
                now + u64::from(item.cast_time_ms),
                12,
                EventPayload::TacticalItemFinish {
                    slot: i as u8,
                    trigger_elapsed_ms,
                    trigger_combat_ms: now,
                    charge_index: item.max_charges - rt.charges_left,
                },
            );
        }
    }

    pub(super) fn cancel_tactical_item_cast(&mut self, world: &mut WorldState, slot_idx: usize) {
        if let Some(items) = world.tactical_items_mut()
            && items[slot_idx].in_flight
        {
            let rt = &mut items[slot_idx];
            rt.in_flight = false;
            rt.charges_left += 1;
            self.queue.retain(|ev| {
                !matches!(ev.payload, EventPayload::TacticalItemFinish { slot, .. }
                    if usize::from(slot) == slot_idx)
            });
        }
    }

    pub(super) fn fire_due_events_at_now(
        &mut self,
        world: &mut WorldState,
        observers: &mut SimObservers<'_>,
    ) {
        let now = world.clock.combat_ms;
        if world
            .forced_controller
            .is_some_and(|(_, until)| until <= now)
        {
            world.forced_controller = None;
            self.cancel_controller_swing(true, observers.trace_mut());
            if let Some(trace) = observers.trace_mut()
                && let Some(ctrl_s) = self.squad.get(usize::from(world.base_controller_slot))
            {
                trace.record_controller_transition(
                    ctrl_s.slot,
                    ctrl_s.operator_id,
                    ControllerSpanKind::Base,
                    None,
                    world.clock,
                );
            }
        }
        if let Some(tick) = world.target.burning.as_deref_mut()
            && tick.next_tick_ms.get() == now
        {
            let burn = *tick;
            let level = world.target.primary.burning_level;
            if now + 1_000 <= world.target.primary.burning_until_ms {
                tick.next_tick_ms = std::num::NonZeroU64::new(now + 1_000).unwrap();
            } else {
                world.target.burning = None;
            }
            let hit = HitOrder::new(
                Elem::Fire,
                0.12 * (1.0 + f64::from(level)) * burn.enh_rate,
                HitSkillKind::Other,
                "reaction_burning_tick",
                0.0,
            );
            let mut facts = crate::combat::operators::FactList::new();
            if let Some(trace) = observers.trace_mut() {
                trace.active_program_index = trace.burning_program_index;
                trace.active_press_slot = Some(burn.source_slot);
            }
            deal_hit_damage(
                world,
                burn.source_slot as usize,
                self.squad,
                &hit,
                DamageKind::Arts,
                &mut facts,
                observers,
            );
            if let Some(trace) = observers.trace_mut() {
                trace.active_program_index = None;
                trace.active_press_slot = None;
            }
        }
        while let Some(top) = self.queue.peek() {
            if top.at_combat_ms > now {
                break;
            }
            let ev = self.queue.pop().unwrap();
            match ev.payload {
                EventPayload::TacticalItemFinish {
                    slot,
                    trigger_elapsed_ms,
                    trigger_combat_ms,
                    charge_index,
                } => {
                    let slot_idx = usize::from(slot);
                    let holder = &self.squad[slot_idx];
                    let item = holder
                        .panel
                        .tactical_item
                        .expect("tactical item must be equipped");
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.stats.tactical_item_uses = sw.stats.tactical_item_uses.saturating_add(1);
                    let rt = &mut world.tactical_items_mut().unwrap()[slot_idx];
                    rt.in_flight = false;
                    rt.cooldown_until_ms =
                        (now + u64::from(item.cooldown_ms)).min(u64::from(u32::MAX)) as u32;
                    if rt.charges_left == 0
                        && item.recover_upper_count > 0
                        && item.recover_time_ms > 0
                    {
                        rt.recover_at_ms =
                            (now + u64::from(item.recover_time_ms)).min(u64::from(u32::MAX)) as u32;
                    }
                    let recipients = if item.is_team {
                        0..self.squad.len()
                    } else {
                        slot_idx..slot_idx + 1
                    };
                    for i in recipients {
                        if self.squad[i].accepts_sp_convert {
                            let amount = world.active_slots()[i].ult_cost_milli
                                * i64::from(item.energy_ratio_milli)
                                / 1000;
                            world.grant_energy(
                                i,
                                self.squad,
                                amount,
                                EnergySourceTag::TacticalItem,
                            );
                        }
                    }
                    if let Some(trace) = observers.trace_mut() {
                        trace.tactical_item_events.push(TacticalItemTriggerReport {
                            slot: holder.slot,
                            operator_id: holder.operator_id.to_string(),
                            item_id: item.id.to_string(),
                            trigger_elapsed_ms,
                            trigger_combat_ms,
                            land_elapsed_ms: world.clock.elapsed_ms,
                            land_combat_ms: now,
                            energy_ratio: f64::from(item.energy_ratio_milli) / 1000.0,
                            is_team: item.is_team,
                            charge_index,
                            charges_max: item.max_charges,
                        });
                        world.record_hud_keyframe(self.squad, trace);
                    }
                }
                EventPayload::TeamHeal { healer, amount } => {
                    let mut facts = crate::combat::operators::FactList::new();
                    for recipient in 0..self.squad.len() {
                        self.heal(
                            world,
                            super::healing::Heal {
                                healer,
                                recipient,
                                amount,
                                source: None,
                            },
                            &mut facts,
                            observers,
                        );
                    }
                    self.broadcast_facts(world, Some(healer as u8), facts, observers);
                }
                EventPayload::EnemyCharge => {
                    self.push_event(now + ENEMY_ATTACK_PERIOD_MS, 15, EventPayload::EnemyCharge);
                    if world.target.can_attack(now) {
                        world.target.charging = true;
                        self.broadcast_facts(
                            world,
                            None,
                            smallvec::smallvec![CombatFact::EnemyCharging],
                            observers,
                        );
                    } else {
                        world.target.interrupted = true;
                    }
                }
                EventPayload::EnemyAttack => {
                    self.push_event(now + ENEMY_ATTACK_PERIOD_MS, 15, EventPayload::EnemyAttack);
                    world.target.charging = false;
                    if !std::mem::take(&mut world.target.interrupted)
                        && world.target.can_attack(now)
                    {
                        let blocked = self.guard_until_ms.iter().any(|&end| end > now);
                        while let Some((slot, counter)) = self.counters.pop() {
                            if self.guard_until_ms[slot] > now {
                                self.push_event(now, 16, counter);
                            }
                        }
                        let mut facts = crate::combat::operators::FactList::new();
                        let damaged = !blocked && world.take_enemy_hit(self.squad, &mut facts);
                        if damaged {
                            self.after_enemy_damage(world, &mut facts, observers);
                        }
                        facts.push(CombatFact::ControllerAttacked { blocked, damaged });
                        self.broadcast_facts(world, None, facts, observers);
                        if let Some(trace) = observers.trace_mut() {
                            world.record_hud_keyframe(self.squad, trace);
                        }
                    }
                }
                EventPayload::AttackStageHit {
                    chain_gen,
                    slot,
                    swing_started_combat_ms,
                    enhanced_stage,
                    next_stage_index,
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
                    self.stage_hit_settled = true;
                    let slot_idx = slot as usize;

                    let attacker = &self.squad[slot_idx];
                    let finisher = attacker
                        .finisher_mult
                        .filter(|_| world.target.finisher_ready);
                    // Preserve controller_stage_idx across an interrupting stagger Finisher
                    // so the active attack chain does not swallow its Final Strike stage.
                    if finisher.is_none() {
                        self.controller_stage_idx = next_stage_index;
                    } else {
                        let min_end_cb = swing_started_combat_ms + FINISHER_DURATION_MS;
                        if min_end_cb > now {
                            let new_gen = self.controller_chain_gen.wrapping_add(1);
                            self.controller_chain_gen = new_gen;
                            self.push_event(
                                min_end_cb,
                                30,
                                EventPayload::AttackStageEnd { chain_gen: new_gen },
                            );
                        }
                    }
                    let (elem, mult, poise, is_final_strike, sp_gain_milli) =
                        if let Some(power) = finisher {
                            world.target.finisher_ready = false;
                            let enemy = world.target.enemy;
                            let scale = enemy.and_then(|e| e.finisher_scale).unwrap_or(1.0);
                            let sp = enemy.map_or(0, |e| (e.break_atb * 1000.0).round() as i64);
                            (attacker.plunge_elem, power * scale, 0.0, false, sp)
                        } else {
                            (elem, mult, poise, is_final_strike, sp_gain_milli)
                        };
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
                        if finisher.is_some() {
                            "attack_finisher"
                        } else if is_final_strike {
                            "attack_final_strike"
                        } else {
                            "attack_chain"
                        },
                        poise,
                    );
                    hit.is_final_strike = is_final_strike;
                    if finisher.is_none() {
                        hit.extra_dmg_bonus = extra_dmg_bonus;
                        hit.hit_segments = hit_segments.max(1);
                    }

                    let mut facts = crate::combat::operators::FactList::new();
                    let dmg = deal_hit_damage(
                        world,
                        slot_idx,
                        self.squad,
                        &hit,
                        DamageKind::Direct,
                        &mut facts,
                        observers,
                    );
                    if let Some(sidx) = span_trace_idx
                        && let Some(trace) = observers.trace_mut()
                        && let Some(span) = trace.controller_chains.get_mut(sidx)
                    {
                        span.is_final_strike = is_final_strike;
                        if finisher.is_some() {
                            span.is_finisher = true;
                            span.is_enhanced_form = false;
                            let cur_dur = span.end_elapsed_ms.saturating_sub(span.start_elapsed_ms);
                            if cur_dur < FINISHER_DURATION_MS {
                                span.end_elapsed_ms += FINISHER_DURATION_MS - cur_dur;
                            }
                        }
                        span.damage = dmg;
                    }

                    if is_final_strike {
                        world.active_slots_mut()[slot_idx].stats.attack_chains += 1;
                        self.final_strikes_completed += 1;
                    } else if finisher.is_some() {
                        facts.push(CombatFact::FinisherImpact);
                    } else if let Some(stage) = enhanced_stage {
                        facts.push(CombatFact::EnhancedAttackImpact { slot, stage });
                    }
                    if !facts.is_empty() {
                        self.broadcast_facts(world, Some(slot), facts, observers);
                    }
                    if let Some(trace) = observers.trace_mut() {
                        world.record_hud_keyframe(self.squad, trace);
                    }
                }
                EventPayload::AttackStageEnd { chain_gen } => {
                    if chain_gen != self.controller_chain_gen {
                        continue;
                    }
                    self.controller_swing_in_flight = false;
                    self.active_chain_span_idx = None;
                    self.stage_hit_settled = false;
                    self.ensure_controller_attacking(world, observers.trace_mut());
                }
                EventPayload::OperatorCue {
                    slot,
                    cue,
                    press_slot,
                    program_index,
                    cast,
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
                    let mut effects = crate::combat::operators::EffectList::new();
                    {
                        let mut local_state =
                            std::mem::take(&mut world.active_slots_mut()[slot_idx].local_state);
                        let mut view = world.make_world_view(slot_idx, self.squad);
                        view.cast_link_stacks = cast.link_stacks;
                        let mut emitter = EffectEmitter::new(&mut effects);
                        self.squad[slot_idx].kit.resolve_cue(
                            &mut local_state,
                            cue,
                            view,
                            &mut emitter,
                        );
                        world.active_slots_mut()[slot_idx].local_state = local_state;
                    }
                    self.process_effects_and_facts(
                        world,
                        CueEffectBatch {
                            origin_slot: slot_idx,
                            press_slot,
                            program_index,
                            cast,
                            pending_sp_convert_milli,
                            effects,
                        },
                        observers,
                    );
                    if let Some(trace) = observers.trace_mut() {
                        world.record_hud_keyframe(self.squad, trace);
                    }
                    self.ensure_controller_attacking(world, observers.trace_mut());
                }
                EventPayload::PlungeHit {
                    slot,
                    program_index,
                } => {
                    let slot_idx = slot as usize;
                    let s = &self.squad[slot_idx];
                    let consumed_field_key = world.plunge_field();
                    if let Some(fkey) = consumed_field_key
                        && let Some(trace) = observers.trace_mut()
                    {
                        let prefix = format!("field_{fkey}_");
                        for sp in &mut trace.buff_spans {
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
                        "plunge",
                        5.0,
                    );
                    let prev_trace_ctx =
                        if let (Some(pidx), Some(trace)) = (program_index, observers.trace_mut()) {
                            let prev = (trace.active_program_index, trace.active_press_slot);
                            trace.active_program_index = Some(pidx);
                            trace.active_press_slot = Some(slot);
                            Some(prev)
                        } else {
                            None
                        };
                    let mut facts =
                        smallvec::smallvec![CombatFact::PlungeImpact { consumed_field_key }];
                    deal_hit_damage(
                        world,
                        slot_idx,
                        self.squad,
                        &hit,
                        DamageKind::Direct,
                        &mut facts,
                        observers,
                    );
                    self.broadcast_facts(world, Some(slot), facts, observers);
                    if let Some(key) = consumed_field_key {
                        world.close_field(key);
                    }

                    if let (Some((prev_prog, prev_slot)), Some(trace)) =
                        (prev_trace_ctx, observers.trace_mut())
                    {
                        trace.active_program_index = prev_prog;
                        trace.active_press_slot = prev_slot;
                    }
                    if let Some(trace) = observers.trace_mut() {
                        world.record_hud_keyframe(self.squad, trace);
                    }
                    self.ensure_controller_attacking(world, observers.trace_mut());
                }
                EventPayload::FieldExpiry {
                    program_index,
                    press_slot,
                    owner_slot,
                    key,
                    opened_combat_ms,
                } => {
                    if world.active_fields.iter().any(|f| {
                        f.owner_slot == owner_slot
                            && f.key == key
                            && f.opened_combat_ms == opened_combat_ms
                    }) {
                        let prev = observers.trace_mut().map(|trace| {
                            let prev = (trace.active_program_index, trace.active_press_slot);
                            trace.active_program_index = program_index;
                            trace.active_press_slot = press_slot;
                            prev
                        });
                        self.broadcast_facts(
                            world,
                            Some(owner_slot),
                            smallvec::smallvec![CombatFact::FieldExpired { owner_slot, key }],
                            observers,
                        );
                        if let (Some(prev), Some(trace)) = (prev, observers.trace_mut()) {
                            (trace.active_program_index, trace.active_press_slot) = prev;
                        }
                        world.active_fields.retain(|f| {
                            !(f.owner_slot == owner_slot
                                && f.key == key
                                && f.opened_combat_ms == opened_combat_ms)
                        });
                        if let Some(trace) = observers.trace_mut() {
                            world.record_hud_keyframe(self.squad, trace);
                        }
                        self.ensure_controller_attacking(world, observers.trace_mut());
                    }
                }
                EventPayload::DamagePoolExpiry {
                    program_index,
                    press_slot,
                    owner_slot,
                    opened_combat_ms,
                } => {
                    if let Some(pos) = world.target.damage_pools.iter().position(|p| {
                        p.owner_slot == owner_slot && p.opened_combat_ms == opened_combat_ms
                    }) {
                        let pool = world.target.damage_pools.remove(pos);
                        self.pools_settled_completed += 1;
                        let prev = observers.trace_mut().map(|trace| {
                            let prev = (trace.active_program_index, trace.active_press_slot);
                            trace.active_program_index = program_index;
                            trace.active_press_slot = press_slot;
                            prev
                        });
                        let mut facts = crate::combat::operators::FactList::new();
                        settle_fixed_true_damage(
                            world,
                            owner_slot as usize,
                            self.squad,
                            FixedTrueDamageOrder {
                                amount: pool.accumulated,
                                poise: pool.expiry_poise,
                                hit_key: pool.expiry_hit_key,
                            },
                            &mut facts,
                            observers,
                        );
                        if !facts.is_empty() {
                            self.broadcast_facts(world, Some(owner_slot), facts, observers);
                        }
                        if let (Some(prev), Some(trace)) = (prev, observers.trace_mut()) {
                            (trace.active_program_index, trace.active_press_slot) = prev;
                        }
                        if let Some(trace) = observers.trace_mut() {
                            world.record_hud_keyframe(self.squad, trace);
                        }
                    }
                }
            }
        }
        self.check_tactical_items(world);
    }

    pub(super) fn poll_until_next_tick(
        &mut self,
        world: &mut WorldState,
        max_combat_ms: u64,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        self.step_forward_until_next_event(
            world,
            max_combat_ms.min(world.clock.combat_ms + 50),
            observers,
        )
    }

    pub(super) fn step_forward_until_next_event(
        &mut self,
        world: &mut WorldState,
        max_combat_ms: u64,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        self.ensure_controller_attacking(world, observers.trace_mut());
        self.fire_due_events_at_now(world, observers);
        self.advance_to_next_event(world, max_combat_ms, observers)
    }

    // The instruction resolver has already run the current events before
    // inspecting its cue. Advance without processing that timestamp again.
    pub(super) fn advance_to_next_event(
        &mut self,
        world: &mut WorldState,
        max_combat_ms: u64,
        observers: &mut SimObservers<'_>,
    ) -> bool {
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

        if let Some(burn) = &world.target.burning {
            target_ms = target_ms.min(burn.next_tick_ms.get());
        }
        if let Some(top) = self.queue.peek() {
            target_ms = target_ms.min(top.at_combat_ms);
        }
        if world.clock.elapsed_ms < self.next_input_ready_elapsed_ms {
            let need_elapsed = self.next_input_ready_elapsed_ms - world.clock.elapsed_ms;
            target_ms = target_ms.min(now + need_elapsed);
        }
        if world.controller_switch_ready_ms > 0 {
            let ready_at = u64::from(world.controller_switch_ready_ms);
            if ready_at > now {
                target_ms = target_ms.min(ready_at);
            }
        }
        if let Some((_, until)) = world.forced_controller
            && until > now
        {
            target_ms = target_ms.min(until);
        }
        if observers.trace_enabled() {
            for p in world.combo_prompts.iter().flatten() {
                if p.expires_ms() > now {
                    target_ms = target_ms.min(p.expires_ms());
                }
            }
        }
        let tactical_items = world.tactical_items();
        for (i, sw) in world.active_slots().iter().enumerate() {
            if let Some(items) = tactical_items
                && self.squad[i].panel.tactical_item.is_some()
            {
                let rt = &items[i];
                if rt.charges_left == 0 {
                    let recover_at = u64::from(rt.recover_at_ms);
                    if recover_at > now {
                        target_ms = target_ms.min(recover_at);
                    }
                } else if !rt.in_flight {
                    for ready_at in [u64::from(rt.cooldown_until_ms), sw.energy_lock_until_ms] {
                        if ready_at > now {
                            target_ms = target_ms.min(ready_at);
                        }
                    }
                }
            }
            if sw.energy_lock_until_ms < target_ms
                && world.enhanced_form_until_ms(i, self.squad).is_some()
            {
                target_ms = sw.energy_lock_until_ms;
            }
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
        if target_ms <= now {
            self.fire_due_events_at_now(world, observers);
            return true;
        }
        let any_prompt_expired = world.advance_combat_time(target_ms - now);
        if any_prompt_expired && let Some(trace) = observers.trace_mut() {
            world.record_hud_keyframe(self.squad, trace);
        }
        self.fire_due_events_at_now(world, observers);
        self.ensure_controller_attacking(world, observers.trace_mut());
        true
    }
}

pub struct SimStepper<'a> {
    pub world: WorldState,
    pub(super) ctx: SchedulerCtx<'a>,
    pub button_press_count: u32,
    pub any_blocked: bool,
    /// Resolved policy key and whether this move starts a chain.
    pub last_derived_policy: Option<(&'static str, bool)>,
}

impl<'a> Clone for SimStepper<'a> {
    fn clone(&self) -> Self {
        Self {
            world: self.world.clone(),
            ctx: self.ctx.clone(),
            button_press_count: self.button_press_count,
            any_blocked: self.any_blocked,
            last_derived_policy: self.last_derived_policy,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.world.clone_from(&source.world);
        self.ctx.clone_from(&source.ctx);
        self.button_press_count = source.button_press_count;
        self.any_blocked = source.any_blocked;
        self.last_derived_policy = source.last_derived_policy;
    }
}

impl<'a> SimStepper<'a> {
    pub fn new(
        squad: &'a [SquadSlotStatic],
        target: &TargetInput,
        scenario: ScenarioMode,
        horizon_combat_ms: Option<u64>,
        base_controller_slot: u8,
    ) -> Self {
        Self::new_observed(
            squad,
            target,
            scenario,
            horizon_combat_ms,
            base_controller_slot,
            &mut SimObservers::none(),
        )
    }

    pub fn new_observed(
        squad: &'a [SquadSlotStatic],
        target: &TargetInput,
        scenario: ScenarioMode,
        horizon_combat_ms: Option<u64>,
        base_controller_slot: u8,
        observers: &mut SimObservers<'_>,
    ) -> Self {
        let mut world = WorldState::new(squad, target, scenario, base_controller_slot);
        if let Some(trace) = observers.trace_mut() {
            if let Some(ctrl_s) = squad.get(base_controller_slot as usize) {
                trace.record_controller_transition(
                    ctrl_s.slot,
                    ctrl_s.operator_id,
                    ControllerSpanKind::Base,
                    None,
                    world.clock,
                );
            }
            world.record_hud_keyframe(squad, trace);
        }

        let mut ctx = SchedulerCtx {
            squad,
            scenario,
            horizon_combat_ms,
            queue: BinaryHeap::new(),
            next_seq: 1,
            controller_chain_gen: 1,
            controller_stage_idx: 0,
            controller_swing_in_flight: false,
            active_chain_span_idx: None,
            stage_hit_settled: false,
            guard_until_ms: [0; 4],
            counters: Vec::new(),
            final_strikes_completed: 0,
            pools_settled_completed: 0,
            next_input_ready_elapsed_ms: 0,
            named_timer_gen: [[0; 4]; 4],
        };
        if let Some(heal) = crate::combat::equipment::hooks::on_enter_combat(
            squad.iter().map(|member| member.panel.weapon_passive),
            |owner, req| {
                upsert_buff(
                    &mut world,
                    owner,
                    BuffOrigin::Gear,
                    &req,
                    observers.trace_mut(),
                )
            },
        ) {
            ctx.push_event(
                heal.delay_ms,
                6,
                EventPayload::TeamHeal {
                    healer: heal.healer,
                    amount: heal.amount,
                },
            );
        }
        if target.conditions.enemy_attacks {
            let charge_ms = target.conditions.enemy_charge_ms.unwrap_or(800);
            if charge_ms > 0 {
                ctx.push_event(
                    ENEMY_ATTACK_PERIOD_MS
                        .saturating_sub(u64::from(charge_ms))
                        .max(1),
                    15,
                    EventPayload::EnemyCharge,
                );
            }
            ctx.push_event(ENEMY_ATTACK_PERIOD_MS, 15, EventPayload::EnemyAttack);
        }
        ctx.ensure_controller_attacking(&world, observers.trace_mut());
        ctx.check_tactical_items(&mut world);

        Self {
            world,
            ctx,
            button_press_count: 0,
            any_blocked: false,
            last_derived_policy: None,
        }
    }

    #[inline]
    pub fn squad(&self) -> &'a [SquadSlotStatic] {
        self.ctx.squad
    }

    pub fn horizon_combat_ms(&self) -> Option<u64> {
        self.ctx.horizon_combat_ms
    }

    pub fn scenario(&self) -> ScenarioMode {
        self.ctx.scenario
    }

    #[inline]
    pub fn has_pending_active_cues(&self) -> bool {
        self.ctx.has_pending_active_cues()
    }

    pub fn pending_active_cue_offsets_ms(&self, max_delta_ms: u64) -> smallvec::SmallVec<[u64; 3]> {
        let now = self.world.clock.combat_ms;
        let mut offsets: smallvec::SmallVec<[u64; 8]> = self
            .ctx
            .queue
            .iter()
            .filter(|ev| {
                ev.at_combat_ms > now
                    && ev.at_combat_ms <= now.saturating_add(max_delta_ms)
                    && matches!(
                        ev.payload,
                        EventPayload::OperatorCue {
                            drains_tail: true,
                            ..
                        } | EventPayload::PlungeHit { .. }
                    )
                    && self.ctx.is_event_live(&ev.payload)
            })
            .map(|ev| ev.at_combat_ms - now)
            .collect();
        offsets.sort_unstable();
        offsets.dedup();
        if offsets.len() <= 3 {
            offsets.into_iter().collect()
        } else {
            smallvec::smallvec![
                offsets[0],
                offsets[offsets.len() / 2],
                *offsets.last().unwrap()
            ]
        }
    }

    #[inline]
    pub fn controller_final_strike_can_trigger(
        &self,
        trigger: crate::combat::api::ComboTriggerKind,
    ) -> bool {
        self.world
            .controller_final_strike_can_trigger(self.ctx.squad, trigger)
    }

    #[inline]
    pub fn can_switch_controller_to(&self, slot_idx: usize) -> bool {
        make_switch_controller_move_descriptor(&self.world, slot_idx)
            .block
            .is_none()
    }

    #[inline]
    pub fn off_controller_enhanced_stance_slot(&self) -> Option<u8> {
        self.world
            .off_controller_enhanced_stance_slot(self.ctx.squad)
    }

    pub fn flush_now(&mut self) {
        let mut observers = SimObservers::none();
        self.ctx
            .fire_due_events_at_now(&mut self.world, &mut observers);
        self.ctx.ensure_controller_attacking(&self.world, None);
    }

    pub fn controller_chain_progress(&self) -> (u8, u8, bool) {
        let ctrl_slot = self.world.current_controller_slot() as usize;
        let total = if let Some(ctrl_static) = self.ctx.squad.get(ctrl_slot) {
            ctrl_static
                .kit
                .attack_chain_spec(
                    &self.world.active_slots()[ctrl_slot].local_state,
                    self.world.clock.combat_ms,
                )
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
        let start_prompts = self.world.active_prompt_count();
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
        let mut observers = SimObservers::none();
        while self.world.clock.combat_ms < cap {
            if !self
                .ctx
                .poll_until_next_tick(&mut self.world, cap, &mut observers)
            {
                break;
            }
            if self.ctx.final_strikes_completed > start_fs
                || self.world.active_prompt_count() > start_prompts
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
        let mut observers = SimObservers::none();
        while self.world.clock.combat_ms < cap {
            if !self
                .ctx
                .step_forward_until_next_event(&mut self.world, cap, &mut observers)
            {
                break;
            }
        }
        self.flush_now();
    }

    pub fn describe_slot_moves(&self, slot_idx: usize, include_plunge: bool, list: &mut MoveList) {
        list.items.clear();
        let view = self.world.make_world_view(slot_idx, self.ctx.squad);
        self.ctx.squad[slot_idx].kit.describe_moves(
            &self.world.active_slots()[slot_idx].local_state,
            view,
            list,
        );
        apply_world_move_blocks(&self.world, self.ctx.squad, slot_idx, list);
        if include_plunge {
            let mut desc = make_plunge_move_descriptor(&self.world, slot_idx);
            if !matches!(
                desc.block,
                Some(
                    crate::combat::operators::MoveBlock::RequiresOnFieldController
                        | crate::combat::operators::MoveBlock::NeedsField { .. }
                )
            ) && self.ctx.squad[slot_idx].kit.blocks_plunge(
                &self.world.active_slots()[slot_idx].local_state,
                self.world.clock.combat_ms,
            ) {
                let key = resolve_plunge_stance_block_key(&self.world, self.ctx.squad, slot_idx);
                desc.block = Some(crate::combat::operators::MoveBlock::AlreadyInStance { key });
            }
            list.items.push(desc);
        }
    }

    pub fn finish(self, executed_mask: Vec<bool>) -> SimulationResult {
        self.finish_observed(executed_mask, &mut SimObservers::none())
    }

    pub fn finish_observed(
        mut self,
        executed_mask: Vec<bool>,
        observers: &mut SimObservers<'_>,
    ) -> SimulationResult {
        self.finish_in_place(observers);
        SimulationResult {
            world: self.world,
            executed_mask,
            button_press_count: self.button_press_count,
            any_blocked: self.any_blocked,
        }
    }

    pub fn finish_in_place(&mut self, observers: &mut SimObservers<'_>) {
        match self.ctx.horizon_combat_ms {
            Some(h) => {
                while self.world.clock.combat_ms < h {
                    if !self
                        .ctx
                        .step_forward_until_next_event(&mut self.world, h, observers)
                    {
                        break;
                    }
                }
            }
            None => {
                // Drain active casts, enhanced forms, takeovers, and pending payoffs
                // through their actual end before scoring the loop.
                let safety_cap = self.world.clock.combat_ms.saturating_add(60_000);
                loop {
                    self.ctx.fire_due_events_at_now(&mut self.world, observers);
                    let now = self.world.clock.combat_ms;
                    if now >= safety_cap {
                        break;
                    }

                    let mut needed_until = now;
                    for (i, sw) in self.world.active_slots().iter().enumerate() {
                        needed_until = needed_until.max(sw.actor_busy_until_ms);
                        if let Some(until) = self.world.enhanced_form_until_ms(i, self.ctx.squad) {
                            needed_until = needed_until.max(until);
                        }
                    }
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
                                    | EventPayload::TacticalItemFinish { .. }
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
                    if !self
                        .ctx
                        .step_forward_until_next_event(&mut self.world, cap, observers)
                    {
                        break;
                    }
                }
                self.ctx.fire_due_events_at_now(&mut self.world, observers);
                self.ctx
                    .cancel_controller_swing(false, observers.trace_mut());
            }
        }

        if let Some(trace) = observers.trace_mut() {
            trace.finalize_controller_spans(self.world.clock);
            for sp in &mut trace.stance_spans {
                if sp.end_combat_ms > self.world.clock.combat_ms {
                    sp.end_combat_ms = self.world.clock.combat_ms;
                    sp.end_elapsed_ms = sp.end_elapsed_ms.min(self.world.clock.elapsed_ms);
                }
            }
            self.world.record_hud_keyframe(self.ctx.squad, trace);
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
) -> SimulationResult {
    execute_program_observed(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        base_controller_slot,
        program,
        &mut SimObservers::none(),
    )
}

pub fn execute_program_observed(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_combat_ms: Option<u64>,
    base_controller_slot: u8,
    program: &[ProgramInstruction],
    observers: &mut SimObservers<'_>,
) -> SimulationResult {
    let mut stepper = SimStepper::new_observed(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        base_controller_slot,
        observers,
    );

    let mut executed_mask = Vec::with_capacity(program.len());
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };

    for (prog_idx, inst) in program.iter().enumerate() {
        let ok = stepper.step_instruction_observed(prog_idx, inst, &mut move_scratch, observers);
        executed_mask.push(ok);
    }

    stepper.finish_observed(executed_mask, observers)
}
