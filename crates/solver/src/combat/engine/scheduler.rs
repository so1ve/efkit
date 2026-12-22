use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::combat::api::{
    ActorActionSpan, ChainStageSpan, CinematicSpan, CueConditionKind, HoldKind,
    InstructionActionKind, ProgramInstruction, ScenarioMode, SectionKind, TargetInput,
};
use crate::combat::engine::damage::{deal_hit_damage, settle_fixed_true_damage, upsert_buff};
use crate::combat::engine::reactions::{
    apply_arts_infliction, apply_phys_anomaly, consume_arts_anomalies, consume_arts_infliction,
    on_buff_applied_gear_hooks, on_heal_proc_gear_hooks, on_skill_cast_start,
    on_skill_sp_recovered_gear_hooks, on_status_effect_gear_hooks, trigger_forced_arts_anomaly,
};
use crate::combat::engine::world::{
    ActiveFieldInstance, DamagePoolInstance, MAX_SP_MILLI, OneShotSpRefundCoupon, SquadSlotStatic,
    WorldState,
};
use crate::combat::operators::{
    BuffKind, BuffRequest, CombatFact, EffectEmitter, ElemFilter, EnergySourceTag, FieldKind,
    HitOrder, HitSkillKind, InlineCues, LocalCueEnum, MoveBlock, MoveDescriptor, MoveList,
    TargetEntityKind, TargetScope, WorldEffect,
};

#[derive(Clone, Debug)]
enum EventPayload {
    AttackStageHit {
        chain_gen: u32,
        slot: u8,
        stage_index: u8,
        total_stages: u8,
        is_final_strike: bool,
        elem: crate::combat::api::Elem,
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
    },
    PlungeHit {
        slot: u8,
        program_index: Option<usize>,
    },
    FieldExpiry {
        owner_slot: u8,
        kind: FieldKind,
        opened_combat_ms: u64,
    },
    DamagePoolExpiry {
        owner_slot: u8,
        opened_combat_ms: u64,
    },
}

#[derive(Clone, Debug)]
struct ScheduledEvent {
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

#[derive(Clone, Debug)]
pub struct ExecutedCueRecord {
    pub program_index: usize,
    pub press_number: Option<u32>,
    pub executed: bool,
    pub resolved_slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub action_label: String,
    pub short_label: String,
    pub form_id: String,
    pub icon_kind: String,
    pub cue_badge: String,
    pub is_off_field: bool,
    pub press_elapsed_ms: u64,
    pub release_elapsed_ms: u64,
    pub press_combat_ms: u64,
    pub release_combat_ms: u64,
    pub cinematic_ms: u32,
    pub sp_before: f64,
    pub sp_after: f64,
    pub sp_cost: f64,
    pub sp_delta_note: String,
    pub ult_pct_after: [f64; 4],
    pub enemy_badges: Vec<String>,
    pub covered_buffs: Vec<String>,
    pub blocked_reason: Option<String>,
    pub ergonomics_cost: u16,
}

#[derive(Clone, Debug)]
pub struct SimulationResult {
    pub world: WorldState,
    pub cue_records: Vec<ExecutedCueRecord>,
    pub executed_mask: Vec<bool>,
    pub total_ergonomics_cost: u32,
    pub button_press_count: u32,
    pub any_blocked: bool,
}

#[derive(Clone)]
struct SchedulerCtx<'a> {
    squad: &'a [SquadSlotStatic],
    horizon_combat_ms: Option<u64>,
    queue: BinaryHeap<ScheduledEvent>,
    next_seq: u64,
    controller_chain_gen: u32,
    controller_stage_idx: u8,
    controller_swing_in_flight: bool,
    active_chain_span_idx: Option<usize>,
    active_chain_hit_landed: bool,
    final_strikes_completed: u32,
    pools_settled_completed: u32,
    next_input_ready_elapsed_ms: u64,
}

impl<'a> SchedulerCtx<'a> {
    fn push_event(&mut self, at_combat_ms: u64, priority: u8, payload: EventPayload) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.queue.push(ScheduledEvent {
            at_combat_ms,
            seq,
            priority,
            payload,
        });
    }

    fn cancel_controller_swing(&mut self, world: &mut WorldState, reset_stage_to_zero: bool) {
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

    fn ensure_controller_attacking(&mut self, world: &mut WorldState) {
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

    fn shift_in_flight_chain_for_cinematic(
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

    fn has_pending_active_cues(&self) -> bool {
        self.queue.iter().any(|ev| {
            matches!(
                ev.payload,
                EventPayload::OperatorCue {
                    drains_tail: true,
                    ..
                } | EventPayload::PlungeHit { .. }
            )
        })
    }

    fn broadcast_facts(&mut self, world: &mut WorldState, mut pending_facts: Vec<CombatFact>) {
        let mut hops = 0u8;
        while !pending_facts.is_empty() && hops < 8 {
            hops += 1;
            let batch: Vec<CombatFact> = std::mem::take(&mut pending_facts);
            for fact in &batch {
                for listener_idx in 0..self.squad.len() {
                    let mut listener_fx = Vec::new();
                    {
                        let view = world.make_world_view(listener_idx, self.squad);
                        let mut local_state = world.slots[listener_idx].local_state.clone();
                        let mut emitter = EffectEmitter::new(&mut listener_fx);
                        self.squad[listener_idx].kit.on_fact(
                            &mut local_state,
                            fact,
                            view,
                            &mut emitter,
                        );
                        world.slots[listener_idx].local_state = local_state;
                    }
                    if !listener_fx.is_empty() {
                        let mut dummy_sp = 0i64;
                        self.apply_effect_batch(
                            world,
                            listener_idx,
                            HitSkillKind::Other,
                            &mut dummy_sp,
                            listener_fx,
                            &mut pending_facts,
                        );
                    }
                }
            }
        }
    }

    fn process_effects_and_facts(
        &mut self,
        world: &mut WorldState,
        origin_slot: usize,
        program_index: Option<usize>,
        cast_kind: HitSkillKind,
        mut pending_sp_convert_milli: i64,
        initial_effects: Vec<WorldEffect>,
    ) {
        let prev_prog = world.trace.active_program_index;
        let prev_slot = world.trace.active_press_slot;
        if program_index.is_some() {
            world.trace.active_program_index = program_index;
            world.trace.active_press_slot = Some(origin_slot as u8);
        }

        let mut pending_facts: Vec<CombatFact> = Vec::new();
        self.apply_effect_batch(
            world,
            origin_slot,
            cast_kind,
            &mut pending_sp_convert_milli,
            initial_effects,
            &mut pending_facts,
        );

        // Net SP team ultimate energy conversion (6.5 base energy per 100 net SP)
        let net_sp = pending_sp_convert_milli.max(0);
        if net_sp > 0 {
            let base_usp_milli = (net_sp * 65) / 1000;
            if base_usp_milli > 0 {
                for tidx in 0..self.squad.len() {
                    if self.squad[tidx].accepts_sp_convert {
                        world.grant_energy(
                            tidx,
                            self.squad,
                            base_usp_milli,
                            false,
                            EnergySourceTag::SpConvert,
                        );
                    }
                }
            }
        }

        if !pending_facts.is_empty() {
            self.broadcast_facts(world, pending_facts);
        }

        world.trace.active_program_index = prev_prog;
        world.trace.active_press_slot = prev_slot;
    }

    fn apply_effect_batch(
        &mut self,
        world: &mut WorldState,
        slot_idx: usize,
        cast_kind: HitSkillKind,
        pending_sp_convert_milli: &mut i64,
        effects: Vec<WorldEffect>,
        pending_facts: &mut Vec<CombatFact>,
    ) {
        let now = world.clock.combat_ms;
        let prev_cast_kind = world.slots[slot_idx].weapon_rt.active_cast_kind;
        if cast_kind != HitSkillKind::Other {
            world.slots[slot_idx].weapon_rt.active_cast_kind = Some(cast_kind);
        }

        for fx in effects {
            match fx {
                WorldEffect::DealHit(hit) => {
                    deal_hit_damage(world, slot_idx, self.squad, &hit, false, pending_facts);
                }
                WorldEffect::SettleFixedTrueDamage {
                    amount,
                    poise,
                    label,
                } => {
                    settle_fixed_true_damage(
                        world,
                        slot_idx,
                        self.squad,
                        amount,
                        poise,
                        label,
                        pending_facts,
                    );
                }
                WorldEffect::ApplyArtsInfliction {
                    elem,
                    from_battle,
                    scope,
                } => {
                    apply_arts_infliction(
                        world,
                        slot_idx,
                        self.squad,
                        elem,
                        from_battle,
                        scope,
                        pending_facts,
                    );
                }
                WorldEffect::ConsumeArtsInfliction {
                    filter,
                    emit_consume_fact,
                    scope,
                } => {
                    consume_arts_infliction(
                        world,
                        slot_idx,
                        self.squad,
                        filter,
                        0,
                        emit_consume_fact,
                        scope,
                        pending_facts,
                    );
                }
                WorldEffect::ConsumeArtsInflictionStacks {
                    filter,
                    max_stacks,
                    emit_consume_fact,
                } => {
                    consume_arts_infliction(
                        world,
                        slot_idx,
                        self.squad,
                        filter,
                        max_stacks,
                        emit_consume_fact,
                        TargetScope::Single,
                        pending_facts,
                    );
                }
                WorldEffect::TriggerForcedArtsAnomaly {
                    kind,
                    dur_ms,
                    enh_rate,
                    extra_levels,
                    from_battle,
                    scope,
                } => {
                    trigger_forced_arts_anomaly(
                        world,
                        slot_idx,
                        self.squad,
                        kind,
                        dur_ms,
                        enh_rate,
                        extra_levels,
                        from_battle,
                        scope,
                        pending_facts,
                    );
                }
                WorldEffect::ConsumeArtsAnomalies {
                    burning,
                    conduct,
                    frozen,
                    corrupt,
                    from_battle,
                } => {
                    consume_arts_anomalies(
                        world,
                        slot_idx,
                        self.squad,
                        burning,
                        conduct,
                        frozen,
                        corrupt,
                        from_battle,
                        pending_facts,
                    );
                }
                WorldEffect::ApplyPhysAnomaly {
                    kind,
                    applied_cc,
                    from_battle,
                    crush_mult_scale,
                } => {
                    apply_phys_anomaly(
                        world,
                        slot_idx,
                        self.squad,
                        kind,
                        applied_cc,
                        from_battle,
                        crush_mult_scale,
                        pending_facts,
                    );
                }
                WorldEffect::AddBreakStacksDirectly { count } => {
                    if count > 0 {
                        world.target.break_stacks = (world.target.break_stacks + count).min(4);
                        pending_facts.push(CombatFact::PhysAnomalyApplied {
                            source_slot: slot_idx as u8,
                            kind: crate::combat::operators::PhysAnomalyKind::Break,
                            new_break_stacks: world.target.break_stacks,
                            consumed_break_stacks: 0,
                            applied_cc: false,
                        });
                    }
                }
                WorldEffect::RefundCastSp { sp_milli } => {
                    if sp_milli > 0 {
                        *pending_sp_convert_milli =
                            pending_sp_convert_milli.saturating_sub(sp_milli);
                        world.sp_consumed_total_milli =
                            (world.sp_consumed_total_milli - sp_milli).max(0);
                        let next_sp = world.sp_milli + sp_milli;
                        if next_sp > MAX_SP_MILLI {
                            world.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
                            world.sp_milli = MAX_SP_MILLI;
                        } else {
                            world.sp_milli = next_sp;
                        }
                    }
                }
                WorldEffect::RecoverSkillSp { sp_milli } => {
                    if sp_milli > 0 {
                        let next_sp = world.sp_milli + sp_milli;
                        if next_sp > MAX_SP_MILLI {
                            world.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
                            world.sp_milli = MAX_SP_MILLI;
                        } else {
                            world.sp_milli = next_sp;
                        }
                        world.sp_recovered_total_milli += sp_milli;
                        on_skill_sp_recovered_gear_hooks(world, slot_idx, self.squad);
                    }
                }
                WorldEffect::GrantSelfEnergy {
                    amount_milli,
                    flat,
                    source,
                } => {
                    world.grant_energy(slot_idx, self.squad, amount_milli, flat, source);
                }
                WorldEffect::GrantSlotEnergy {
                    target_slot,
                    amount_milli,
                    flat,
                } => {
                    if let Some(ts) = self.squad.iter().position(|s| s.slot == target_slot) {
                        world.grant_energy(
                            ts,
                            self.squad,
                            amount_milli,
                            flat,
                            EnergySourceTag::TalentFlat,
                        );
                    }
                }
                WorldEffect::ApplyBuff(req) => {
                    upsert_buff(world, slot_idx as u8, &req);
                    on_buff_applied_gear_hooks(world, slot_idx as u8, self.squad, &req);
                }
                WorldEffect::ApplyStatusEffect {
                    kind,
                    dur_combat_ms,
                } => {
                    let _ = dur_combat_ms;
                    on_status_effect_gear_hooks(world, slot_idx as u8, self.squad, kind);
                }
                WorldEffect::ApplyAllAlliesSelfArts {
                    key,
                    label,
                    value,
                    dur_combat_ms,
                } => {
                    for tidx in 0..self.squad.len() {
                        upsert_buff(
                            world,
                            tidx as u8,
                            &BuffRequest::new(
                                key,
                                label,
                                BuffKind::SelfArts,
                                ElemFilter::All,
                                value,
                                dur_combat_ms,
                            ),
                        );
                    }
                }
                WorldEffect::OpenDamageRecordingPool {
                    rate,
                    dur_combat_ms,
                    label,
                } => {
                    let exp = now + dur_combat_ms;
                    let owner_fslot = self.squad[slot_idx].slot;
                    if world.trace.enabled {
                        for sp in &mut world.trace.buff_spans {
                            if sp.category == "pool"
                                && sp.owner_slot == Some(owner_fslot)
                                && sp.end_combat_ms > now
                            {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                    }
                    world
                        .target
                        .damage_pools
                        .retain(|p| p.owner_slot != slot_idx as u8);
                    world.target.damage_pools.push(DamagePoolInstance {
                        owner_slot: slot_idx as u8,
                        label,
                        rate,
                        accumulated: 0.0,
                        opened_combat_ms: now,
                        opened_elapsed_ms: world.clock.elapsed_ms,
                        expires_combat_ms: exp,
                    });
                    if world.trace.enabled {
                        world
                            .trace
                            .buff_spans
                            .push(crate::combat::api::BuffCoverageSpan {
                                key: format!("pool_{owner_fslot}_{now}"),
                                label: label.to_string(),
                                category: "pool".to_string(),
                                owner_slot: Some(owner_fslot),
                                element: Some(self.squad[slot_idx].panel.report.element),
                                value_label: format!("记录{:.0}%真伤", rate * 100.0),
                                start_elapsed_ms: world.clock.elapsed_ms,
                                end_elapsed_ms: world.clock.elapsed_ms + dur_combat_ms,
                                start_combat_ms: now,
                                end_combat_ms: exp,
                            });
                    }
                    self.push_event(
                        exp,
                        15,
                        EventPayload::DamagePoolExpiry {
                            owner_slot: slot_idx as u8,
                            opened_combat_ms: now,
                        },
                    );
                }
                WorldEffect::CloseDamageRecordingPool { poise, label } => {
                    if let Some(pos) = world
                        .target
                        .damage_pools
                        .iter()
                        .position(|p| p.owner_slot == slot_idx as u8)
                    {
                        let pool = world.target.damage_pools.remove(pos);
                        let owner_fslot = self.squad[slot_idx].slot;
                        if world.trace.enabled {
                            if let Some(sp) = world.trace.buff_spans.iter_mut().rev().find(|b| {
                                b.category == "pool"
                                    && b.owner_slot == Some(owner_fslot)
                                    && b.start_combat_ms == pool.opened_combat_ms
                            }) {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                        self.pools_settled_completed += 1;
                        settle_fixed_true_damage(
                            world,
                            slot_idx,
                            self.squad,
                            pool.accumulated,
                            poise,
                            label,
                            pending_facts,
                        );
                    }
                }
                WorldEffect::OpenField {
                    kind,
                    dur_combat_ms,
                    label,
                } => {
                    let exp = now + dur_combat_ms;
                    let field_key_prefix = format!("field_{}_", kind as u8);
                    if world.trace.enabled {
                        for sp in &mut world.trace.buff_spans {
                            if sp.key.starts_with(&field_key_prefix) && sp.end_combat_ms > now {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                    }
                    world.active_fields.retain(|f| f.kind != kind);
                    world.active_fields.push(ActiveFieldInstance {
                        owner_slot: slot_idx as u8,
                        kind,
                        label,
                        opened_combat_ms: now,
                        expires_combat_ms: exp,
                    });
                    if world.trace.enabled {
                        let owner_fslot = self.squad[slot_idx].slot;
                        world
                            .trace
                            .buff_spans
                            .push(crate::combat::api::BuffCoverageSpan {
                                key: format!("{field_key_prefix}{now}"),
                                label: label.to_string(),
                                category: "field".to_string(),
                                owner_slot: Some(owner_fslot),
                                element: Some(self.squad[slot_idx].panel.report.element),
                                value_label: "场地激活".to_string(),
                                start_elapsed_ms: world.clock.elapsed_ms,
                                end_elapsed_ms: world.clock.elapsed_ms + dur_combat_ms,
                                start_combat_ms: now,
                                end_combat_ms: exp,
                            });
                    }
                    self.push_event(
                        exp,
                        14,
                        EventPayload::FieldExpiry {
                            owner_slot: slot_idx as u8,
                            kind,
                            opened_combat_ms: now,
                        },
                    );
                }
                WorldEffect::CloseField { kind } => {
                    if world.close_field(kind) && world.trace.enabled {
                        let field_key_prefix = format!("field_{}_", kind as u8);
                        for sp in &mut world.trace.buff_spans {
                            if sp.key.starts_with(&field_key_prefix) && sp.end_combat_ms > now {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                    }
                }
                WorldEffect::SetTargetEntity { kind, active } => {
                    if active {
                        world.target.entities_mask |= kind.bit();
                    } else {
                        world.target.entities_mask &= !kind.bit();
                    }
                }
                WorldEffect::OpenComboOpportunity {
                    reason,
                    dur_combat_ms,
                    consumed_stacks,
                    elem,
                } => {
                    world.open_prompt_for_slot(
                        slot_idx as u8,
                        reason,
                        dur_combat_ms,
                        consumed_stacks,
                        elem,
                    );
                }
                WorldEffect::ReduceSlotComboCd {
                    target_slot,
                    amount_ms,
                } => {
                    if let Some(d_idx) = self.squad.iter().position(|s| s.slot == target_slot)
                        && let Some(sw) = world.slots.get_mut(d_idx)
                    {
                        sw.combo_cd_work_remain_x100 = sw
                            .combo_cd_work_remain_x100
                            .saturating_sub(amount_ms.saturating_mul(100));
                    }
                }
                WorldEffect::ScaleSelfComboCdRemaining { keep_ratio } => {
                    let sw = &mut world.slots[slot_idx];
                    sw.combo_cd_work_remain_x100 = ((sw.combo_cd_work_remain_x100 as f64)
                        * keep_ratio.clamp(0.0, 1.0))
                    .round() as u64;
                }
                WorldEffect::SetSelfComboCdRate {
                    rate_x100,
                    until_combat_ms,
                } => {
                    let sw = &mut world.slots[slot_idx];
                    sw.combo_cd_rate_x100 = rate_x100.max(50);
                    sw.combo_cd_rate_until_ms = until_combat_ms;
                }
                WorldEffect::SetForcedController { until_combat_ms } => {
                    let prev_ctrl = world.current_controller_slot();
                    world.forced_controller = Some((slot_idx as u8, until_combat_ms));
                    if prev_ctrl != slot_idx as u8 {
                        self.cancel_controller_swing(world, true);
                    }
                }
                WorldEffect::LockSelfEnergyGain { until_combat_ms } => {
                    world.slots[slot_idx].energy_lock_until_ms = until_combat_ms;
                }
                WorldEffect::ArmOneShotAllySpRefund {
                    elem_mask,
                    min_cost_milli,
                    refund_milli,
                    dur_combat_ms,
                } => {
                    world.sp_coupons.retain(|c| c.owner_slot != slot_idx as u8);
                    world.sp_coupons.push(OneShotSpRefundCoupon {
                        owner_slot: slot_idx as u8,
                        elem_mask,
                        min_cost_milli,
                        refund_milli,
                        expires_combat_ms: now + dur_combat_ms,
                    });
                }
                WorldEffect::SetTargetControl {
                    immobilize_ms,
                    slow_ms,
                } => {
                    if immobilize_ms > 0 {
                        world.target.immobilized_until_ms =
                            world.target.immobilized_until_ms.max(now + immobilize_ms);
                    }
                    if slow_ms > 0 {
                        world.target.slowed_until_ms =
                            world.target.slowed_until_ms.max(now + slow_ms);
                    }
                    pending_facts.push(CombatFact::TargetControlApplied {
                        source_slot: slot_idx as u8,
                    });
                }
                WorldEffect::TriggerHealProc {
                    is_combo,
                    target_controller_only,
                } => {
                    on_heal_proc_gear_hooks(
                        world,
                        slot_idx,
                        self.squad,
                        is_combo,
                        target_controller_only,
                    );
                }
                WorldEffect::ScheduleLocalCue {
                    delay_combat_ms,
                    cue,
                    drains_tail,
                } => {
                    self.push_event(
                        now + delay_combat_ms,
                        10,
                        EventPayload::OperatorCue {
                            slot: slot_idx as u8,
                            cue,
                            program_index: world.trace.active_program_index,
                            cast_kind: HitSkillKind::Other,
                            pending_sp_convert_milli: 0,
                            drains_tail,
                        },
                    );
                }
            }
        }

        world.slots[slot_idx].weapon_rt.active_cast_kind = prev_cast_kind;
    }

    fn fire_due_events_at_now(&mut self, world: &mut WorldState) {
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
                    ..
                } => {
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
                    let consumed_water_field = world.close_field(FieldKind::PlungeWaterGraphic);
                    if consumed_water_field && world.trace.enabled {
                        let prefix = format!("field_{}_", FieldKind::PlungeWaterGraphic as u8);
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
                    let mut facts = vec![CombatFact::PlungeImpact {
                        controller_slot: slot,
                        consumed_water_field,
                    }];
                    deal_hit_damage(world, slot_idx, self.squad, &hit, false, &mut facts);
                    self.broadcast_facts(world, facts);

                    world.trace.active_program_index = prev_prog;
                    world.trace.active_press_slot = prev_slot;
                    world.record_hud_keyframe(self.squad);
                    self.ensure_controller_attacking(world);
                }
                EventPayload::FieldExpiry {
                    owner_slot,
                    kind,
                    opened_combat_ms,
                } => {
                    if let Some(pos) = world.active_fields.iter().position(|f| {
                        f.owner_slot == owner_slot
                            && f.kind == kind
                            && f.opened_combat_ms == opened_combat_ms
                    }) {
                        world.active_fields.remove(pos);
                        self.broadcast_facts(
                            world,
                            vec![CombatFact::FieldExpired { owner_slot, kind }],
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

    fn step_forward_until_next_tick(&mut self, world: &mut WorldState, max_combat_ms: u64) -> bool {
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

pub fn make_plunge_move_descriptor(world: &WorldState, slot_idx: usize) -> MoveDescriptor {
    let is_ctrl = world.current_controller_slot() as usize == slot_idx;
    let has_water_field = world.has_field(FieldKind::PlungeWaterGraphic);
    let block = if !is_ctrl {
        Some(MoveBlock::RequiresOnFieldController)
    } else if !has_water_field {
        Some(MoveBlock::NeedsField {
            kind: FieldKind::PlungeWaterGraphic,
            hint: "场上无古老图形水阵，无法施放下落攻击",
        })
    } else {
        None
    };

    MoveDescriptor {
        action: InstructionActionKind::Plunge,
        form_id: "plunge",
        label: "下落攻击",
        short_label: "下落",
        icon_kind: "plunge",
        cue_hint: "水阵下落浪",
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
        .describe_moves(&world.slots[slot_idx].local_state, view, list);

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
    if let Some(&m) = list.items.iter().find(|m| {
        m.action == inst.action && m.block.is_none() && m.derived_policy_key.is_none()
    }) {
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
        .describe_moves(&world.slots[slot_idx].local_state, view, list);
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
            .describe_moves(&world.slots[idx].local_state, v, list);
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
    squad: &[SquadSlotStatic],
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
            if slot_has_unblocked_ult_p2(world, squad, slot_idx, list) {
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
            if world.target.inflict_stacks >= needed {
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
            if world.active_fields_mask() != 0 {
                None
            } else {
                Some("当前场上无激活领域或水阵")
            }
        }
    }
}

fn snapshot_enemy_badges(world: &WorldState) -> Vec<String> {
    let now = world.clock.combat_ms;
    let mut out = Vec::new();
    if let Some(e) = world.target.inflict_elem
        && world.target.inflict_stacks > 0
    {
        out.push(format!("{}x{}", e.zh_label(), world.target.inflict_stacks));
    }
    if world.target.break_stacks > 0 {
        out.push(format!("破防x{}", world.target.break_stacks));
    }
    if world.target.burning_until_ms > now {
        out.push("燃烧".to_string());
    }
    if world.target.conduct_until_ms > now {
        out.push(format!("导电{}阶", world.target.conduct_level));
    }
    if world.target.frozen_until_ms > now {
        out.push("冻结".to_string());
    }
    if world.target.corrupt_until_ms > now {
        out.push(format!("腐蚀-{:.0}%", world.target.corrupt_shred));
    }
    if world.target.fracture_until_ms > now {
        out.push("碎甲".to_string());
    }
    if (world.target.entities_mask & TargetEntityKind::OriginiumCrystal.bit()) != 0 {
        out.push("源石结晶".to_string());
    }
    if world.target.stagger_until_ms > now {
        out.push("失衡".to_string());
    }
    for f in &world.active_fields {
        if f.expires_combat_ms > now {
            out.push(f.label.to_string());
        }
    }
    for p in &world.target.damage_pools {
        if p.expires_combat_ms > now {
            out.push(format!("{}:{:.0}", p.label, p.accumulated));
        }
    }
    out
}

fn snapshot_covered_buffs(
    world: &WorldState,
    slot_u8: u8,
    elem: crate::combat::api::Elem,
) -> Vec<String> {
    let now = world.clock.combat_ms;
    let mut out = Vec::new();
    for b in &world.buffs {
        if b.expires_combat_ms <= now {
            continue;
        }
        let relevant = match b.kind {
            BuffKind::SelfAtk
            | BuffKind::SelfCrit
            | BuffKind::SelfCritDmg
            | BuffKind::SelfDmg
            | BuffKind::SelfBattleDmg
            | BuffKind::SelfNormalAtk
            | BuffKind::SelfAmp => b.owner_slot == slot_u8 && b.elem_filter.matches(elem),
            BuffKind::TeamOthersAtk | BuffKind::TeamOthersDmg | BuffKind::TeamOthersDmgStack => {
                b.owner_slot != slot_u8 && b.elem_filter.matches(elem)
            }
            BuffKind::TeamAtk
            | BuffKind::TeamAtkStack
            | BuffKind::TeamDmg
            | BuffKind::TeamAmp
            | BuffKind::EnemyVuln
            | BuffKind::EnemyResShred => b.elem_filter.matches(elem),
            BuffKind::TargetConductOmni => world.target.conduct_until_ms > now,
            BuffKind::SelfArts
            | BuffKind::SelfAllAttrPct
            | BuffKind::NextComboBonus
            | BuffKind::TeamDmgReduction
            | BuffKind::NextCrushScale => false,
        };
        if relevant && !out.iter().any(|x| x == b.label) {
            out.push(b.label.to_string());
        }
    }
    for p in &world.target.damage_pools {
        if p.expires_combat_ms > now && !out.iter().any(|x| x == p.label) {
            out.push(p.label.to_string());
        }
    }
    out
}

fn snapshot_ult_pct(world: &WorldState, squad: &[SquadSlotStatic]) -> [f64; 4] {
    let mut out = [0.0; 4];
    for (i, sw) in world.slots.iter().enumerate() {
        let fslot = squad.get(i).map(|s| s.slot as usize).unwrap_or(i).min(3);
        if sw.ult_cost_milli > 0 {
            out[fslot] =
                ((sw.energy_milli as f64) / (sw.ult_cost_milli as f64) * 100.0).clamp(0.0, 100.0);
        }
    }
    out
}

#[derive(Clone)]
pub struct SimStepper<'a> {
    pub world: WorldState,
    ctx: SchedulerCtx<'a>,
    pub scenario: ScenarioMode,
    pub total_ergonomics_cost: u32,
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
        };
        ctx.ensure_controller_attacking(&mut world);

        Self {
            world,
            ctx,
            scenario,
            total_ergonomics_cost: 0,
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
    pub fn final_strikes_completed(&self) -> u32 {
        self.ctx.final_strikes_completed
    }

    #[inline]
    pub fn has_pending_active_cues(&self) -> bool {
        self.ctx.has_pending_active_cues()
    }

    #[inline]
    pub fn input_ready(&self) -> bool {
        self.world.clock.elapsed_ms >= self.ctx.next_input_ready_elapsed_ms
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
        self.ctx.squad[slot_idx]
            .kit
            .describe_moves(&self.world.slots[slot_idx].local_state, view, list);
        if include_plunge {
            list.items.push(make_plunge_move_descriptor(&self.world, slot_idx));
        }
    }

    pub fn step_instruction(
        &mut self,
        prog_idx: usize,
        inst: &ProgramInstruction,
        enable_trace: bool,
        cue_records: &mut Vec<ExecutedCueRecord>,
        move_scratch: &mut MoveList,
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
            if enable_trace {
                let fb_op = squad
                    .iter()
                    .find(|s| inst.matches_operator(&s.operator_id, &s.operator_name))
                    .or_else(|| squad.iter().find(|s| s.slot == inst.slot));
                cue_records.push(ExecutedCueRecord {
                    program_index: prog_idx,
                    press_number: None,
                    executed: false,
                    resolved_slot: fb_op.map(|s| s.slot).unwrap_or(inst.slot),
                    operator_id: fb_op
                        .map(|s| s.operator_id.clone())
                        .unwrap_or_else(|| inst.operator_id.clone()),
                    operator_name: fb_op
                        .map(|s| s.operator_name.clone())
                        .unwrap_or_else(|| inst.operator_name.clone()),
                    action_label: "超出限时".to_string(),
                    short_label: "超时".to_string(),
                    form_id: inst.form_id.clone().unwrap_or_default(),
                    icon_kind: "hold".to_string(),
                    cue_badge: "超出限时".to_string(),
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
                    ergonomics_cost: 0,
                });
            }
            return false;
        }

        // Resolve slot index (prefer matching canonical operator_id / alias, fallback to formation slot `inst.slot`)
        let slot_idx = squad
            .iter()
            .position(|s| inst.matches_operator(&s.operator_id, &s.operator_name))
            .or_else(|| squad.iter().position(|s| s.slot == inst.slot));

        let Some(slot_idx) = slot_idx else {
            self.any_blocked = true;
            if enable_trace {
                let missing_label = if !inst.operator_name.is_empty() {
                    inst.operator_name.as_str()
                } else {
                    inst.operator_id.as_str()
                };
                cue_records.push(ExecutedCueRecord {
                    program_index: prog_idx,
                    press_number: None,
                    executed: false,
                    resolved_slot: inst.slot,
                    operator_id: inst.operator_id.clone(),
                    operator_name: inst.operator_name.clone(),
                    action_label: "不在队伍中".to_string(),
                    short_label: "缺失".to_string(),
                    form_id: String::new(),
                    icon_kind: "battle".to_string(),
                    cue_badge: "干员缺失".to_string(),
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
                    ergonomics_cost: 0,
                });
            }
            return false;
        };

        // Semantic Hold Node
        if inst.action == InstructionActionKind::Hold {
            self.last_instruction_was_takeover_ult = false;
            let start_el = self.world.clock.elapsed_ms;
            let start_cb = self.world.clock.combat_ms;
            let sp_before = (self.world.sp_milli as f64) / 1000.0;
            let hk = inst.hold_kind.unwrap_or(HoldKind::CustomDuration);
            let base_pools = self.ctx.pools_settled_completed;

            let (label, max_wait) = match hk {
                HoldKind::MaxStacks => ("憋满4层状态", 12_000u64),
                HoldKind::PoolSettle => ("等待真伤池结算", 21_000u64),
                HoldKind::CustomDuration => {
                    let dur = inst.hold_ms.unwrap_or(1000).clamp(100, 15_000) as u64;
                    ("主控持续平A", dur)
                }
                HoldKind::EndTakeover => {
                    // Explicitly exit an active forced-controller takeover window early to cycle sooner.
                    self.world.forced_controller = None;
                    ("提前切出", 0u64)
                }
            };
            let cap_ms = horizon_combat_ms
                .map(|h| h.min(start_cb + max_wait))
                .unwrap_or(start_cb + max_wait);

            let had_active_pool = self
                .world
                .target
                .damage_pools
                .iter()
                .any(|p| p.expires_combat_ms > start_cb);

            let check_hold_done = |world: &WorldState, pools_done: u32| -> bool {
                match hk {
                    HoldKind::MaxStacks => {
                        world.target.inflict_stacks >= 4 || world.target.break_stacks >= 4
                    }
                    HoldKind::PoolSettle => {
                        had_active_pool
                            && (pools_done > base_pools
                                || world
                                    .target
                                    .damage_pools
                                    .iter()
                                    .all(|p| p.expires_combat_ms <= world.clock.combat_ms))
                    }
                    HoldKind::CustomDuration => false,
                    HoldKind::EndTakeover => true,
                }
            };

            let mut satisfied = matches!(hk, HoldKind::CustomDuration | HoldKind::EndTakeover);
            let immediate_no_pool = matches!(hk, HoldKind::PoolSettle) && !had_active_pool;
            while !immediate_no_pool && self.world.clock.combat_ms < cap_ms {
                if check_hold_done(&self.world, self.ctx.pools_settled_completed) {
                    satisfied = true;
                    break;
                }
                if !self
                    .ctx
                    .step_forward_until_next_tick(&mut self.world, cap_ms)
                {
                    break;
                }
            }
            if !satisfied
                && !immediate_no_pool
                && check_hold_done(&self.world, self.ctx.pools_settled_completed)
            {
                satisfied = true;
            }
            if !satisfied {
                self.any_blocked = true;
            }

            if enable_trace {
                let sp_after = (self.world.sp_milli as f64) / 1000.0;
                let blocked_reason = if satisfied {
                    None
                } else if immediate_no_pool {
                    Some("当前场上没有开启中的真伤记录池".to_string())
                } else {
                    Some(
                        match hk {
                            HoldKind::MaxStacks => "等待超时，目标未能叠满4层状态",
                            HoldKind::PoolSettle => "等待超时，真伤池未能在窗口内结算",
                            HoldKind::CustomDuration => "等待超时",
                            HoldKind::EndTakeover => "提前切出",
                        }
                        .to_string(),
                    )
                };
                cue_records.push(ExecutedCueRecord {
                    program_index: prog_idx,
                    press_number: None,
                    executed: satisfied,
                    resolved_slot: squad[slot_idx].slot,
                    operator_id: squad[slot_idx].operator_id.clone(),
                    operator_name: squad[slot_idx].operator_name.clone(),
                    action_label: label.to_string(),
                    short_label: label.to_string(),
                    form_id: "hold".to_string(),
                    icon_kind: "hold".to_string(),
                    cue_badge: if matches!(hk, HoldKind::EndTakeover) {
                        "切出循环".to_string()
                    } else if satisfied {
                        format!(
                            "{:.1}s",
                            (self.world.clock.combat_ms - start_cb) as f64 / 1000.0
                        )
                    } else {
                        "等待超时".to_string()
                    },
                    is_off_field: false,
                    press_elapsed_ms: start_el,
                    release_elapsed_ms: self.world.clock.elapsed_ms,
                    press_combat_ms: start_cb,
                    release_combat_ms: self.world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before,
                    sp_after,
                    sp_cost: 0.0,
                    sp_delta_note: format!("{:+.0}", sp_after - sp_before),
                    ult_pct_after: snapshot_ult_pct(&self.world, squad),
                    enemy_badges: snapshot_enemy_badges(&self.world),
                    covered_buffs: Vec::new(),
                    blocked_reason,
                    ergonomics_cost: 0,
                });
            }
            return satisfied;
        }

        // Real player button press: advance until earliest legal cue alignment (or detect block!)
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
        let mut last_seen_label: Option<&'static str> = None;
        let mut max_fast_cap_ms: u64 = 0;
        let is_explicit_derived_battle = inst.action == InstructionActionKind::Battle
            && inst
                .form_id
                .as_deref()
                .is_some_and(|f| !f.trim().is_empty() && f.trim() != "battle");

        loop {
            self.ctx.fire_due_events_at_now(&mut self.world);
            self.ctx.ensure_controller_attacking(&mut self.world);

            let now_cb = self.world.clock.combat_ms;
            let now_el = self.world.clock.elapsed_ms;
            let input_ready = now_el >= self.ctx.next_input_ready_elapsed_ms;
            let actor_ready = now_cb >= self.world.slots[slot_idx].actor_busy_until_ms;

            let mv_opt = find_matching_move(&self.world, squad, slot_idx, inst, move_scratch);
            if let Some(ref mv) = mv_opt {
                last_seen_label = Some(mv.label);
            }
            let cue_err = check_cue_condition(
                &self.world,
                &self.ctx,
                squad,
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
                    if enable_trace {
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

                if is_explicit_derived_battle && !pending_active {
                    let fast_cap_ms = if is_explicit_derived_battle {
                        420u64
                    } else {
                        0
                    };
                    if fast_cap_ms == 0 || now_cb >= wait_started_cb + fast_cap_ms {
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
                    chosen_move = Err(if enable_trace {
                        let deficit = (self.world.slots[slot_idx].ult_cost_milli
                            - self.world.slots[slot_idx].energy_milli)
                            as f64
                            / 1000.0;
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
                    .step_forward_until_next_tick(&mut self.world, deadline_cb)
            {
                if inst.action == InstructionActionKind::Ultimate
                    && self.world.effective_energy_milli(slot_idx)
                        < self.world.slots[slot_idx].ult_cost_milli
                {
                    self.world.record_blocked_ult_attempt(slot_idx);
                }
                chosen_move = Err(if enable_trace {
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

        match chosen_move {
            Err(reason_opt) => {
                self.any_blocked = true;
                self.button_press_count += 1;
                if enable_trace {
                    let fallback_lbl = last_seen_label.unwrap_or(match inst.action {
                        InstructionActionKind::Battle => "战技",
                        InstructionActionKind::Combo => "连携技",
                        InstructionActionKind::Ultimate => "终结技",
                        InstructionActionKind::UltimateP2 => "二段终结技",
                        InstructionActionKind::Plunge => "下落攻击",
                        InstructionActionKind::Pickup => "场地拾取",
                        InstructionActionKind::Hold => "战术停手",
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
                    cue_records.push(ExecutedCueRecord {
                        program_index: prog_idx,
                        press_number: Some(self.button_press_count),
                        executed: false,
                        resolved_slot: squad[slot_idx].slot,
                        operator_id: squad[slot_idx].operator_id.clone(),
                        operator_name: squad[slot_idx].operator_name.clone(),
                        action_label: fallback_lbl.to_string(),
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
                        ergonomics_cost: 0,
                    });
                }
                false
            }
            Ok(mv) => {
                self.button_press_count += 1;
                self.total_ergonomics_cost += mv.ergonomics_cost as u32;
                self.last_instruction_was_takeover_ult =
                    mv.action == InstructionActionKind::Ultimate && !mv.can_off_field;
                let press_el = self.world.clock.elapsed_ms;
                let press_cb = self.world.clock.combat_ms;
                let sp_before = (self.world.sp_milli as f64) / 1000.0;
                let is_ctrl = self.world.current_controller_slot() as usize == slot_idx;
                let is_off_field = !is_ctrl && mv.can_off_field;

                if is_ctrl {
                    self.ctx
                        .cancel_controller_swing(&mut self.world, !mv.preserves_controller_chain);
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
                    self.world.slots[slot_idx].ult_cd_until_ms = press_cb + ucd;
                }
                if mv.consumes_combo_prompt {
                    let _ = self.world.consume_one_prompt_for_slot(slot_idx as u8);
                }
                if let Some(base_ccd) = mv.starts_combo_cd_ms {
                    let cdr = squad[slot_idx].panel.report.combo_cd_reduction;
                    let eff_ms = ((base_ccd as f64) * (1.0 - cdr).max(0.1)).round();
                    self.world.slots[slot_idx].combo_cd_work_remain_x100 =
                        (eff_ms * 100.0).round() as u64;
                }

                let cast_kind = match mv.action {
                    InstructionActionKind::Battle => {
                        self.world.slots[slot_idx].stats.battle_casts += 1;
                        HitSkillKind::Battle
                    }
                    InstructionActionKind::Combo => {
                        self.world.slots[slot_idx].stats.combo_casts += 1;
                        HitSkillKind::Combo
                    }
                    InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2 => {
                        if mv.action == InstructionActionKind::Ultimate {
                            self.world.slots[slot_idx].stats.ult_casts += 1;
                        }
                        HitSkillKind::Ultimate
                    }
                    InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                        HitSkillKind::Attack
                    }
                    InstructionActionKind::Hold => HitSkillKind::Other,
                };
                if matches!(
                    cast_kind,
                    HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
                ) {
                    let prev_prog = self.world.trace.active_program_index;
                    let prev_slot = self.world.trace.active_press_slot;
                    self.world.trace.active_program_index = Some(prog_idx);
                    self.world.trace.active_press_slot = Some(slot_idx as u8);
                    on_skill_cast_start(&mut self.world, slot_idx, squad, cast_kind);
                    self.world.trace.active_program_index = prev_prog;
                    self.world.trace.active_press_slot = prev_slot;
                }

                if mv.action == InstructionActionKind::Combo {
                    self.ctx.process_effects_and_facts(
                        &mut self.world,
                        slot_idx,
                        Some(prog_idx),
                        HitSkillKind::Combo,
                        0,
                        Vec::new(),
                    );
                    self.ctx.broadcast_facts(
                        &mut self.world,
                        vec![CombatFact::AllyComboExecuted {
                            source_slot: slot_idx as u8,
                        }],
                    );
                }

                if let Some((cin_start_el, cin_end_el)) =
                    self.world.clock.apply_cinematic_stop(mv.cinematic_stop_ms)
                {
                    self.ctx.shift_in_flight_chain_for_cinematic(
                        &mut self.world,
                        press_cb,
                        mv.cinematic_stop_ms,
                    );
                    if self.world.trace.enabled {
                        self.world.trace.cinematic_spans.push(CinematicSpan {
                            slot: squad[slot_idx].slot,
                            operator_name: squad[slot_idx].operator_name.clone(),
                            label: format!("{} 动画特写", mv.label),
                            start_elapsed_ms: cin_start_el,
                            end_elapsed_ms: cin_end_el,
                            frozen_combat_ms: press_cb,
                        });
                    }
                }

                let occupy_cb = mv.actor_occupy_combat_ms as u64;
                self.world.slots[slot_idx].actor_busy_until_ms = press_cb + occupy_cb;
                self.ctx.next_input_ready_elapsed_ms =
                    self.world.clock.elapsed_ms + (mv.input_lock_elapsed_ms as u64);

                let post_cin_el = self.world.clock.elapsed_ms;
                if self.world.trace.enabled {
                    self.world.trace.actor_spans.push(ActorActionSpan {
                        slot: squad[slot_idx].slot,
                        operator_name: squad[slot_idx].operator_name.clone(),
                        program_index: Some(prog_idx),
                        press_number: Some(self.button_press_count),
                        action: mv.action,
                        label: mv.label.to_string(),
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
                                pending_sp_convert_milli: if cidx == 0 {
                                    gross_minus_coupon
                                } else {
                                    0
                                },
                                drains_tail: true,
                            },
                        );
                    }
                }

                self.world.record_hud_keyframe(squad);
                self.ctx.ensure_controller_attacking(&mut self.world);

                if enable_trace {
                    let sp_after = (self.world.sp_milli as f64) / 1000.0;
                    let sp_cost_f = (mv.sp_cost_milli as f64) / 1000.0;
                    let sp_delta_note = if sp_cost_f > 0.0 {
                        format!("-{:.0}", sp_cost_f)
                    } else {
                        "0".to_string()
                    };
                    let elem = squad[slot_idx].panel.report.element;
                    cue_records.push(ExecutedCueRecord {
                        program_index: prog_idx,
                        press_number: Some(self.button_press_count),
                        executed: true,
                        resolved_slot: squad[slot_idx].slot,
                        operator_id: squad[slot_idx].operator_id.clone(),
                        operator_name: squad[slot_idx].operator_name.clone(),
                        action_label: mv.label.to_string(),
                        short_label: mv.short_label.to_string(),
                        form_id: mv.form_id.to_string(),
                        icon_kind: mv.icon_kind.to_string(),
                        cue_badge: mv.cue_hint.to_string(),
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
                        ergonomics_cost: mv.ergonomics_cost,
                    });
                }
                true
            }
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
                        if matches!(
                            ev.payload,
                            EventPayload::OperatorCue {
                                drains_tail: true,
                                ..
                            } | EventPayload::PlungeHit { .. }
                        ) {
                            needed_until = needed_until.max(ev.at_combat_ms);
                        }
                    }
                    for f in &self.world.active_fields {
                        if f.kind == FieldKind::PlungeWaterGraphic && f.expires_combat_ms > now {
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
            total_ergonomics_cost: self.total_ergonomics_cost,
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
