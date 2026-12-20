use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::combat::api::{
    ActorActionSpan, ChainStageSpan, CinematicSpan, CueConditionKind, HoldKind,
    InstructionActionKind, ProgramInstruction, ScenarioMode, SectionKind, TargetInput,
};
use crate::combat::engine::damage::{deal_hit_damage, settle_fixed_true_damage, upsert_buff};
use crate::combat::engine::reactions::{
    apply_arts_infliction, apply_phys_anomaly, consume_arts_anomalies, consume_arts_infliction,
    on_buff_applied_gear_hooks, on_combo_launch_weapon_proc, on_heal_proc_gear_hooks,
    on_skill_cast_start, on_skill_sp_recovered_gear_hooks, trigger_forced_arts_anomaly,
};
use crate::combat::engine::world::{
    DamagePoolInstance, MAX_SP_MILLI, OneShotSpRefundCoupon, SquadSlotStatic, WorldState,
};
use crate::combat::operators::{
    CombatFact, EffectEmitter, EnergySourceTag, HitOrder, HitSkillKind, InlineCues, LocalCueEnum,
    MoveDescriptor, MoveList, WorldEffect,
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
    },
    PlungeHit {
        slot: u8,
        program_index: Option<usize>,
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
        // Trim un-landed chain span in trace if cancelled mid-windup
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
            let has_fn = |k: &str| world.has_buff_key(k);
            let view = world.make_world_view(ctrl_slot, self.squad, &has_fn);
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

    fn has_pending_operator_cues(&self, now_cb: u64) -> bool {
        self.queue.iter().any(|ev| {
            ev.at_combat_ms <= now_cb + 2_200
                && matches!(
                    ev.payload,
                    EventPayload::OperatorCue { .. } | EventPayload::PlungeHit { .. }
                )
        })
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

        // Breadth-first fact broadcast (capped at 8 hops to guarantee termination)
        let mut hops = 0u8;
        while !pending_facts.is_empty() && hops < 8 {
            hops += 1;
            let batch: Vec<CombatFact> = std::mem::take(&mut pending_facts);
            for fact in &batch {
                for listener_idx in 0..self.squad.len() {
                    let mut listener_fx = Vec::new();
                    {
                        let has_fn = |k: &str| world.has_buff_key(k);
                        let view = world.make_world_view(listener_idx, self.squad, &has_fn);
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
                WorldEffect::ApplyArtsInfliction { elem, from_battle } => {
                    apply_arts_infliction(
                        world,
                        slot_idx,
                        self.squad,
                        elem,
                        from_battle,
                        pending_facts,
                    );
                }
                WorldEffect::ConsumeArtsInfliction {
                    filter,
                    emit_consume_fact,
                } => {
                    consume_arts_infliction(
                        world,
                        slot_idx,
                        self.squad,
                        filter,
                        0,
                        emit_consume_fact,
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
                        pending_facts,
                    );
                }
                WorldEffect::TriggerForcedArtsAnomaly {
                    kind,
                    dur_ms,
                    enh_rate,
                    extra_levels,
                    from_battle,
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
                            &crate::combat::operators::BuffRequest {
                                key,
                                label,
                                kind: crate::combat::operators::BuffKind::SelfArts,
                                elem_filter: crate::combat::operators::ElemFilter::All,
                                value,
                                dur_combat_ms,
                                triggers_changxi: false,
                                triggers_spell_vuln_wpn: false,
                                triggers_phys_vuln_wpn_from_battle: None,
                            },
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
                            // Truncate open trace buff span to exact settlement instant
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
                WorldEffect::SetTargetConductOmni { until_combat_ms } => {
                    world.target.conduct_omni_until_ms =
                        world.target.conduct_omni_until_ms.max(until_combat_ms);
                }
                WorldEffect::SetTargetYinleiCrushScale {
                    scale,
                    until_combat_ms,
                } => {
                    world.target.yinlei_crush_scale = scale.max(1.0);
                    world.target.yinlei_until_ms =
                        world.target.yinlei_until_ms.max(until_combat_ms);
                }
                WorldEffect::SetTargetOriginiumCrystal { active } => {
                    world.target.originium_crystal = active;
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
                WorldEffect::TriggerComboLaunchWeaponProc => {
                    on_combo_launch_weapon_proc(world, slot_idx, self.squad);
                }
                WorldEffect::ScheduleLocalCue {
                    delay_combat_ms,
                    cue,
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
                        // Broadcast FinalStrikeImpact & TargetStaggered facts
                        let mut pending = facts;
                        let mut hops = 0u8;
                        while !pending.is_empty() && hops < 8 {
                            hops += 1;
                            let batch = std::mem::take(&mut pending);
                            for f in &batch {
                                for lidx in 0..self.squad.len() {
                                    let mut lfx = Vec::new();
                                    {
                                        let has_fn = |k: &str| world.has_buff_key(k);
                                        let view = world.make_world_view(lidx, self.squad, &has_fn);
                                        let mut ls = world.slots[lidx].local_state.clone();
                                        let mut em = EffectEmitter::new(&mut lfx);
                                        self.squad[lidx].kit.on_fact(&mut ls, f, view, &mut em);
                                        world.slots[lidx].local_state = ls;
                                    }
                                    if !lfx.is_empty() {
                                        let mut dummy = 0i64;
                                        self.apply_effect_batch(
                                            world,
                                            lidx,
                                            HitSkillKind::Other,
                                            &mut dummy,
                                            lfx,
                                            &mut pending,
                                        );
                                    }
                                }
                            }
                        }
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
                } => {
                    let slot_idx = slot as usize;
                    let mut effects = Vec::new();
                    {
                        let has_fn = |k: &str| world.has_buff_key(k);
                        let view = world.make_world_view(slot_idx, self.squad, &has_fn);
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
                    }];
                    deal_hit_damage(world, slot_idx, self.squad, &hit, false, &mut facts);

                    let mut hops = 0u8;
                    while !facts.is_empty() && hops < 8 {
                        hops += 1;
                        let batch = std::mem::take(&mut facts);
                        for f in &batch {
                            for lidx in 0..self.squad.len() {
                                let mut lfx = Vec::new();
                                {
                                    let has_fn = |k: &str| world.has_buff_key(k);
                                    let view = world.make_world_view(lidx, self.squad, &has_fn);
                                    let mut ls = world.slots[lidx].local_state.clone();
                                    let mut em = EffectEmitter::new(&mut lfx);
                                    self.squad[lidx].kit.on_fact(&mut ls, f, view, &mut em);
                                    world.slots[lidx].local_state = ls;
                                }
                                if !lfx.is_empty() {
                                    let mut dummy = 0i64;
                                    self.apply_effect_batch(
                                        world,
                                        lidx,
                                        HitSkillKind::Other,
                                        &mut dummy,
                                        lfx,
                                        &mut facts,
                                    );
                                }
                            }
                        }
                    }
                    world.trace.active_program_index = prev_prog;
                    world.trace.active_press_slot = prev_slot;
                    world.record_hud_keyframe(self.squad);
                    self.ensure_controller_attacking(world);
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
        // Also wake up at actor_busy_until_ms, input lock, combo CD completion, or SP integer threshold
        if world.clock.elapsed_ms < self.next_input_ready_elapsed_ms {
            let need_elapsed = self.next_input_ready_elapsed_ms - world.clock.elapsed_ms;
            target_ms = target_ms.min(now + need_elapsed);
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
        // Wake up when natural SP reaches the next 25 SP / 50 SP / 100 SP boundary
        for sp_mark in [15_000, 25_000, 50_000, 100_000, 200_000, 300_000] {
            if world.sp_milli < sp_mark {
                let deficit = sp_mark - world.sp_milli;
                let ms_needed = (deficit + 7) / 8;
                target_ms = target_ms.min(now + (ms_needed as u64).max(1));
                break;
            }
        }
        // Step at most 50ms if nothing earlier is scheduled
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

fn find_matching_move(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    inst: &ProgramInstruction,
    list: &mut MoveList,
) -> Option<MoveDescriptor> {
    if inst.action == InstructionActionKind::Plunge {
        let is_ctrl = world.current_controller_slot() as usize == slot_idx;
        return Some(MoveDescriptor {
            action: InstructionActionKind::Plunge,
            form_id: "plunge",
            label: "下落攻击",
            short_label: "下落",
            icon_kind: "plunge",
            cue_hint: "水阵内跳劈",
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
            block_reason: if !is_ctrl {
                Some("下落攻击仅可由当前驻场主控干员施放")
            } else {
                None
            },
            cues: InlineCues::empty(),
        });
    }

    list.items.clear();
    let has_fn = |k: &str| world.has_buff_key(k);
    let view = world.make_world_view(slot_idx, squad, &has_fn);
    squad[slot_idx]
        .kit
        .describe_moves(&world.slots[slot_idx].local_state, view, list);

    let is_pure_support = squad[slot_idx].role == crate::combat::api::ResolvedRole::PureSupport;
    let guard_pure_support = |mut mv: MoveDescriptor| -> MoveDescriptor {
        if is_pure_support && mv.consumes_team_reaction_for_self && mv.block_reason.is_none() {
            mv.block_reason = Some("辅助定位下保留主C元素附着与异常状态");
        }
        mv
    };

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
            .find(|m| m.action == inst.action && matches_form(m.form_id))
            .map(guard_pure_support);
    }
    let norm_form = raw_form;

    if let Some(&m) = list.items.iter().find(|m| {
        m.action == inst.action
            && m.block_reason.is_none()
            && (norm_form.is_empty() || m.form_id == norm_form)
            && m.derived_policy_key.is_none()
    }) {
        return Some(guard_pure_support(m));
    }
    if let Some(&m) = list.items.iter().find(|m| {
        m.action == inst.action && m.block_reason.is_none() && m.derived_policy_key.is_none()
    }) {
        return Some(guard_pure_support(m));
    }
    list.items
        .iter()
        .copied()
        .find(|m| m.action == inst.action && (norm_form.is_empty() || m.form_id == norm_form))
        .or_else(|| list.items.iter().copied().find(|m| m.action == inst.action))
        .map(guard_pure_support)
}

fn check_cue_condition(
    world: &WorldState,
    ctx: &SchedulerCtx<'_>,
    inst: &ProgramInstruction,
    baseline_final_strikes: u32,
) -> Option<&'static str> {
    match inst.cue {
        CueConditionKind::OnReady => {
            if inst.form_id.as_deref() == Some("si_ink_close")
                && ctx.has_pending_operator_cues(world.clock.combat_ms)
            {
                Some("等待在途多段伤害全部命中后再收笔结算")
            } else {
                None
            }
        }
        CueConditionKind::Immediate | CueConditionKind::AfterP2Open => None,
        CueConditionKind::AfterFinalStrike => {
            let needed = inst.cue_value.max(1) as u32;
            if ctx.final_strikes_completed >= baseline_final_strikes + needed {
                None
            } else {
                Some("等待主控普攻重击拍点")
            }
        }
        CueConditionKind::AtInflictStacks => {
            let needed = inst.cue_value.clamp(1, 4);
            if world.target.inflict_stacks >= needed {
                None
            } else {
                Some("目标法术附着层数未达设定拍点")
            }
        }
        CueConditionKind::AtBreakStacks => {
            let needed = inst.cue_value.clamp(1, 4);
            if world.target.break_stacks >= needed {
                None
            } else {
                Some("目标破防层数未达设定拍点")
            }
        }
        CueConditionKind::InsideField => None,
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
    if world.target.originium_crystal {
        out.push("源石结晶".to_string());
    }
    if world.target.stagger_until_ms > now {
        out.push("失衡".to_string());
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
            crate::combat::operators::BuffKind::SelfAtk
            | crate::combat::operators::BuffKind::SelfCrit
            | crate::combat::operators::BuffKind::SelfCritDmg
            | crate::combat::operators::BuffKind::SelfDmg
            | crate::combat::operators::BuffKind::SelfBattleDmg
            | crate::combat::operators::BuffKind::SelfNormalAtk => {
                b.owner_slot == slot_u8 && b.elem_filter.matches(elem)
            }
            crate::combat::operators::BuffKind::TeamOthersAtk
            | crate::combat::operators::BuffKind::TeamOthersDmg
            | crate::combat::operators::BuffKind::TeamOthersDmgStack => {
                b.owner_slot != slot_u8 && b.elem_filter.matches(elem)
            }
            crate::combat::operators::BuffKind::TeamAtk
            | crate::combat::operators::BuffKind::TeamDmg
            | crate::combat::operators::BuffKind::TeamAmp
            | crate::combat::operators::BuffKind::EnemyVuln
            | crate::combat::operators::BuffKind::EnemyResShred => b.elem_filter.matches(elem),
            _ => false,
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

pub fn execute_program(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_combat_ms: Option<u64>,
    base_controller_slot: u8,
    program: &[ProgramInstruction],
    enable_trace: bool,
) -> SimulationResult {
    let mut world = WorldState::new(
        squad,
        target,
        scenario,
        base_controller_slot,
        enable_trace,
        program.len(),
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

    let mut cue_records = if enable_trace {
        Vec::with_capacity(program.len())
    } else {
        Vec::new()
    };
    let mut executed_mask = Vec::with_capacity(program.len());
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut press_counter = 0u32;
    let mut total_ergonomics_cost = 0u32;
    let mut any_blocked = false;

    for (prog_idx, inst) in program.iter().enumerate() {
        if inst.section == SectionKind::BurstPayoff {
            world.in_burst_section = true;
        }

        // Check horizon cutoff in Timed mode
        if let Some(h) = horizon_combat_ms
            && world.clock.combat_ms >= h
        {
            any_blocked = true;
            executed_mask.push(false);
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
                    press_elapsed_ms: world.clock.elapsed_ms,
                    release_elapsed_ms: world.clock.elapsed_ms,
                    press_combat_ms: world.clock.combat_ms,
                    release_combat_ms: world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before: (world.sp_milli as f64) / 1000.0,
                    sp_after: (world.sp_milli as f64) / 1000.0,
                    sp_cost: 0.0,
                    sp_delta_note: "0".to_string(),
                    ult_pct_after: snapshot_ult_pct(&world, squad),
                    enemy_badges: snapshot_enemy_badges(&world),
                    covered_buffs: Vec::new(),
                    blocked_reason: Some("超出设定的限时挑战窗口，动作未能施放".to_string()),
                    ergonomics_cost: 0,
                });
            }
            continue;
        }

        // Resolve slot index (prefer matching canonical operator_id / alias, fallback to formation slot `inst.slot`)
        let slot_idx = squad
            .iter()
            .position(|s| inst.matches_operator(&s.operator_id, &s.operator_name))
            .or_else(|| squad.iter().position(|s| s.slot == inst.slot));

        let Some(slot_idx) = slot_idx else {
            any_blocked = true;
            executed_mask.push(false);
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
                    press_elapsed_ms: world.clock.elapsed_ms,
                    release_elapsed_ms: world.clock.elapsed_ms,
                    press_combat_ms: world.clock.combat_ms,
                    release_combat_ms: world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before: (world.sp_milli as f64) / 1000.0,
                    sp_after: (world.sp_milli as f64) / 1000.0,
                    sp_cost: 0.0,
                    sp_delta_note: "0".to_string(),
                    ult_pct_after: snapshot_ult_pct(&world, squad),
                    enemy_badges: snapshot_enemy_badges(&world),
                    covered_buffs: Vec::new(),
                    blocked_reason: Some(format!("干员 {missing_label} 不在当前编队中")),
                    ergonomics_cost: 0,
                });
            }
            continue;
        };

        // Semantic Hold Node (intentional player pause while controller keeps normal-attacking)
        if inst.action == InstructionActionKind::Hold {
            let start_el = world.clock.elapsed_ms;
            let start_cb = world.clock.combat_ms;
            let sp_before = (world.sp_milli as f64) / 1000.0;
            let hk = inst.hold_kind.unwrap_or(HoldKind::CustomDuration);
            let base_pools = ctx.pools_settled_completed;

            let (label, max_wait) = match hk {
                HoldKind::MaxStacks => ("憋满4层状态", 12_000u64),
                HoldKind::PoolSettle => ("等待真伤池结算", 21_000u64),
                HoldKind::CustomDuration => {
                    let dur = inst.hold_ms.unwrap_or(1000).clamp(100, 15_000) as u64;
                    ("主控持续平A", dur)
                }
            };
            let cap_ms = horizon_combat_ms
                .map(|h| h.min(start_cb + max_wait))
                .unwrap_or(start_cb + max_wait);

            while world.clock.combat_ms < cap_ms {
                let done = match hk {
                    HoldKind::MaxStacks => {
                        world.target.inflict_stacks >= 4 || world.target.break_stacks >= 4
                    }
                    HoldKind::PoolSettle => {
                        ctx.pools_settled_completed > base_pools
                            || world
                                .target
                                .damage_pools
                                .iter()
                                .all(|p| p.expires_combat_ms <= world.clock.combat_ms)
                    }
                    HoldKind::CustomDuration => false,
                };
                if done {
                    break;
                }
                if !ctx.step_forward_until_next_tick(&mut world, cap_ms) {
                    break;
                }
            }
            executed_mask.push(true);
            if enable_trace {
                let sp_after = (world.sp_milli as f64) / 1000.0;
                cue_records.push(ExecutedCueRecord {
                    program_index: prog_idx,
                    press_number: None,
                    executed: true,
                    resolved_slot: squad[slot_idx].slot,
                    operator_id: squad[slot_idx].operator_id.clone(),
                    operator_name: squad[slot_idx].operator_name.clone(),
                    action_label: label.to_string(),
                    short_label: label.to_string(),
                    form_id: "hold".to_string(),
                    icon_kind: "hold".to_string(),
                    cue_badge: format!(
                        "{:.1}s",
                        (world.clock.combat_ms - start_cb) as f64 / 1000.0
                    ),
                    is_off_field: false,
                    press_elapsed_ms: start_el,
                    release_elapsed_ms: world.clock.elapsed_ms,
                    press_combat_ms: start_cb,
                    release_combat_ms: world.clock.combat_ms,
                    cinematic_ms: 0,
                    sp_before,
                    sp_after,
                    sp_cost: 0.0,
                    sp_delta_note: format!("{:+.0}", sp_after - sp_before),
                    ult_pct_after: snapshot_ult_pct(&world, squad),
                    enemy_badges: snapshot_enemy_badges(&world),
                    covered_buffs: Vec::new(),
                    blocked_reason: None,
                    ergonomics_cost: 0,
                });
            }
            continue;
        }

        // Real player button press: advance until earliest legal cue alignment (or detect block!)
        let baseline_fs = ctx.final_strikes_completed;
        let wait_started_cb = world.clock.combat_ms;
        // Max wait budget: Battle skills can wait for SP regen (~13s); Ult/Combo without pending triggers fail fast if impossible!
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
        let is_explicit_derived_battle = inst.action == InstructionActionKind::Battle
            && inst
                .form_id
                .as_deref()
                .is_some_and(|f| !f.trim().is_empty() && f.trim() != "battle");
        loop {
            ctx.fire_due_events_at_now(&mut world);
            ctx.ensure_controller_attacking(&mut world);

            let now_cb = world.clock.combat_ms;
            let now_el = world.clock.elapsed_ms;
            let input_ready = now_el >= ctx.next_input_ready_elapsed_ms;
            let actor_ready = now_cb >= world.slots[slot_idx].actor_busy_until_ms;

            let mv_opt = find_matching_move(&world, squad, slot_idx, inst, &mut move_scratch);
            if let Some(ref mv) = mv_opt {
                last_seen_label = Some(mv.label);
            }
            let cue_err = check_cue_condition(&world, &ctx, inst, baseline_fs);

            if input_ready && actor_ready {
                if let Some(mv) = mv_opt
                    && mv.block_reason.is_none()
                    && cue_err.is_none()
                {
                    chosen_move = Ok(mv);
                    break;
                }
                let mk_err = |fallback: &'static str| -> Option<String> {
                    if enable_trace {
                        Some(
                            mv_opt
                                .and_then(|m| m.block_reason.map(String::from))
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
                // Fast impossibility check for missing explicit derived battle state (unless merely waiting on SP or toggle CD!)
                if is_explicit_derived_battle && !ctx.has_pending_operator_cues(now_cb) {
                    let waiting_sp_or_cd = mv_opt
                        .as_ref()
                        .and_then(|m| m.block_reason)
                        .is_some_and(|r| r.contains("技力") || r.contains("冷却"));
                    if !waiting_sp_or_cd {
                        chosen_move = Err(mk_err("前置条件未满足，该派生动作未解锁"));
                        break;
                    }
                }
                // Fast impossibility check: if waiting for Combo prompt or UltimateP2 or Pickup,
                // and NO imminent in-flight operator cues remain, fail fast if normal attacks cannot unlock it!
                if matches!(
                    inst.action,
                    InstructionActionKind::Combo
                        | InstructionActionKind::UltimateP2
                        | InstructionActionKind::Pickup
                ) && !ctx.has_pending_operator_cues(now_cb)
                {
                    let block_str = mv_opt.as_ref().and_then(|m| m.block_reason);
                    let waiting_multi_fs =
                        block_str.is_some_and(|r| r.contains("2次") || r.contains("耗尽晶球"));
                    let can_unlock_via_fs = cue_err.is_some()
                        || (inst.action == InstructionActionKind::Combo
                            && block_str.is_some_and(|r| {
                                r.contains("重击") || r.contains("终结一击") || r.contains("灼热")
                            }));
                    let fast_cap_ms = if waiting_multi_fs {
                        8_200
                    } else if can_unlock_via_fs {
                        4_000
                    } else if inst.action == InstructionActionKind::UltimateP2 {
                        800
                    } else {
                        250
                    };
                    if now_cb >= wait_started_cb + fast_cap_ms {
                        let can_just_wait_cd = mv_opt.as_ref().is_some_and(|_| {
                            world.combo_cd_remain_ms(slot_idx) > 0
                                && world.active_prompt_for_slot(slot_idx as u8).is_some()
                        });
                        if !can_just_wait_cd {
                            chosen_move = Err(mk_err("前置条件未满足，该派生动作未解锁"));
                            break;
                        }
                    }
                }
                // Similarly if Ultimate is waiting for energy, natural time alone generates 0 Ult energy once pending cues finish!
                if inst.action == InstructionActionKind::Ultimate
                    && !ctx.has_pending_operator_cues(now_cb)
                    && world.slots[slot_idx].energy_milli < world.slots[slot_idx].ult_cost_milli
                {
                    chosen_move = Err(if enable_trace {
                        let deficit = (world.slots[slot_idx].ult_cost_milli
                            - world.slots[slot_idx].energy_milli)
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

            if now_cb >= deadline_cb || !ctx.step_forward_until_next_tick(&mut world, deadline_cb) {
                chosen_move = Err(if enable_trace {
                    Some(
                        mv_opt
                            .and_then(|m| m.block_reason.map(String::from))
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
                any_blocked = true;
                executed_mask.push(false);
                press_counter += 1;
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
                        press_number: Some(press_counter),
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
                        is_off_field: world.current_controller_slot() as usize != slot_idx,
                        press_elapsed_ms: world.clock.elapsed_ms,
                        release_elapsed_ms: world.clock.elapsed_ms,
                        press_combat_ms: world.clock.combat_ms,
                        release_combat_ms: world.clock.combat_ms,
                        cinematic_ms: 0,
                        sp_before: (world.sp_milli as f64) / 1000.0,
                        sp_after: (world.sp_milli as f64) / 1000.0,
                        sp_cost: 0.0,
                        sp_delta_note: "受阻".to_string(),
                        ult_pct_after: snapshot_ult_pct(&world, squad),
                        enemy_badges: snapshot_enemy_badges(&world),
                        covered_buffs: Vec::new(),
                        blocked_reason: reason_opt,
                        ergonomics_cost: 0,
                    });
                }
            }
            Ok(mv) => {
                executed_mask.push(true);
                press_counter += 1;
                total_ergonomics_cost += mv.ergonomics_cost as u32;
                let press_el = world.clock.elapsed_ms;
                let press_cb = world.clock.combat_ms;
                let sp_before = (world.sp_milli as f64) / 1000.0;
                let is_ctrl = world.current_controller_slot() as usize == slot_idx;
                let is_off_field = !is_ctrl && mv.can_off_field;

                // If cast by controller, manage bottom-lane normal attack chain
                if is_ctrl {
                    ctx.cancel_controller_swing(&mut world, !mv.preserves_controller_chain);
                }

                // Deduct SP & check one-shot ally SP refund coupons
                let mut gross_minus_coupon = mv.sp_cost_milli.max(0);
                if gross_minus_coupon > 0 {
                    world.sp_milli = (world.sp_milli - gross_minus_coupon).max(0);
                    world.sp_consumed_total_milli += gross_minus_coupon;

                    let my_elem = squad[slot_idx].panel.report.element;
                    if let Some(cpos) = world.sp_coupons.iter().position(|c| {
                        c.owner_slot != slot_idx as u8
                            && c.expires_combat_ms > press_cb
                            && (c.elem_mask & (1u8 << my_elem.idx())) != 0
                            && gross_minus_coupon >= c.min_cost_milli
                    }) {
                        let coupon = world.sp_coupons.remove(cpos);
                        let refund = coupon.refund_milli.min(gross_minus_coupon);
                        gross_minus_coupon -= refund;
                        world.sp_consumed_total_milli -= refund;
                        world.sp_milli = (world.sp_milli + refund).min(MAX_SP_MILLI);
                    }
                }

                // Spend Ult energy / start Ult CD / consume Combo prompt / start Combo CD
                if mv.spends_ult_energy {
                    world.spend_ult_energy(slot_idx);
                }
                if let Some(ucd) = mv.starts_ult_cd_ms {
                    world.slots[slot_idx].ult_cd_until_ms = press_cb + ucd;
                }
                if mv.consumes_combo_prompt {
                    let _ = world.consume_one_prompt_for_slot(slot_idx as u8);
                }
                if let Some(base_ccd) = mv.starts_combo_cd_ms {
                    let cdr = squad[slot_idx].panel.report.combo_cd_reduction;
                    let eff_ms = ((base_ccd as f64) * (1.0 - cdr).max(0.1)).round();
                    world.slots[slot_idx].combo_cd_work_remain_x100 =
                        (eff_ms * 100.0).round() as u64;
                }

                // Cast counts & weapon/suit on-cast start
                let cast_kind = match mv.action {
                    InstructionActionKind::Battle => {
                        world.slots[slot_idx].stats.battle_casts += 1;
                        HitSkillKind::Battle
                    }
                    InstructionActionKind::Combo => {
                        world.slots[slot_idx].stats.combo_casts += 1;
                        HitSkillKind::Combo
                    }
                    InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2 => {
                        if mv.action == InstructionActionKind::Ultimate {
                            world.slots[slot_idx].stats.ult_casts += 1;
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
                    let prev_prog = world.trace.active_program_index;
                    let prev_slot = world.trace.active_press_slot;
                    world.trace.active_program_index = Some(prog_idx);
                    world.trace.active_press_slot = Some(slot_idx as u8);
                    on_skill_cast_start(&mut world, slot_idx, squad, cast_kind);
                    world.trace.active_program_index = prev_prog;
                    world.trace.active_press_slot = prev_slot;
                }

                // Broadcast AllyComboExecuted fact on combo cast!
                if mv.action == InstructionActionKind::Combo {
                    ctx.process_effects_and_facts(
                        &mut world,
                        slot_idx,
                        Some(prog_idx),
                        HitSkillKind::Combo,
                        0,
                        Vec::new(),
                    );
                    let fact = CombatFact::AllyComboExecuted {
                        source_slot: slot_idx as u8,
                    };
                    let mut pending = vec![fact];
                    let mut hops = 0u8;
                    while !pending.is_empty() && hops < 6 {
                        hops += 1;
                        let batch = std::mem::take(&mut pending);
                        for f in &batch {
                            for lidx in 0..squad.len() {
                                let mut lfx = Vec::new();
                                {
                                    let has_fn = |k: &str| world.has_buff_key(k);
                                    let view = world.make_world_view(lidx, squad, &has_fn);
                                    let mut ls = world.slots[lidx].local_state.clone();
                                    let mut em = EffectEmitter::new(&mut lfx);
                                    squad[lidx].kit.on_fact(&mut ls, f, view, &mut em);
                                    world.slots[lidx].local_state = ls;
                                }
                                if !lfx.is_empty() {
                                    let mut dummy = 0i64;
                                    ctx.apply_effect_batch(
                                        &mut world,
                                        lidx,
                                        HitSkillKind::Other,
                                        &mut dummy,
                                        lfx,
                                        &mut pending,
                                    );
                                }
                            }
                        }
                    }
                }

                // Apply Ultimate cinematic time-stop (advances elapsed_ms while combat_ms is frozen!)
                if let Some((cin_start_el, cin_end_el)) =
                    world.clock.apply_cinematic_stop(mv.cinematic_stop_ms)
                {
                    ctx.shift_in_flight_chain_for_cinematic(
                        &mut world,
                        press_cb,
                        mv.cinematic_stop_ms,
                    );
                    if world.trace.enabled {
                        world.trace.cinematic_spans.push(CinematicSpan {
                            slot: squad[slot_idx].slot,
                            operator_name: squad[slot_idx].operator_name.clone(),
                            label: format!("{} 动画特写", mv.label),
                            start_elapsed_ms: cin_start_el,
                            end_elapsed_ms: cin_end_el,
                            frozen_combat_ms: press_cb,
                        });
                    }
                }

                // Actor channel occupation & global input spacing
                let occupy_cb = mv.actor_occupy_combat_ms as u64;
                world.slots[slot_idx].actor_busy_until_ms = press_cb + occupy_cb;
                ctx.next_input_ready_elapsed_ms =
                    world.clock.elapsed_ms + (mv.input_lock_elapsed_ms as u64);

                let post_cin_el = world.clock.elapsed_ms;
                if world.trace.enabled {
                    world.trace.actor_spans.push(ActorActionSpan {
                        slot: squad[slot_idx].slot,
                        operator_name: squad[slot_idx].operator_name.clone(),
                        program_index: Some(prog_idx),
                        press_number: Some(press_counter),
                        action: mv.action,
                        label: mv.label.to_string(),
                        is_off_field,
                        start_elapsed_ms: press_el,
                        end_elapsed_ms: post_cin_el + occupy_cb,
                        start_combat_ms: press_cb,
                        end_combat_ms: press_cb + occupy_cb,
                    });
                }

                // Schedule action hit cues on combat clock (offsets are post-cutscene combat ms!)
                if mv.action == InstructionActionKind::Plunge {
                    ctx.push_event(
                        press_cb + 360,
                        10,
                        EventPayload::PlungeHit {
                            slot: slot_idx as u8,
                            program_index: Some(prog_idx),
                        },
                    );
                } else {
                    for (cidx, (off_ms, cue)) in mv.cues.iter().enumerate() {
                        ctx.push_event(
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
                            },
                        );
                    }
                }

                world.record_hud_keyframe(squad);
                ctx.ensure_controller_attacking(&mut world);

                if enable_trace {
                    let sp_after = (world.sp_milli as f64) / 1000.0;
                    let sp_cost_f = (mv.sp_cost_milli as f64) / 1000.0;
                    let sp_delta_note = if sp_cost_f > 0.0 {
                        format!("-{:.0}", sp_cost_f)
                    } else {
                        "0".to_string()
                    };
                    let elem = squad[slot_idx].panel.report.element;
                    cue_records.push(ExecutedCueRecord {
                        program_index: prog_idx,
                        press_number: Some(press_counter),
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
                        ult_pct_after: snapshot_ult_pct(&world, squad),
                        enemy_badges: snapshot_enemy_badges(&world),
                        covered_buffs: snapshot_covered_buffs(&world, slot_idx as u8, elem),
                        blocked_reason: None,
                        ergonomics_cost: mv.ergonomics_cost,
                    });
                }
            }
        }
    }

    // Drain tail:
    // - In Timed mode, run controller normal attacks + pending cues all the way to `horizon_combat_ms`!
    // - In Sustained / HotBurst mode, finish all active actor action spans & immediate scheduled hit cues,
    //   and settle any active DamageRecordingPool at cycle completion if still open!
    match horizon_combat_ms {
        Some(h) => {
            while world.clock.combat_ms < h {
                if !ctx.step_forward_until_next_tick(&mut world, h) {
                    break;
                }
            }
        }
        None => {
            let mut tail_end = world.clock.combat_ms;
            for sw in &world.slots {
                tail_end = tail_end.max(sw.actor_busy_until_ms);
            }
            for ev in &ctx.queue {
                if let EventPayload::OperatorCue { .. } | EventPayload::PlungeHit { .. } =
                    ev.payload
                {
                    // Drain immediate skill hit cues (within ~7.2s, covering 汤汤 wave & 伊冯 冷冻射手 finisher)!
                    if ev.at_combat_ms <= world.clock.combat_ms + 7_200 {
                        tail_end = tail_end.max(ev.at_combat_ms);
                    }
                }
            }
            // If an open DamageRecordingPool (e.g. 祀 20s 笔意) was NOT manually settled early via 收笔,
            // account for natural settlement wait latency before crediting off-cycle pool detonation.
            for pool in &world.target.damage_pools {
                if pool.accumulated > 0.0 && pool.expires_combat_ms > world.clock.combat_ms {
                    let natural_wait = (pool.expires_combat_ms - world.clock.combat_ms).min(1_800);
                    tail_end = tail_end.max(world.clock.combat_ms + natural_wait);
                }
            }
            while world.clock.combat_ms < tail_end {
                if !ctx.step_forward_until_next_tick(&mut world, tail_end) {
                    break;
                }
            }
            ctx.fire_due_events_at_now(&mut world);

            // Settle any remaining open DamageRecordingPool at end of burst rotation (e.g. 20s 笔意 natural expiry without inflating cycle time if closed, OR advance to expiry? Wait: in game if player does NOT close 笔意 with 收笔, 笔意 settles when its 20s expires — if burst ended before 20s, does the pool still detonate off-cycle or at cycle end? In sustained loop, next round's 河山共影 overwrites & settles it; in single cycle evaluation, settling accumulated pool damage at cycle completion without truncating ongoing attacks accurately credits the recorded true damage!)
            let remaining_pools: Vec<DamagePoolInstance> =
                std::mem::take(&mut world.target.damage_pools);
            for pool in remaining_pools {
                if world.trace.enabled {
                    let owner_fslot = squad
                        .get(pool.owner_slot as usize)
                        .map(|s| s.slot)
                        .unwrap_or(pool.owner_slot);
                    if let Some(sp) = world.trace.buff_spans.iter_mut().rev().find(|b| {
                        b.category == "pool"
                            && b.owner_slot == Some(owner_fslot)
                            && b.start_combat_ms == pool.opened_combat_ms
                    }) {
                        sp.end_combat_ms = world.clock.combat_ms;
                        sp.end_elapsed_ms = world.clock.elapsed_ms;
                    }
                }
                if pool.accumulated > 0.0 {
                    let mut facts = Vec::new();
                    let prev_prog = world.trace.active_program_index;
                    let prev_slot = world.trace.active_press_slot;
                    if let Some(last_idx) = program.len().checked_sub(1) {
                        world.trace.active_program_index = Some(last_idx);
                        world.trace.active_press_slot = Some(pool.owner_slot);
                    }
                    settle_fixed_true_damage(
                        &mut world,
                        pool.owner_slot as usize,
                        squad,
                        pool.accumulated,
                        5.0,
                        "真伤池周期结算",
                        &mut facts,
                    );
                    world.trace.active_program_index = prev_prog;
                    world.trace.active_press_slot = prev_slot;
                }
            }
        }
    }

    world.record_hud_keyframe(squad);

    SimulationResult {
        world,
        cue_records,
        executed_mask,
        total_ergonomics_cost,
        button_press_count: press_counter,
        any_blocked,
    }
}
