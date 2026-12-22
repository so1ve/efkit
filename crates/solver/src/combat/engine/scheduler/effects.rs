use crate::combat::api::{BuffCoverageSpan, BuffScope};
use crate::combat::engine::damage::{
    FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage, upsert_buff,
};
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::reactions::{
    ApplyInflictionArgs, ConsumeAnomaliesArgs, ConsumeInflictionArgs, ForcedArtsAnomalyArgs,
    PhysAnomalyArgs, apply_arts_infliction, apply_phys_anomaly, consume_arts_anomalies,
    consume_arts_infliction, on_buff_applied_gear_hooks, on_heal_proc_gear_hooks,
    on_skill_sp_recovered_gear_hooks, on_status_effect_gear_hooks, trigger_forced_arts_anomaly,
};
use crate::combat::engine::world::{
    ActiveFieldInstance, DamagePoolInstance, MAX_SP_MILLI, OneShotSpRefundCoupon, WorldState,
};
use crate::combat::operators::{
    CombatFact, EffectEmitter, EnergySourceTag, HitSkillKind, PhysAnomalyKind, TargetAttachment,
    TargetScope, WorldEffect,
};

use super::stepper::{EventPayload, SchedulerCtx};

pub(super) struct CueEffectBatch {
    pub(super) origin_slot: usize,
    pub(super) program_index: Option<usize>,
    pub(super) cast_kind: HitSkillKind,
    pub(super) pending_sp_convert_milli: i64,
    pub(super) effects: Vec<WorldEffect>,
}

#[derive(Clone, Copy)]
struct EffectOrigin {
    slot_idx: usize,
    cast_kind: HitSkillKind,
}

impl<'a> SchedulerCtx<'a> {
    pub(super) fn broadcast_facts(
        &mut self,
        world: &mut WorldState,
        mut pending_facts: Vec<CombatFact>,
        observers: &mut SimObservers<'_>,
    ) {
        let mut hops = 0u8;
        while !pending_facts.is_empty() && hops < 8 {
            hops += 1;
            let batch: Vec<CombatFact> = std::mem::take(&mut pending_facts);
            for fact in &batch {
                for listener_idx in 0..self.squad.len() {
                    let mut listener_fx = Vec::new();
                    {
                        let view = world.make_world_view(listener_idx, self.squad);
                        let mut local_state =
                            world.active_slots()[listener_idx].local_state.clone();
                        let mut emitter = EffectEmitter::new(&mut listener_fx);
                        self.squad[listener_idx].kit.on_fact(
                            &mut local_state,
                            fact,
                            view,
                            &mut emitter,
                        );
                        world.active_slots_mut()[listener_idx].local_state = local_state;
                    }
                    if !listener_fx.is_empty() {
                        let mut dummy_sp = 0i64;
                        self.apply_effect_batch(
                            world,
                            EffectOrigin {
                                slot_idx: listener_idx,
                                cast_kind: HitSkillKind::Other,
                            },
                            &mut dummy_sp,
                            listener_fx,
                            &mut pending_facts,
                            observers,
                        );
                    }
                }
            }
        }
    }

    pub(super) fn process_effects_and_facts(
        &mut self,
        world: &mut WorldState,
        mut batch: CueEffectBatch,
        observers: &mut SimObservers<'_>,
    ) {
        let prev_trace_ctx =
            if let (Some(pidx), Some(trace)) = (batch.program_index, observers.trace_mut()) {
                let prev = (trace.active_program_index, trace.active_press_slot);
                trace.active_program_index = Some(pidx);
                trace.active_press_slot = Some(batch.origin_slot as u8);
                Some(prev)
            } else {
                None
            };

        let mut pending_facts: Vec<CombatFact> = Vec::new();
        self.apply_effect_batch(
            world,
            EffectOrigin {
                slot_idx: batch.origin_slot,
                cast_kind: batch.cast_kind,
            },
            &mut batch.pending_sp_convert_milli,
            batch.effects,
            &mut pending_facts,
            observers,
        );

        // Net SP team ultimate energy conversion (6.5 base energy per 100 net SP)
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
                            false,
                            EnergySourceTag::SpConvert,
                        );
                    }
                }
            }
        }

        if !pending_facts.is_empty() {
            self.broadcast_facts(world, pending_facts, observers);
        }

        if let (Some((prev_prog, prev_slot)), Some(trace)) = (prev_trace_ctx, observers.trace_mut())
        {
            trace.active_program_index = prev_prog;
            trace.active_press_slot = prev_slot;
        }
    }

    fn apply_effect_batch(
        &mut self,
        world: &mut WorldState,
        origin: EffectOrigin,
        pending_sp_convert_milli: &mut i64,
        effects: Vec<WorldEffect>,
        pending_facts: &mut Vec<CombatFact>,
        observers: &mut SimObservers<'_>,
    ) {
        let slot_idx = origin.slot_idx;
        let now = world.clock.combat_ms;
        let prev_cast_kind = world.active_slots()[slot_idx].active_cast_kind;
        if origin.cast_kind != HitSkillKind::Other {
            world.active_slots_mut()[slot_idx].active_cast_kind = Some(origin.cast_kind);
        }

        for fx in effects {
            match fx {
                WorldEffect::DealHit(hit) => {
                    deal_hit_damage(
                        world,
                        slot_idx,
                        self.squad,
                        &hit,
                        false,
                        pending_facts,
                        observers,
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
                        ApplyInflictionArgs {
                            elem,
                            from_battle,
                            scope,
                        },
                        pending_facts,
                        observers,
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
                        ConsumeInflictionArgs {
                            filter,
                            max_stacks: 0,
                            emit_consume_fact,
                            scope,
                        },
                        pending_facts,
                        observers.trace_mut(),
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
                        ConsumeInflictionArgs {
                            filter,
                            max_stacks,
                            emit_consume_fact,
                            scope: TargetScope::Single,
                        },
                        pending_facts,
                        observers.trace_mut(),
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
                        ForcedArtsAnomalyArgs {
                            kind,
                            dur_ms,
                            enh_rate,
                            extra_levels,
                            from_battle,
                            scope,
                        },
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::ConsumeArtsAnomalies {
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
                            burning,
                            conduct,
                            frozen,
                            corrupt,
                        },
                        pending_facts,
                        observers.trace_mut(),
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
                        PhysAnomalyArgs {
                            kind,
                            applied_cc,
                            from_battle,
                            crush_mult_scale,
                        },
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::AddBreakStacksDirectly { count } => {
                    if count > 0 {
                        world.target.break_stacks = (world.target.break_stacks + count).min(4);
                        pending_facts.push(CombatFact::PhysAnomalyApplied {
                            source_slot: slot_idx as u8,
                            kind: PhysAnomalyKind::Break,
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
                        on_skill_sp_recovered_gear_hooks(
                            world,
                            slot_idx,
                            self.squad,
                            observers.trace_mut(),
                        );
                    }
                }
                WorldEffect::GrantSelfEnergy {
                    amount_milli,
                    flat,
                    source,
                } => {
                    world.grant_energy(slot_idx, self.squad, amount_milli, flat, source);
                }
                WorldEffect::ApplyBuff(req) => {
                    upsert_buff(world, slot_idx as u8, &req, observers.trace_mut());
                    on_buff_applied_gear_hooks(
                        world,
                        slot_idx as u8,
                        self.squad,
                        &req,
                        observers.trace_mut(),
                    );
                }
                WorldEffect::ApplyStatusEffect { kind } => {
                    on_status_effect_gear_hooks(
                        world,
                        slot_idx as u8,
                        self.squad,
                        kind,
                        observers.trace_mut(),
                    );
                }

                WorldEffect::OpenDamageRecordingPool {
                    rate,
                    dur_combat_ms,
                    label,
                } => {
                    let exp = now + dur_combat_ms;
                    let owner_fslot = self.squad[slot_idx].slot;
                    if let Some(trace) = observers.trace_mut() {
                        for sp in &mut trace.buff_spans {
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
                        expires_combat_ms: exp,
                    });
                    if let Some(trace) = observers.trace_mut() {
                        trace.buff_spans.push(BuffCoverageSpan {
                            key: format!("pool_{owner_fslot}_{now}"),
                            label: label.to_string(),
                            category: "pool".to_string(),
                            scope: BuffScope::Enemy,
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
                        if let Some(trace) = observers.trace_mut()
                            && let Some(sp) = trace.buff_spans.iter_mut().rev().find(|b| {
                                b.category == "pool"
                                    && b.owner_slot == Some(owner_fslot)
                                    && b.start_combat_ms == pool.opened_combat_ms
                            })
                        {
                            sp.end_combat_ms = now;
                            sp.end_elapsed_ms = world.clock.elapsed_ms;
                        }
                        self.pools_settled_completed += 1;
                        settle_fixed_true_damage(
                            world,
                            slot_idx,
                            self.squad,
                            FixedTrueDamageOrder {
                                amount: pool.accumulated,
                                poise,
                                label,
                            },
                            pending_facts,
                            observers,
                        );
                    }
                }
                WorldEffect::OpenField {
                    key,
                    label,
                    visual_tag,
                    dur_combat_ms,
                    consume_on_plunge,
                } => {
                    let exp = now + dur_combat_ms;
                    let field_key_prefix = format!("field_{key}_");
                    if let Some(trace) = observers.trace_mut() {
                        for sp in &mut trace.buff_spans {
                            if sp.key.starts_with(&field_key_prefix) && sp.end_combat_ms > now {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                    }
                    world.active_fields.retain(|f| f.key != key);
                    world.active_fields.push(ActiveFieldInstance {
                        owner_slot: slot_idx as u8,
                        key,
                        label,
                        visual_tag,
                        consume_on_plunge,
                        opened_combat_ms: now,
                        expires_combat_ms: exp,
                    });
                    if let Some(trace) = observers.trace_mut() {
                        let owner_fslot = self.squad[slot_idx].slot;
                        trace.buff_spans.push(BuffCoverageSpan {
                            key: format!("{field_key_prefix}{now}"),
                            label: label.to_owned_string(),
                            category: "field".to_string(),
                            scope: BuffScope::Team,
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
                            key,
                            opened_combat_ms: now,
                        },
                    );
                }
                WorldEffect::CloseField { key } => {
                    if world.close_field(key)
                        && let Some(trace) = observers.trace_mut()
                    {
                        let field_key_prefix = format!("field_{key}_");
                        for sp in &mut trace.buff_spans {
                            if sp.key.starts_with(&field_key_prefix) && sp.end_combat_ms > now {
                                sp.end_combat_ms = now;
                                sp.end_elapsed_ms = world.clock.elapsed_ms;
                            }
                        }
                    }
                }
                WorldEffect::AttachToTarget {
                    key,
                    label,
                    visual_tag,
                    consume_on,
                    linked_buff,
                } => {
                    world.remove_target_attachment(key);
                    let linked_buff_key = linked_buff.as_ref().map(|b| b.key);
                    world.target.attachments.push(TargetAttachment {
                        key,
                        label,
                        visual_tag,
                        owner_slot: slot_idx as u8,
                        consume_on,
                        linked_buff_key,
                    });
                    if let Some(ref req) = linked_buff {
                        upsert_buff(world, slot_idx as u8, req, None);
                    }
                }
                WorldEffect::RemoveTargetAttachment { key } => {
                    world.remove_target_attachment(key);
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
                        && let Some(sw) = world.slot_mut(d_idx)
                    {
                        sw.combo_cd_work_remain_x100 = sw
                            .combo_cd_work_remain_x100
                            .saturating_sub(amount_ms.saturating_mul(100));
                    }
                }
                WorldEffect::ScaleSelfComboCdRemaining { keep_ratio } => {
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.combo_cd_work_remain_x100 = ((sw.combo_cd_work_remain_x100 as f64)
                        * keep_ratio.clamp(0.0, 1.0))
                    .round() as u64;
                }
                WorldEffect::SetSelfComboCdRate {
                    rate_x100,
                    until_combat_ms,
                } => {
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.combo_cd_rate_x100 = rate_x100.max(50);
                    sw.combo_cd_rate_until_ms = until_combat_ms;
                }
                WorldEffect::SetForcedController { until_combat_ms } => {
                    let prev_ctrl = world.current_controller_slot();
                    world.forced_controller = Some((slot_idx as u8, until_combat_ms));
                    if prev_ctrl != slot_idx as u8 {
                        self.cancel_controller_swing(true, observers.trace_mut());
                    }
                }
                WorldEffect::LockSelfEnergyGain { until_combat_ms } => {
                    world.active_slots_mut()[slot_idx].energy_lock_until_ms = until_combat_ms;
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
                    pending_facts.push(CombatFact::TargetControlApplied);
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
                        observers.trace_mut(),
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
                            program_index: observers.active_program_index(),
                            cast_kind: HitSkillKind::Other,
                            pending_sp_convert_milli: 0,
                            drains_tail,
                            named_timer: None,
                        },
                    );
                }
                WorldEffect::ScheduleNamedCue {
                    timer_slot,
                    delay_combat_ms,
                    cue,
                    drains_tail,
                } => {
                    let tslot = (timer_slot as usize).min(3);
                    let gen_id = self.named_timer_gen[slot_idx][tslot].wrapping_add(1);
                    self.named_timer_gen[slot_idx][tslot] = gen_id;
                    self.push_event(
                        now + delay_combat_ms,
                        10,
                        EventPayload::OperatorCue {
                            slot: slot_idx as u8,
                            cue,
                            program_index: observers.active_program_index(),
                            cast_kind: HitSkillKind::Other,
                            pending_sp_convert_milli: 0,
                            drains_tail,
                            named_timer: Some((tslot as u8, gen_id)),
                        },
                    );
                }
                WorldEffect::CancelNamedCue { timer_slot } => {
                    let tslot = (timer_slot as usize).min(3);
                    self.named_timer_gen[slot_idx][tslot] =
                        self.named_timer_gen[slot_idx][tslot].wrapping_add(1);
                }
            }
        }

        world.active_slots_mut()[slot_idx].active_cast_kind = prev_cast_kind;
    }
}
