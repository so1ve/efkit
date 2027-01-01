use crate::api::{ControllerSpanKind, DefenseSupportKind};
use crate::engine::damage::{
    BuffOrigin, DamageKind, FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage,
    upsert_buff,
};
use crate::engine::interpreter::{
    EvalContext, eval_buff_spec, eval_elem, eval_elem_opt, eval_expr, eval_hit_spec, eval_pred,
    eval_shield_output_bonus, pattern_matches, take_cast_weapon_stacks,
};
use crate::engine::observers::{SimEvent, SimSink, Source, StatusChangeKind};
use crate::engine::reactions::{
    ApplyInflictionArgs, ArtsAnomalyArgs, ConsumeAnomaliesArgs, ConsumeInflictionArgs, EventList,
    PhysAnomalyArgs, SyncEventDispatcher, apply_arts_infliction, apply_break_stacks,
    apply_phys_anomaly, consume_arts_anomalies, consume_arts_infliction, deal_physical_reaction,
    dispatch_buff_applied, make_header, trigger_forced_arts_anomaly,
};
use crate::engine::types::{HitOrder, ScheduledBlockCall, TargetAttachment};
use crate::engine::world::{
    ActiveFieldInstance, CastContext, DamagePoolInstance, OneShotSpRefundCoupon, SquadSlotStatic,
    WorldState,
};
use crate::rules::*;

use super::healing::Heal;
use super::stepper::{EventPayload, SchedulerCtx};

impl CastContext {
    pub fn begin(
        world: &mut WorldState,
        squad: &[SquadSlotStatic],
        slot: u8,
        kind: HitSkillKind,
    ) -> Self {
        let now = world.clock.combat_ms;
        let slot_idx = usize::from(slot);
        let weapon_stacks = take_cast_weapon_stacks(
            &squad[slot_idx].program,
            &mut world.active_slots_mut()[slot_idx].regs,
            kind,
            now,
        );
        let link_stacks = if matches!(kind, HitSkillKind::Battle | HitSkillKind::Ultimate) {
            std::mem::take(&mut world.link_stacks)
        } else {
            0
        };
        let bonus = world
            .buffs
            .iter()
            .position(|b| {
                b.owner_slot == slot
                    && b.expires_combat_ms > world.clock.combat_ms
                    && b.consume_on == BuffConsumeOn::NextCast(kind)
            })
            .map(|pos| {
                let buff = world.buffs.remove(pos);
                (buff.key, buff.value)
            });
        Self {
            kind,
            link_stacks,
            weapon_stacks,
            bonus,
        }
    }

    fn apply(self, hit: &mut HitOrder) {
        if hit.kind != self.kind {
            return;
        }
        hit.cast_bonus = self.bonus;
        hit.weapon_stacks = self.weapon_stacks;
        if self.link_stacks > 0 {
            let step = if self.kind == HitSkillKind::Battle {
                0.15
            } else {
                0.10
            };
            hit.link_mult = 1.0 + step * f64::from(1 + self.link_stacks);
        }
    }
}

pub(super) struct CueBlockBatch {
    pub(super) origin_slot: usize,
    pub(super) call: ScheduledBlockCall,
    pub(super) press_slot: Option<u8>,
    pub(super) program_index: Option<usize>,
    pub(super) cast: CastContext,
    pub(super) pending_sp_convert_milli: i64,
}

#[derive(Clone, Copy)]
struct ExecOrigin<'a> {
    slot_idx: usize,
    trigger_slot: Option<u8>,
    cast: CastContext,
    cue_args: [i32; 4],
    event: Option<&'a BattleEvent>,
}

impl SyncEventDispatcher for SchedulerCtx<'_> {
    fn dispatch_sync<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        phase: EventPhase,
        event: BattleEvent,
        deferred: &mut EventList,
        sink: &mut S,
    ) {
        self.notify_phase_listeners(world, phase, &event, deferred, sink);
    }
}

impl<'a> SchedulerCtx<'a> {
    pub(super) fn broadcast_events<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        events: EventList,
        sink: &mut S,
    ) {
        if !events.is_empty() {
            world.next_combo_trigger_seq = world.next_combo_trigger_seq.wrapping_add(1).max(1);
        }
        self.dispatch_deferred_events(world, events, sink);
    }

    fn dispatch_deferred_events<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        mut pending: EventList,
        sink: &mut S,
    ) {
        let mut hops = 0u8;
        while !pending.is_empty() && hops < 8 {
            hops += 1;
            let batch = std::mem::take(&mut pending);
            for ev in &batch {
                if ev.kind == EventKind::LinkGained {
                    sink.status(
                        world.clock,
                        world.formation_slot(ev.header.actor.unwrap_or(0)),
                        StatusChangeKind::LinkGained {
                            stacks: ev.count,
                            until: u64::from(world.link_expiries[0]),
                        },
                    );
                }
                self.notify_phase_listeners(
                    world,
                    EventPhase::DeferredReaction,
                    ev,
                    &mut pending,
                    sink,
                );
            }
        }
    }

    fn notify_phase_listeners<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        phase: EventPhase,
        event: &BattleEvent,
        pending: &mut EventList,
        sink: &mut S,
    ) {
        let bit = event.kind.bit();
        for listener_idx in 0..self.squad.len() {
            let prog = &self.squad[listener_idx].program;
            if (prog.event_interest_mask & bit) == 0 {
                continue;
            }
            if phase == EventPhase::ImmediateReaction && (prog.immediate_event_mask & bit) == 0 {
                continue;
            }
            let ir = &prog.ir;
            let listener_count = ir.listeners.len();
            for l_idx in 0..listener_count {
                let rule = &self.squad[listener_idx].program.ir.listeners[l_idx];
                if rule.phase != phase {
                    continue;
                }
                if !pattern_matches(
                    &self.squad[listener_idx].program.ir,
                    rule.pattern,
                    listener_idx as u8,
                    event,
                ) {
                    continue;
                }
                let guard_ok = {
                    let mut ctx = EvalContext::full(world, self.squad, listener_idx);
                    ctx.event = Some(event);
                    eval_pred(
                        &self.squad[listener_idx].program.ir,
                        &world.active_slots()[listener_idx].regs,
                        &ctx,
                        rule.guard,
                    )
                };
                if !guard_ok {
                    continue;
                }
                if let Some(group) = rule.non_stacking_group {
                    let recip = event.recipient_slot.unwrap_or(0);
                    if !world.check_and_mark_non_stacking_group(group, recip) {
                        continue;
                    }
                }
                let blk = rule.block;
                let range = self.squad[listener_idx].program.ir.effects.blocks[usize::from(blk.0)];
                let field_cast = match event.kind {
                    EventKind::FieldExpired | EventKind::PlungeImpact => event
                        .key
                        .and_then(|key| {
                            world
                                .active_fields
                                .iter()
                                .find(|f| f.key == key && f.owner_slot as usize == listener_idx)
                        })
                        .map(|f| CastContext {
                            kind: f.cast_kind,
                            link_stacks: f.link_stacks,
                            bonus: f.cast_bonus,
                            weapon_stacks: f.weapon_stacks,
                        }),
                    _ => None,
                };
                let cast = field_cast.unwrap_or(CastContext {
                    kind: HitSkillKind::Other,
                    link_stacks: 0,
                    bonus: None,
                    weapon_stacks: 0,
                });
                let trigger_slot = match event.kind {
                    EventKind::Healed | EventKind::AttackEvaded => event.header.actor,
                    _ => event.header.actor,
                };
                let mut saw_ult = cast.kind == HitSkillKind::Ultimate;
                let prev_cast_kind = if phase == EventPhase::DeferredReaction {
                    let prev = world.active_slots()[listener_idx].active_cast_kind;
                    world.active_slots_mut()[listener_idx].active_cast_kind =
                        (cast.kind != HitSkillKind::Other).then_some(cast.kind);
                    Some(prev)
                } else {
                    None
                };
                self.exec_range(
                    world,
                    ExecOrigin {
                        slot_idx: listener_idx,
                        trigger_slot,
                        cast,
                        cue_args: [0; 4],
                        event: Some(event),
                    },
                    range,
                    &mut saw_ult,
                    pending,
                    sink,
                );
                if let Some(prev) = prev_cast_kind {
                    world.active_slots_mut()[listener_idx].active_cast_kind = prev;
                }
            }
        }
    }

    pub(super) fn process_block_and_events<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        batch: CueBlockBatch,
        sink: &mut S,
    ) {
        world.next_combo_trigger_seq = world.next_combo_trigger_seq.wrapping_add(1).max(1);
        let prev = self.set_source(
            sink,
            Source {
                program_index: batch.program_index,
                press_slot: batch.press_slot.or(Some(batch.origin_slot as u8)),
            },
        );

        let slot_idx = batch.origin_slot;
        let prev_cast_kind = world.active_slots()[slot_idx].active_cast_kind;
        world.active_slots_mut()[slot_idx].active_cast_kind =
            (batch.cast.kind != HitSkillKind::Other).then_some(batch.cast.kind);

        let range = self.squad[slot_idx].program.ir.effects.blocks[usize::from(batch.call.block.0)];
        let mut pending = EventList::new();
        let mut saw_ult = batch.cast.kind == HitSkillKind::Ultimate;

        self.exec_range(
            world,
            ExecOrigin {
                slot_idx,
                trigger_slot: Some(slot_idx as u8),
                cast: batch.cast,
                cue_args: batch.call.args,
                event: None,
            },
            range,
            &mut saw_ult,
            &mut pending,
            sink,
        );

        world.active_slots_mut()[slot_idx].active_cast_kind = prev_cast_kind;

        let net_sp = batch.pending_sp_convert_milli.max(0);
        if net_sp > 0 {
            let base_usp_milli = (net_sp * 65) / 1000;
            if base_usp_milli > 0 {
                for tidx in 0..self.squad.len() {
                    if self.squad[tidx].accepts_sp_convert {
                        world.grant_energy(
                            tidx,
                            self.squad,
                            base_usp_milli,
                            EnergySourceTag::SpConvert,
                        );
                    }
                }
            }
        }

        if !pending.is_empty() {
            self.dispatch_deferred_events(world, pending, sink);
        }

        self.set_source(sink, prev);
    }

    fn exec_range<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        origin: ExecOrigin<'_>,
        range: BlockRange,
        saw_ult_hit: &mut bool,
        pending: &mut EventList,
        sink: &mut S,
    ) {
        let slot_idx = origin.slot_idx;
        let start = usize::from(range.start);
        let end = start + usize::from(range.len);

        for op_idx in start..end {
            let op = self.squad[slot_idx].program.ir.effects.ops[op_idx];
            self.exec_op(world, origin, op, saw_ult_hit, pending, sink);
        }
    }

    #[inline]
    fn make_eval_ctx<'w>(&self, world: &'w WorldState, origin: ExecOrigin<'w>) -> EvalContext<'w>
    where
        'a: 'w,
    {
        let mut ctx = EvalContext::full(world, self.squad, origin.slot_idx);
        ctx.cast_link_stacks = origin.cast.link_stacks;
        ctx.cast_weapon_stacks = origin.cast.weapon_stacks;
        ctx.cue_args = origin.cue_args;
        ctx.event = origin.event;
        ctx
    }

    fn exec_op<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        origin: ExecOrigin<'_>,
        op: EffectOp,
        saw_ult_hit: &mut bool,
        pending: &mut EventList,
        sink: &mut S,
    ) {
        let slot_idx = origin.slot_idx;
        let now = world.clock.combat_ms;
        let ir = &self.squad[slot_idx].program.ir;
        let fslot = self.squad[slot_idx].slot;
        let program_index = self.source.program_index;

        match op {
            // === Local register mutations ===
            EffectOp::SetInt { reg, value } => {
                let v = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, value).round() as i32
                };
                world.active_slots_mut()[slot_idx].regs.ints[usize::from(reg.0)] = v;
            }
            EffectOp::AddInt {
                reg,
                delta,
                min,
                max,
            } => {
                let d = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, delta).round() as i32
                };
                let cur = world.active_slots()[slot_idx].regs.ints[usize::from(reg.0)];
                world.active_slots_mut()[slot_idx].regs.ints[usize::from(reg.0)] =
                    cur.saturating_add(d).clamp(min, max);
            }
            EffectOp::OpenTimer { reg, dur_ms } => {
                let d = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, dur_ms)
                        .max(0.0)
                        .round() as u64
                };
                world.active_slots_mut()[slot_idx]
                    .regs
                    .open_timer(reg, now, d);
            }
            EffectOp::SetTimerAbs { reg, until_ms } => {
                let u = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, until_ms)
                        .max(0.0)
                        .round() as u64
                };
                world.active_slots_mut()[slot_idx]
                    .regs
                    .set_timer_abs(reg, u);
            }
            EffectOp::ExtendTimer { reg, add_ms } => {
                let a = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, add_ms)
                        .max(0.0)
                        .round() as u64
                };
                world.active_slots_mut()[slot_idx].regs.extend_timer(reg, a);
            }
            EffectOp::ClearTimer { reg } => {
                world.active_slots_mut()[slot_idx].regs.clear_timer(reg);
            }
            EffectOp::OpenPreciseTimer {
                reg,
                dur_ms,
                precise_ms,
            } => {
                let (d, p) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                        eval_expr(ir, regs, &ctx, precise_ms).max(0.0).round() as u64,
                    )
                };
                world.active_slots_mut()[slot_idx]
                    .regs
                    .open_precise(reg, now, d, p);
            }
            EffectOp::ClearPreciseTimer { reg } => {
                world.active_slots_mut()[slot_idx].regs.clear_precise(reg);
            }
            EffectOp::PushStackQueue { reg, dur_ms, count } => {
                let (d, c) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                        eval_expr(ir, regs, &ctx, count).clamp(0.0, 255.0).round() as u8,
                    )
                };
                let layout = ir.state.stack_queues[usize::from(reg.0)];
                world.active_slots_mut()[slot_idx]
                    .regs
                    .stack_push(layout, now, d, c);
            }
            EffectOp::PopOldestStackQueue { reg } => {
                let layout = ir.state.stack_queues[usize::from(reg.0)];
                world.active_slots_mut()[slot_idx]
                    .regs
                    .stack_pop_oldest(layout, now);
            }
            EffectOp::ClearStackQueue { reg } => {
                let layout = ir.state.stack_queues[usize::from(reg.0)];
                world.active_slots_mut()[slot_idx].regs.stack_clear(layout);
            }
            EffectOp::PushRecipientStackQueue {
                base_reg,
                dur_ms,
                count,
            } => {
                let recip = origin
                    .event
                    .and_then(|e| e.recipient_slot)
                    .unwrap_or(slot_idx as u8);
                let q_idx = usize::from(base_reg.0) + usize::from(recip);
                if q_idx < ir.state.stack_queues.len() {
                    let (d, c) = {
                        let ctx = self.make_eval_ctx(world, origin);
                        let regs = &world.active_slots()[slot_idx].regs;
                        (
                            eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                            eval_expr(ir, regs, &ctx, count).clamp(0.0, 255.0).round() as u8,
                        )
                    };
                    let layout = ir.state.stack_queues[q_idx];
                    world.active_slots_mut()[slot_idx]
                        .regs
                        .stack_push(layout, now, d, c);
                }
            }
            EffectOp::AddWeightedBatch {
                reg,
                dur_ms,
                weight,
                count,
            } => {
                let (d, w, c) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                        eval_expr(ir, regs, &ctx, weight),
                        eval_expr(ir, regs, &ctx, count).clamp(0.0, 255.0).round() as u8,
                    )
                };
                world.active_slots_mut()[slot_idx].regs.weighted[usize::from(reg.0)]
                    .add_weighted_batch(now, now + d, w, c);
            }
            EffectOp::ClearWeighted { reg } => {
                world.active_slots_mut()[slot_idx].regs.weighted[usize::from(reg.0)].clear();
            }

            // === Control flow ===
            EffectOp::If {
                cond,
                then_range,
                else_range,
            } => {
                let ok = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_pred(ir, &world.active_slots()[slot_idx].regs, &ctx, cond)
                };
                let branch = if ok { then_range } else { else_range };
                if !branch.is_empty() {
                    self.exec_range(world, origin, branch, saw_ult_hit, pending, sink);
                }
            }
            EffectOp::Repeat {
                count,
                max_bound,
                body,
            } => {
                let n = {
                    let ctx = self.make_eval_ctx(world, origin);
                    (eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, count).round()
                        as i32)
                        .clamp(0, i32::from(max_bound))
                };
                for _ in 0..n {
                    self.exec_range(world, origin, body, saw_ult_hit, pending, sink);
                }
            }
            EffectOp::FinishNamedTimer { timer_slot, range } => {
                if let Some(cast) = self.finish_named_cue(slot_idx, timer_slot) {
                    let prev_cast_kind = world.active_slots()[slot_idx].active_cast_kind;
                    world.active_slots_mut()[slot_idx].active_cast_kind =
                        (cast.kind != HitSkillKind::Other).then_some(cast.kind);
                    let mut sub_ult = cast.kind == HitSkillKind::Ultimate;
                    self.exec_range(
                        world,
                        ExecOrigin { cast, ..origin },
                        range,
                        &mut sub_ult,
                        pending,
                        sink,
                    );
                    world.active_slots_mut()[slot_idx].active_cast_kind = prev_cast_kind;
                }
            }
            EffectOp::WithPreservedCast {
                kind,
                consume,
                range,
            } => {
                let cast = world
                    .lookup_saved_cast(slot_idx as u8, kind, consume)
                    .unwrap_or(CastContext {
                        kind,
                        link_stacks: 0,
                        weapon_stacks: 0,
                        bonus: None,
                    });
                let prev_cast_kind = world.active_slots()[slot_idx].active_cast_kind;
                world.active_slots_mut()[slot_idx].active_cast_kind =
                    (cast.kind != HitSkillKind::Other).then_some(cast.kind);
                let mut sub_ult = cast.kind == HitSkillKind::Ultimate;
                self.exec_range(
                    world,
                    ExecOrigin { cast, ..origin },
                    range,
                    &mut sub_ult,
                    pending,
                    sink,
                );
                world.active_slots_mut()[slot_idx].active_cast_kind = prev_cast_kind;
            }

            // === Hits & attack stages ===
            EffectOp::DealHit(spec) => {
                let hit = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_hit_spec(ir, &world.active_slots()[slot_idx].regs, &ctx, &spec)
                };
                self.apply_deal_hit(world, origin, hit, saw_ult_hit, pending, sink);
            }
            EffectOp::DealPhysicalReaction { kind, hit: spec } => {
                let hit = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_hit_spec(ir, &world.active_slots()[slot_idx].regs, &ctx, &spec)
                };
                deal_physical_reaction(world, slot_idx, self.squad, kind, hit, self, pending, sink);
            }
            EffectOp::ExecuteAttackStage {
                actor: _,
                mult_override,
                poise_override,
                sp_gain_override_milli,
                preserve_chain_progress,
            } => {
                let (mult_ov, poise_ov, sp_ov) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        mult_override.map(|ex| eval_expr(ir, regs, &ctx, ex)),
                        poise_override.map(|ex| eval_expr(ir, regs, &ctx, ex)),
                        sp_gain_override_milli
                            .map(|ex| eval_expr(ir, regs, &ctx, ex).round() as i64),
                    )
                };
                self.execute_triggered_controller_final_strike(
                    world,
                    slot_idx as u8,
                    mult_ov,
                    poise_ov,
                    sp_ov,
                    preserve_chain_progress,
                    pending,
                    sink,
                );
            }

            // === Reactions ===
            EffectOp::ApplyArtsInfliction {
                elem,
                from_battle,
                scope,
                reaction_override,
            } => {
                let (el, dur, enh) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    let el = eval_elem(ir, regs, &ctx, elem);
                    let (dur, enh) = match reaction_override {
                        Some(ro) => (
                            Some(eval_expr(ir, regs, &ctx, ro.duration_ms).max(0.0).round() as u64),
                            eval_expr(ir, regs, &ctx, ro.enh_rate),
                        ),
                        None => (None, 1.0),
                    };
                    (el, dur, enh)
                };
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::ReactionSeeded {
                        ultimate: *saw_ult_hit,
                    },
                );
                apply_arts_infliction(
                    world,
                    slot_idx,
                    self.squad,
                    ApplyInflictionArgs {
                        elem: el,
                        duration: dur,
                        enh_rate: enh,
                        from_battle,
                        scope,
                    },
                    self,
                    pending,
                    sink,
                );
            }
            EffectOp::ConsumeArtsInfliction {
                max_stacks,
                filter,
                emit_consume_fact,
                scope,
            } => {
                let elem_filter = filter.and_then(|f| {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_elem_opt(ir, &world.active_slots()[slot_idx].regs, &ctx, f)
                });
                consume_arts_infliction(
                    world,
                    slot_idx,
                    ConsumeInflictionArgs {
                        filter: elem_filter,
                        max_stacks,
                        emit_consume_fact,
                        scope,
                    },
                    self,
                    pending,
                    sink,
                );
            }
            EffectOp::TriggerForcedArtsAnomaly {
                kind,
                duration_ms,
                enh_rate,
                level,
                from_battle,
                scope,
            } => {
                let (dur, enh, lvl) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        duration_ms.map(|ex| eval_expr(ir, regs, &ctx, ex).max(0.0).round() as u64),
                        eval_expr(ir, regs, &ctx, enh_rate),
                        eval_expr(ir, regs, &ctx, level).clamp(1.0, 4.0).round() as u8,
                    )
                };
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::ReactionSeeded {
                        ultimate: *saw_ult_hit,
                    },
                );
                trigger_forced_arts_anomaly(
                    world,
                    slot_idx,
                    self.squad,
                    ArtsAnomalyArgs {
                        kind,
                        duration: dur,
                        enh_rate: enh,
                        level: lvl,
                        from_battle,
                        scope,
                    },
                    self,
                    pending,
                    sink,
                );
            }
            EffectOp::ConsumeArtsAnomalies {
                scope,
                burning,
                conduct,
                frozen,
                corrupt,
            } => {
                consume_arts_anomalies(
                    world,
                    slot_idx,
                    self.squad,
                    ConsumeAnomaliesArgs {
                        scope,
                        burning,
                        conduct,
                        frozen,
                        corrupt,
                    },
                    self,
                    pending,
                    sink,
                );
            }
            EffectOp::ApplyPhysAnomaly {
                kind,
                applied_cc,
                from_battle,
                crush_mult_scale,
            } => {
                let scale = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(
                        ir,
                        &world.active_slots()[slot_idx].regs,
                        &ctx,
                        crush_mult_scale,
                    )
                };
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::ReactionSeeded {
                        ultimate: *saw_ult_hit,
                    },
                );
                apply_phys_anomaly(
                    world,
                    slot_idx,
                    self.squad,
                    PhysAnomalyArgs {
                        kind,
                        applied_cc,
                        force_control: false,
                        from_battle,
                        crush_mult_scale: scale,
                    },
                    self,
                    pending,
                    sink,
                );
            }
            EffectOp::PhysicalControl {
                kind,
                duration_ms,
                forced,
                from_battle,
            } => {
                let dur = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, duration_ms)
                        .max(0.0)
                        .round() as u64
                };
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::ReactionSeeded {
                        ultimate: *saw_ult_hit,
                    },
                );
                if forced || world.target.break_stacks > 0 {
                    let mut cev = BattleEvent::simple(
                        make_header(
                            world,
                            Some(slot_idx as u8),
                            EventPhase::ImmediateReaction,
                            program_index,
                        ),
                        EventKind::PhysicalControlApplied,
                    );
                    cev.control_kind = Some(kind);
                    cev.count = world.target.target_count;
                    self.dispatch_sync(world, EventPhase::ImmediateReaction, cev, pending, sink);

                    world.target.airborne_until_ms = match kind {
                        PhysicalControl::Launch => {
                            let launch_ev = BattleEvent::simple(
                                make_header(
                                    world,
                                    Some(slot_idx as u8),
                                    EventPhase::DeferredReaction,
                                    program_index,
                                ),
                                EventKind::TargetLaunched,
                            );
                            pending.push(launch_ev);
                            world.target.airborne_until_ms =
                                world.target.airborne_until_ms.max(now + dur);
                            let mut imm_launch = launch_ev;
                            imm_launch.header.phase = EventPhase::ImmediateReaction;
                            self.dispatch_sync(
                                world,
                                EventPhase::ImmediateReaction,
                                imm_launch,
                                pending,
                                sink,
                            );
                            world.target.airborne_until_ms
                        }
                        PhysicalControl::Knockdown => 0,
                    };
                }
                if world.target.charging && (forced || world.target.break_stacks > 0) {
                    world.target.interrupted = true;
                    world.target.charging = false;
                }
                apply_phys_anomaly(
                    world,
                    slot_idx,
                    self.squad,
                    PhysAnomalyArgs {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: true,
                        force_control: forced,
                        from_battle,
                        crush_mult_scale: 1.0,
                    },
                    self,
                    pending,
                    sink,
                );
            }
            EffectOp::AddBreakStacks { count } => {
                let cnt = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, count)
                        .clamp(0.0, 4.0)
                        .round() as u8
                };
                if cnt > 0 {
                    sink.status(
                        world.clock,
                        fslot,
                        StatusChangeKind::ReactionSeeded {
                            ultimate: *saw_ult_hit,
                        },
                    );
                    apply_break_stacks(
                        world,
                        slot_idx,
                        cnt,
                        origin.cast.kind == HitSkillKind::Battle,
                        self,
                        pending,
                        sink,
                    );
                    let mut ev = BattleEvent::simple(
                        make_header(
                            world,
                            Some(slot_idx as u8),
                            EventPhase::DeferredReaction,
                            program_index,
                        ),
                        EventKind::PhysAnomalyApplied,
                    );
                    ev.phys_kind = Some(PhysAnomalyKind::Break);
                    ev.count = world.target.break_stacks;
                    ev.secondary_count = 0;
                    ev.flag_b = false;
                    pending.push(ev);

                    let mut imm_ev = ev;
                    imm_ev.header.phase = EventPhase::ImmediateReaction;
                    self.dispatch_sync(world, EventPhase::ImmediateReaction, imm_ev, pending, sink);
                }
            }

            // === Defense, heal, HP ===
            EffectOp::SetGuard { until_ms } => {
                let u = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, until_ms)
                        .max(0.0)
                        .round() as u64
                };
                self.guard_until_ms[slot_idx] = u;
            }
            EffectOp::Weaken { rate, duration_ms } => {
                let (r, dur) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, rate),
                        eval_expr(ir, regs, &ctx, duration_ms).max(0.0).round() as u64,
                    )
                };
                world.target.weaken_rate = r;
                world.target.weaken_until_ms = now + dur;
                let wev = BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot_idx as u8),
                        EventPhase::ImmediateReaction,
                        program_index,
                    ),
                    EventKind::WeakenApplied,
                );
                self.dispatch_sync(world, EventPhase::ImmediateReaction, wev, pending, sink);
            }
            EffectOp::Shield {
                target,
                amount,
                duration_ms,
                attack,
            } => {
                let (amt, dur, atk) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, amount),
                        eval_expr(ir, regs, &ctx, duration_ms).max(0.0).round() as u64,
                        eval_expr(ir, regs, &ctx, attack),
                    )
                };
                let shield_bonus = eval_shield_output_bonus(world, self.squad, slot_idx);
                let ctrl = world.current_controller_slot() as usize;
                let other = if ctrl == slot_idx {
                    usize::from(slot_idx == 0)
                } else {
                    ctrl
                };
                for (i, sq_slot) in self.squad.iter().enumerate() {
                    let applies = match target {
                        ShieldTarget::SelfOnly => i == slot_idx,
                        ShieldTarget::Controller => i == ctrl,
                        ShieldTarget::SelfAndAlly => i == slot_idx || i == other,
                        ShieldTarget::Team => true,
                    };
                    if applies {
                        let sw = world.health_mut(i);
                        sw.shield = amt * (1.0 + shield_bonus);
                        sw.shield_until_ms = now + dur;
                        sw.shield_atk = atk;
                        let final_amt = sw.shield;
                        sink.defense(
                            world.clock,
                            fslot,
                            DefenseSupportKind::ShieldApplied {
                                target_slot: sq_slot.slot,
                                amount: final_amt,
                                dur_ms: dur,
                            },
                        );
                    }
                }
            }
            EffectOp::Heal {
                target,
                amount,
                extra_ratio,
                source,
            } => {
                let (amt, extra) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, amount),
                        eval_expr(ir, regs, &ctx, extra_ratio),
                    )
                };
                let heal_source = (source != HitSkillKind::Other).then_some(source);
                let ctrl = world.current_controller_slot() as usize;
                let hp_max = |i: usize| f64::from(self.squad[i].panel.report.hp.max(1));
                let lowest = |world: &WorldState, except: Option<usize>| {
                    (0..self.squad.len())
                        .filter(|&i| Some(i) != except)
                        .min_by(|&i, &j| {
                            (world.health(j).missing_hp / hp_max(j))
                                .total_cmp(&(world.health(i).missing_hp / hp_max(i)))
                        })
                };
                let team_heal = matches!(
                    target,
                    HealTarget::Team | HealTarget::TeamWithLowHpBonus { .. }
                );
                let first = match target {
                    HealTarget::SelfOnly => slot_idx,
                    HealTarget::Slot(i) => usize::from(i).min(self.squad.len().saturating_sub(1)),
                    HealTarget::ControllerOrLowest if world.health(ctrl).missing_hp == 0.0 => {
                        lowest(world, None).unwrap_or(ctrl)
                    }
                    _ => ctrl,
                };
                let second = lowest(world, Some(first)).filter(|_| extra > 0.0);
                for i in 0..self.squad.len() {
                    let ratio = if team_heal || i == first {
                        1.0
                    } else if Some(i) == second {
                        extra
                    } else {
                        continue;
                    };
                    let low_hp_bonus = match target {
                        HealTarget::TeamWithLowHpBonus {
                            threshold_bits,
                            bonus_bits,
                        } if 1.0 - world.health(i).missing_hp / hp_max(i)
                            <= f64::from_bits(threshold_bits) =>
                        {
                            f64::from_bits(bonus_bits)
                        }
                        _ => 0.0,
                    };
                    self.heal(
                        world,
                        Heal {
                            healer: slot_idx,
                            recipient: i,
                            amount: amt * (1.0 + low_hp_bonus) * ratio,
                            source: heal_source,
                        },
                        pending,
                        sink,
                    );
                }
            }
            EffectOp::ConsumeHp {
                target,
                amount_kind,
                amount,
                floor_ratio,
                bypass_shield,
            } => {
                let (amt, floor) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, amount),
                        eval_expr(ir, regs, &ctx, floor_ratio),
                    )
                };
                let ctrl = world.current_controller_slot() as usize;
                for i in 0..self.squad.len() {
                    let targeted = match target {
                        HpConsumeTarget::SelfOnly => i == slot_idx,
                        HpConsumeTarget::Controller => i == ctrl,
                        HpConsumeTarget::AllAllies => true,
                    };
                    if !targeted {
                        continue;
                    }
                    let max_hp = f64::from(self.squad[i].panel.report.hp.max(1));
                    let (lost, hp_ratio) =
                        world.consume_slot_hp(i, max_hp, amount_kind, amt, floor, bypass_shield);
                    if lost > 0.0 {
                        sink.defense(
                            world.clock,
                            fslot,
                            DefenseSupportKind::SlotHpLost {
                                target_slot: self.squad[i].slot,
                                amount: lost,
                                source: if i == slot_idx {
                                    crate::api::HpLossSource::SelfConsume
                                } else {
                                    crate::api::HpLossSource::AllyConsume
                                },
                            },
                        );
                        let mut ev = BattleEvent::simple(
                            make_header(
                                world,
                                Some(i as u8),
                                EventPhase::ImmediateReaction,
                                program_index,
                            ),
                            EventKind::SlotHpLost,
                        );
                        ev.recipient_slot = Some(i as u8);
                        ev.flag_b = false;
                        ev.scalar_a = lost;
                        ev.scalar_b = hp_ratio;
                        self.dispatch_sync(world, EventPhase::ImmediateReaction, ev, pending, sink);
                        ev.header.phase = EventPhase::DeferredReaction;
                        pending.push(ev);
                    }
                }
            }

            // === Buffs, pools, fields, attachments, link ===
            EffectOp::ApplyBuff(spec) => {
                let reqs = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_buff_spec(ir, &world.active_slots()[slot_idx].regs, &ctx, &spec)
                };
                let buf_origin = if spec.is_gear {
                    BuffOrigin::Gear
                } else {
                    BuffOrigin::Operator
                };
                for req in reqs {
                    upsert_buff(
                        world,
                        slot_idx as u8,
                        match buf_origin {
                            BuffOrigin::Gear => BuffOrigin::Gear,
                            BuffOrigin::Operator => BuffOrigin::Operator,
                        },
                        &req,
                        sink,
                    );
                    if !spec.is_gear && req.stack_mode != BuffStackMode::Recalculate {
                        dispatch_buff_applied(
                            world,
                            slot_idx as u8,
                            self.squad,
                            &req,
                            self,
                            pending,
                            sink,
                        );
                    }
                }
            }
            EffectOp::RemoveBuff { key } => {
                world
                    .buffs
                    .retain(|b| b.owner_slot as usize != slot_idx || b.key != key);
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::BuffClosed {
                        key,
                        owner: Some(fslot),
                    },
                );
            }
            EffectOp::OpenDamagePool {
                key,
                expiry_hit_key,
                expiry_poise,
                rate,
                dur_ms,
            } => {
                let (poise, r, dur) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, expiry_poise),
                        eval_expr(ir, regs, &ctx, rate),
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                    )
                };
                let exp = now + dur;
                world
                    .target
                    .damage_pools
                    .retain(|p| p.owner_slot != slot_idx as u8);
                world.target.damage_pools.push(DamagePoolInstance {
                    expiry_hit_key,
                    expiry_poise: poise,
                    owner_slot: slot_idx as u8,
                    key,
                    rate: r,
                    accumulated: 0.0,
                    opened_combat_ms: now,
                    expires_combat_ms: exp,
                });
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::PoolOpened {
                        key,
                        until: exp,
                        rate: r,
                    },
                );
                self.push_event(
                    exp,
                    5,
                    EventPayload::DamagePoolExpiry {
                        program_index,
                        press_slot: self.source.press_slot,
                        owner_slot: slot_idx as u8,
                        opened_combat_ms: now,
                    },
                );
            }
            EffectOp::CloseDamagePool { poise, hit_key } => {
                let poise_val = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, poise)
                };
                if let Some(pos) = world
                    .target
                    .damage_pools
                    .iter()
                    .position(|p| p.owner_slot == slot_idx as u8)
                {
                    let pool = world.target.damage_pools.remove(pos);
                    sink.status(world.clock, fslot, StatusChangeKind::PoolClosed);
                    self.pools_settled_completed += 1;
                    settle_fixed_true_damage(
                        world,
                        slot_idx,
                        self.squad,
                        FixedTrueDamageOrder {
                            amount: pool.accumulated,
                            poise: poise_val,
                            hit_key,
                        },
                        pending,
                        sink,
                    );
                }
            }
            EffectOp::OpenField {
                key,
                dur_ms,
                consume_on_plunge,
                plunge_policy_key,
            } => {
                let dur = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, dur_ms)
                        .max(0.0)
                        .round() as u64
                };
                let exp = now + dur;
                world.active_fields.retain(|f| f.key != key);
                world.active_fields.push(ActiveFieldInstance {
                    owner_slot: slot_idx as u8,
                    key,
                    consume_on_plunge,
                    plunge_policy_key,
                    cast_kind: origin.cast.kind,
                    cast_bonus: origin.cast.bonus,
                    weapon_stacks: origin.cast.weapon_stacks,
                    link_stacks: origin.cast.link_stacks,
                    opened_combat_ms: now,
                    expires_combat_ms: exp,
                });
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::FieldOpened {
                        key,
                        until: exp,
                        plunge: consume_on_plunge || plunge_policy_key.is_some(),
                    },
                );
                self.push_event(
                    exp,
                    6,
                    EventPayload::FieldExpiry {
                        program_index,
                        press_slot: self.source.press_slot,
                        owner_slot: slot_idx as u8,
                        key,
                        opened_combat_ms: now,
                    },
                );
            }
            EffectOp::CloseField { key } => {
                if world.close_field(key) {
                    sink.status(world.clock, fslot, StatusChangeKind::FieldClosed { key });
                }
            }
            EffectOp::AttachToTarget {
                key,
                kind,
                consume_on,
                dur_ms,
                status_taken,
                immobilizes,
            } => {
                let (dur, st) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                        status_taken.map(|(ef, ex)| (ef, eval_expr(ir, regs, &ctx, ex))),
                    )
                };
                let mut aev = BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot_idx as u8),
                        EventPhase::ImmediateReaction,
                        program_index,
                    ),
                    EventKind::AttachmentApplied,
                );
                aev.attachment_kind = Some(kind);
                aev.key = Some(key);
                self.dispatch_sync(world, EventPhase::ImmediateReaction, aev, pending, sink);
                aev.header.phase = EventPhase::DeferredReaction;
                pending.push(aev);

                world.target.attachments.retain(|a| a.key != key);
                world.target.attachments.push(TargetAttachment {
                    key,
                    kind,
                    owner_slot: slot_idx as u8,
                    consume_on,
                    expires_combat_ms: now + dur,
                    status_taken: st,
                    immobilizes,
                });
            }
            EffectOp::ConsumeTargetAttachment { key } => {
                if let Some(ev) =
                    world.consume_target_attachment(key, slot_idx as u8, program_index)
                {
                    pending.push(ev);
                }
            }
            EffectOp::GainLink { duration_ms } => {
                let dur = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, duration_ms)
                        .max(0.0)
                        .round() as u64
                };
                let index = usize::from(world.link_stacks.min(3));
                let expiry = now.saturating_add(dur).min(u64::from(u32::MAX)) as u32;
                if world.link_stacks < 4 || world.link_expiries[index] < expiry {
                    world.link_expiries[index] = expiry;
                }
                world.link_stacks = (world.link_stacks + 1).min(4);
                world.link_expiries[..usize::from(world.link_stacks)]
                    .sort_unstable_by(|a, b| b.cmp(a));
                let mut lev = BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot_idx as u8),
                        EventPhase::ImmediateReaction,
                        program_index,
                    ),
                    EventKind::LinkGained,
                );
                lev.count = world.link_stacks;
                self.dispatch_sync(world, EventPhase::ImmediateReaction, lev, pending, sink);
                lev.header.phase = EventPhase::DeferredReaction;
                pending.push(lev);
            }

            // === Resources & cooldowns ===
            EffectOp::ExpectedSkillSp { sp_milli } => {
                let amt = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, sp_milli).round()
                        as i64
                };
                world.expected_extra_sp_milli += amt;
            }
            EffectOp::RefundCastSp { sp_milli } => {
                let amt = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, sp_milli).round()
                        as i64
                };
                if amt > 0 {
                    world.refund_sp(amt);
                }
            }
            EffectOp::RecoverSkillSp { sp_milli } => {
                let amt = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, sp_milli).round()
                        as i64
                };
                if amt > 0 {
                    sink.status(
                        world.clock,
                        fslot,
                        StatusChangeKind::SpRecovered {
                            milli: amt,
                            ultimate: *saw_ult_hit,
                        },
                    );
                    world.recover_sp(amt);
                    let sev = BattleEvent::simple(
                        make_header(
                            world,
                            Some(slot_idx as u8),
                            EventPhase::ImmediateReaction,
                            program_index,
                        ),
                        EventKind::SkillSpRecovered,
                    );
                    self.dispatch_sync(world, EventPhase::ImmediateReaction, sev, pending, sink);
                }
            }
            EffectOp::GrantSelfEnergy {
                amount_milli,
                source,
            } => {
                let amt = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, amount_milli).round()
                        as i64
                };
                world.grant_energy(slot_idx, self.squad, amt, source);
            }
            EffectOp::LockSelfEnergyGain { until_ms } => {
                let u = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, until_ms)
                        .max(0.0)
                        .round() as u64
                };
                world.active_slots_mut()[slot_idx].energy_lock_until_ms = u;
                if u > world.clock.combat_ms {
                    self.cancel_tactical_item_cast(world, slot_idx);
                }
            }
            EffectOp::ArmOneShotAllySpRefund {
                elem_mask,
                min_cost_milli,
                refund_milli,
                dur_ms,
            } => {
                let (min_cost, refund, dur) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, min_cost_milli).round() as i64,
                        eval_expr(ir, regs, &ctx, refund_milli).round() as i64,
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                    )
                };
                world.sp_coupons.retain(|c| c.owner_slot != slot_idx as u8);
                world.sp_coupons.push(OneShotSpRefundCoupon {
                    owner_slot: slot_idx as u8,
                    elem_mask,
                    min_cost_milli: min_cost,
                    refund_milli: refund,
                    expires_combat_ms: now + dur,
                });
            }
            EffectOp::ReduceComboCd { target, amount_ms } => {
                let amt = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, amount_ms)
                        .max(0.0)
                        .round() as u64
                };
                sink.status(
                    world.clock,
                    fslot,
                    StatusChangeKind::ComboCdReduced {
                        ms: amt,
                        ultimate: *saw_ult_hit,
                    },
                );
                let target_idx = match target {
                    EntitySelector::Owner => Some(slot_idx),
                    EntitySelector::Controller => Some(world.current_controller_slot() as usize),
                    EntitySelector::Formation(tf) => self.squad.iter().position(|s| s.slot == tf),
                    _ => Some(slot_idx),
                };
                if let Some(d_idx) = target_idx {
                    if let Some(sw) = world.slot_mut(d_idx) {
                        sw.combo_cd_work_remain_x100 = sw
                            .combo_cd_work_remain_x100
                            .saturating_sub(amt.saturating_mul(100));
                    }
                    world.emit_combo_prompt_ready_update(self.squad, d_idx, sink);
                }
            }
            EffectOp::ScaleSelfComboCdRemaining { keep_ratio } => {
                let ratio = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, keep_ratio)
                };
                let sw = &mut world.active_slots_mut()[slot_idx];
                sw.combo_cd_work_remain_x100 =
                    ((sw.combo_cd_work_remain_x100 as f64) * ratio.clamp(0.0, 1.0)).round() as u64;
                world.emit_combo_prompt_ready_update(self.squad, slot_idx, sink);
            }
            EffectOp::SetSelfComboCdRate {
                rate_x100,
                until_ms,
            } => {
                let (rate, until) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, rate_x100).max(50.0).round() as u32,
                        eval_expr(ir, regs, &ctx, until_ms).max(0.0).round() as u64,
                    )
                };
                let sw = &mut world.active_slots_mut()[slot_idx];
                sw.combo_cd_rate_x100 = rate;
                sw.combo_cd_rate_until_ms = until;
                world.emit_combo_prompt_ready_update(self.squad, slot_idx, sink);
            }

            // === Flow, prompts, control, scheduling ===
            EffectOp::CloseComboOpportunity => {
                world.combo_prompts[slot_idx] = None;
                if S::ENABLED {
                    sink.emit(SimEvent::ComboPromptClosed { slot: fslot });
                }
            }
            EffectOp::OpenComboOpportunity {
                dur_ms,
                consumed_stacks,
                elem,
                trigger_key,
            } => {
                let (dur, st, el) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, dur_ms).max(0.0).round() as u64,
                        eval_expr(ir, regs, &ctx, consumed_stacks)
                            .clamp(0.0, 255.0)
                            .round() as u8,
                        elem.and_then(|e| eval_elem_opt(ir, regs, &ctx, e)),
                    )
                };
                world.open_prompt_for_slot_with_prog(
                    slot_idx as u8,
                    origin
                        .trigger_slot
                        .or_else(|| origin.event.and_then(|e| e.header.actor)),
                    program_index.or_else(|| origin.event.and_then(|e| e.header.program_index)),
                    trigger_key,
                    origin.event.map(|e| e.kind),
                    dur,
                    st,
                    el,
                );
                world.emit_combo_prompt_opened(self.squad, slot_idx, sink);
            }
            EffectOp::SetForcedController { until_ms } => {
                let until = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, until_ms)
                        .max(0.0)
                        .round() as u64
                };
                let prev_ctrl = world.current_controller_slot();
                world.base_controller_slot = slot_idx as u8;
                world.forced_controller = Some((slot_idx as u8, until));
                if prev_ctrl != slot_idx as u8 {
                    self.cancel_controller_swing(true);
                }
                if S::ENABLED {
                    sink.emit(SimEvent::ControllerChanged {
                        program_index,
                        from_slot: world.formation_slot(prev_ctrl),
                        to_slot: fslot,
                        kind: ControllerSpanKind::ForcedTakeover,
                        clock: world.clock,
                        forced_until_ms: Some(until),
                    });
                }
            }
            EffectOp::ExtendAirborne { until_ms } => {
                let until = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, until_ms)
                        .max(0.0)
                        .round() as u64
                };
                world.target.airborne_until_ms = world.target.airborne_until_ms.max(until);
            }
            EffectOp::ClearTargetControl { slow, immobilize } => {
                if slow {
                    world.target.slowed_until_ms[slot_idx] = 0;
                }
                if immobilize {
                    world.target.immobilized_until_ms = 0;
                }
            }
            EffectOp::SetTargetControl {
                immobilize_ms,
                slow_ms,
            } => {
                let (imm, sl) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, immobilize_ms).max(0.0).round() as u64,
                        eval_expr(ir, regs, &ctx, slow_ms).max(0.0).round() as u64,
                    )
                };
                if imm > 0 {
                    let iev = BattleEvent::simple(
                        make_header(
                            world,
                            Some(slot_idx as u8),
                            EventPhase::ImmediateReaction,
                            program_index,
                        ),
                        EventKind::ImmobilizeApplied,
                    );
                    self.dispatch_sync(world, EventPhase::ImmediateReaction, iev, pending, sink);
                    pending.push(BattleEvent::simple(
                        make_header(
                            world,
                            Some(slot_idx as u8),
                            EventPhase::DeferredReaction,
                            program_index,
                        ),
                        EventKind::TargetControlApplied,
                    ));
                    world.target.immobilized_until_ms =
                        world.target.immobilized_until_ms.max(now + imm);
                }
                if sl > 0 {
                    let end = &mut world.target.slowed_until_ms[slot_idx];
                    *end = (*end).max(u32::try_from(now.saturating_add(sl)).unwrap_or(u32::MAX));
                }
            }
            EffectOp::ScheduleBlock {
                block,
                delay_ms,
                args,
                drains_tail,
                timer_slot,
            } => {
                let (delay, eval_args) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    let delay = eval_expr(ir, regs, &ctx, delay_ms).max(0.0).round() as u64;
                    let mut out_args = [0i32; 4];
                    for (dst, opt_ex) in out_args.iter_mut().zip(args.iter()) {
                        if let Some(ex) = *opt_ex {
                            *dst = eval_expr(ir, regs, &ctx, ex).round() as i32;
                        }
                    }
                    (delay, out_args)
                };
                let named_timer = timer_slot.map(|ts| {
                    let tslot = (ts as usize).min(3);
                    let gen_id = self.named_timer_gen[slot_idx][tslot].wrapping_add(1);
                    self.named_timer_gen[slot_idx][tslot] = gen_id;
                    (tslot as u8, gen_id)
                });
                self.push_event(
                    now + delay,
                    10,
                    EventPayload::OperatorCue {
                        slot: slot_idx as u8,
                        call: ScheduledBlockCall {
                            block,
                            args: eval_args,
                        },
                        program_index,
                        press_slot: self.source.press_slot,
                        cast: origin.cast,
                        opens_damage_pool: false,
                        pending_sp_convert_milli: 0,
                        drains_tail,
                        named_timer,
                    },
                );
            }
            EffectOp::CancelNamedTimer { timer_slot } => {
                let tslot = (timer_slot as usize).min(3);
                self.named_timer_gen[slot_idx][tslot] =
                    self.named_timer_gen[slot_idx][tslot].wrapping_add(1);
            }
            EffectOp::PreserveCastContext { dur_ms } => {
                let dur = {
                    let ctx = self.make_eval_ctx(world, origin);
                    eval_expr(ir, &world.active_slots()[slot_idx].regs, &ctx, dur_ms)
                        .max(0.0)
                        .round() as u64
                };
                if origin.cast.kind != HitSkillKind::Other {
                    world.save_cast_context(slot_idx as u8, origin.cast, now + dur);
                }
            }
            EffectOp::ScheduleDelayedTeamHeal { amount, delay_ms } => {
                let (amt, delay) = {
                    let ctx = self.make_eval_ctx(world, origin);
                    let regs = &world.active_slots()[slot_idx].regs;
                    (
                        eval_expr(ir, regs, &ctx, amount),
                        eval_expr(ir, regs, &ctx, delay_ms).max(0.0).round() as u64,
                    )
                };
                self.push_event(
                    now + delay,
                    6,
                    EventPayload::TeamHeal {
                        healer: slot_idx,
                        amount: amt,
                    },
                );
            }
        }
    }

    fn apply_deal_hit<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        origin: ExecOrigin<'_>,
        mut hit: HitOrder,
        saw_ult_hit: &mut bool,
        pending: &mut EventList,
        sink: &mut S,
    ) {
        let slot_idx = origin.slot_idx;
        if hit.kind == HitSkillKind::Ultimate {
            *saw_ult_hit = true;
        }
        origin.cast.apply(&mut hit);
        let hit_landed = if hit.scope == TargetScope::SecondaryOnly {
            if (hit.mult > 0.0 || hit.flat_damage > 0.0) && world.target.target_count > 1 {
                if (self.squad[slot_idx].program.event_interest_mask & EventKind::HitDealt.bit())
                    != 0
                {
                    let cold = world
                        .target
                        .secondaries()
                        .iter()
                        .any(|s| s.active_inflict_elem() == Some(crate::api::Elem::Cryst));
                    let mut hev = BattleEvent::simple(
                        make_header(
                            world,
                            Some(slot_idx as u8),
                            EventPhase::AfterHit,
                            self.source.program_index,
                        ),
                        EventKind::HitDealt,
                    );
                    hev.skill_kind = Some(hit.kind);
                    hev.flag_a = hit.is_final_strike;
                    hev.flag_b = world.current_controller_slot() == slot_idx as u8;
                    hev.flag_c = cold;
                    self.dispatch_sync(world, EventPhase::AfterHit, hev, pending, sink);
                }
                true
            } else {
                false
            }
        } else {
            let damage = deal_hit_damage(
                world,
                slot_idx,
                self.squad,
                &hit,
                DamageKind::Direct,
                self,
                pending,
                sink,
            );
            if let Some(meta) = hit.basic_stage_meta {
                self.record_basic_stage_resolution(
                    world,
                    slot_idx,
                    meta,
                    hit.is_final_strike && damage > 0.0,
                    false,
                    false,
                    damage,
                    None,
                    self.source.program_index,
                    sink,
                );
            } else if hit.is_final_strike
                && damage > 0.0
                && world.current_controller_slot() == slot_idx as u8
            {
                self.final_strikes_completed += 1;
            }
            if world.target.conditions.allow_target_kill && hit.finishes_ultimate && damage > 0.0 {
                pending.push(BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot_idx as u8),
                        EventPhase::DeferredReaction,
                        self.source.program_index,
                    ),
                    EventKind::TargetDefeated,
                ));
            }
            damage > 0.0
        };
        if origin.cast.kind == HitSkillKind::Combo
            && hit.kind == HitSkillKind::Combo
            && hit_landed
            && std::mem::take(&mut world.active_slots_mut()[slot_idx].combo_hit_pending)
        {
            pending.push(BattleEvent::simple(
                make_header(
                    world,
                    Some(slot_idx as u8),
                    EventPhase::DeferredReaction,
                    self.source.program_index,
                ),
                EventKind::AllyComboExecuted,
            ));
        }
    }
}
