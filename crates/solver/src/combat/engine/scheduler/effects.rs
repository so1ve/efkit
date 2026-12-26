use crate::combat::api::{
    BuffCategory, BuffCoverageSpan, BuffScope, BuffStatKind, ChainStageSpan, ControllerSpanKind,
    DamageWindowEnd, StanceWindowKind,
};
use crate::combat::engine::damage::{
    BuffOrigin, DamageKind, FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage,
    upsert_buff,
};
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::reactions::{
    ApplyInflictionArgs, ArtsAnomalyArgs, ConsumeAnomaliesArgs, ConsumeInflictionArgs,
    PhysAnomalyArgs, apply_arts_infliction, apply_break_stacks, apply_phys_anomaly,
    consume_arts_anomalies, consume_arts_infliction, on_buff_applied_gear_hooks,
    on_skill_sp_recovered_gear_hooks, on_status_effect_gear_hooks, trigger_forced_arts_anomaly,
    weapon_event,
};
use crate::combat::engine::world::{
    ActiveFieldInstance, CastContext, DamagePoolInstance, MAX_SP_MILLI, OneShotSpRefundCoupon,
    WorldState,
};
use crate::combat::operators::{
    BuffConsumeOn, BuffStackMode, BuffTarget, CombatFact, EffectEmitter, ElemFilter,
    EnergySourceTag, HitSkillKind, PhysAnomalyKind, ShieldTarget, TargetAttachment, TargetScope,
    WorldEffect,
};

use super::healing::Heal;
use super::stepper::{EventPayload, SchedulerCtx};
use crate::combat::equipment::hooks::{SupportEvent, WeaponEvent};
use crate::combat::equipment::weapons::CompiledWeaponPassive as Weapon;

impl CastContext {
    pub fn begin(world: &mut WorldState, slot: u8, kind: HitSkillKind, weapon: Weapon) -> Self {
        let now = world.clock.combat_ms;
        let weapon_stacks = weapon.take_cast_stacks(
            &mut world.active_slots_mut()[slot as usize].weapon_rt,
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

    fn apply(self, hit: &mut crate::combat::operators::HitOrder) {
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

pub(super) struct CueEffectBatch {
    pub(super) origin_slot: usize,
    pub(super) press_slot: Option<u8>,
    pub(super) program_index: Option<usize>,
    pub(super) cast: CastContext,
    pub(super) pending_sp_convert_milli: i64,
    pub(super) effects: crate::combat::operators::EffectList,
}

#[derive(Clone, Copy)]
struct EffectOrigin {
    slot_idx: usize,
    trigger_slot: Option<u8>,
    cast: CastContext,
}

// Reaction helpers append directly to the fact list. Only traced runs need
// the emitter of each fact for reporting the source of a combo prompt.
#[derive(Default)]
struct PendingFacts {
    facts: crate::combat::operators::FactList,
    sources: Vec<u8>,
}

impl<'a> SchedulerCtx<'a> {
    pub(super) fn broadcast_facts(
        &mut self,
        world: &mut WorldState,
        source: Option<u8>,
        facts: crate::combat::operators::FactList,
        observers: &mut SimObservers<'_>,
    ) {
        if !facts.is_empty() {
            world.next_combo_trigger_seq = world.next_combo_trigger_seq.wrapping_add(1).max(1);
        }
        self.dispatch_facts(
            world,
            PendingFacts {
                facts,
                sources: Vec::new(),
            },
            source,
            observers,
        );
    }

    fn dispatch_facts(
        &mut self,
        world: &mut WorldState,
        mut pending_facts: PendingFacts,
        source: Option<u8>,
        observers: &mut SimObservers<'_>,
    ) {
        let mut hops = 0u8;
        while !pending_facts.facts.is_empty() && hops < 8 {
            hops += 1;
            let batch = std::mem::take(&mut pending_facts);
            for (i, fact) in batch.facts.iter().enumerate() {
                let emitter = batch.sources.get(i).copied().or(source);
                if let CombatFact::LinkGained {
                    source_slot,
                    stacks,
                } = *fact
                    && let Some(trace) = observers.trace_mut()
                {
                    let clock = world.clock;
                    trace.close_buff_span("link", None, clock);
                    trace.buff_spans.push(BuffCoverageSpan {
                        key: format!("link_{}", clock.combat_ms),
                        buff_key: "link".to_owned(),
                        category: BuffCategory::Buff,
                        damage_window_end: None,
                        scope: BuffScope::Team,
                        stat: BuffStatKind::Link,
                        owner_slot: Some(world.formation_slot(source_slot)),
                        element: None,
                        elem_filter: ElemFilter::All,
                        target: BuffTarget::AllAllies,
                        value: f64::from(stacks),
                        start_elapsed_ms: clock.elapsed_ms,
                        end_elapsed_ms: clock.elapsed_ms
                            + (world.link_expiries[0] - clock.combat_ms),
                        start_combat_ms: clock.combat_ms,
                        end_combat_ms: world.link_expiries[0],
                    });
                }
                self.notify_listeners(world, emitter, fact, false, &mut pending_facts, observers);
            }
        }
    }

    fn notify_listeners(
        &mut self,
        world: &mut WorldState,
        source: Option<u8>,
        fact: &CombatFact,
        immediate: bool,
        pending_facts: &mut PendingFacts,
        observers: &mut SimObservers<'_>,
    ) {
        for listener_idx in 0..self.squad.len() {
            if self.squad[listener_idx].kit.reacts_immediately(fact) != immediate {
                continue;
            }
            let mut listener_fx = crate::combat::operators::EffectList::new();
            {
                let mut local_state =
                    std::mem::take(&mut world.active_slots_mut()[listener_idx].local_state);
                let view = world.make_world_view(listener_idx, self.squad);
                let mut emitter = EffectEmitter::new(&mut listener_fx);
                self.squad[listener_idx]
                    .kit
                    .on_fact(&mut local_state, fact, view, &mut emitter);
                world.active_slots_mut()[listener_idx].local_state = local_state;
            }
            if !listener_fx.is_empty() {
                let field = match *fact {
                    CombatFact::FieldExpired { key, .. }
                    | CombatFact::PlungeImpact {
                        consumed_field_key: Some(key),
                    } => world
                        .active_fields
                        .iter()
                        .find(|f| f.key == key && f.owner_slot as usize == listener_idx),
                    _ => None,
                };
                self.apply_effect_batch(
                    world,
                    EffectOrigin {
                        slot_idx: listener_idx,
                        trigger_slot: match *fact {
                            CombatFact::Healed { source_slot, .. } => Some(source_slot),
                            CombatFact::AttackEvaded { slot } => Some(slot),
                            _ => source,
                        },
                        cast: CastContext {
                            kind: field.map_or(HitSkillKind::Other, |f| f.cast_kind),
                            link_stacks: field.map_or(0, |f| f.link_stacks),
                            bonus: field.and_then(|f| f.cast_bonus),
                            weapon_stacks: field.map_or(0, |f| f.weapon_stacks),
                        },
                    },
                    listener_fx,
                    pending_facts,
                    observers,
                );
            }
        }
    }

    pub(super) fn process_effects_and_facts(
        &mut self,
        world: &mut WorldState,
        batch: CueEffectBatch,
        observers: &mut SimObservers<'_>,
    ) {
        world.next_combo_trigger_seq = world.next_combo_trigger_seq.wrapping_add(1).max(1);
        let prev_trace_ctx =
            if let (Some(pidx), Some(trace)) = (batch.program_index, observers.trace_mut()) {
                let prev = (trace.active_program_index, trace.active_press_slot);
                trace.active_program_index = Some(pidx);
                trace.active_press_slot = batch.press_slot.or(Some(batch.origin_slot as u8));
                Some(prev)
            } else {
                None
            };

        let mut pending_facts = PendingFacts::default();
        self.apply_effect_batch(
            world,
            EffectOrigin {
                slot_idx: batch.origin_slot,
                trigger_slot: Some(batch.origin_slot as u8),
                cast: batch.cast,
            },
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
                            EnergySourceTag::SpConvert,
                        );
                    }
                }
            }
        }

        if !pending_facts.facts.is_empty() {
            self.dispatch_facts(world, pending_facts, None, observers);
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
        effects: impl IntoIterator<Item = WorldEffect>,
        queue: &mut PendingFacts,
        observers: &mut SimObservers<'_>,
    ) {
        let slot_idx = origin.slot_idx;
        let now = world.clock.combat_ms;
        let prev_cast_kind = world.active_slots()[slot_idx].active_cast_kind;
        let mut saw_ult_hit = origin.cast.kind == HitSkillKind::Ultimate;
        world.active_slots_mut()[slot_idx].active_cast_kind =
            (origin.cast.kind != HitSkillKind::Other).then_some(origin.cast.kind);

        for fx in effects {
            let pending_facts = &mut queue.facts;
            let first = pending_facts.len();
            match fx {
                WorldEffect::SetGuard { until_ms } => self.guard_until_ms[slot_idx] = until_ms,
                WorldEffect::DealPhysicalReaction { kind, hit } => {
                    crate::combat::engine::reactions::deal_physical_reaction(
                        world,
                        slot_idx,
                        self.squad,
                        kind,
                        hit,
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::DealHit(mut hit) => {
                    if hit.kind == HitSkillKind::Ultimate {
                        saw_ult_hit = true;
                    }
                    origin.cast.apply(&mut hit);
                    let hit_landed = if hit.scope == TargetScope::SecondaryOnly {
                        if (hit.mult > 0.0 || hit.flat_damage > 0.0)
                            && world.target.target_count > 1
                        {
                            if self.squad[slot_idx].panel.weapon_passive.listens_to_hit() {
                                let cold = world.target.secondaries().iter().any(|s| {
                                    s.active_inflict_elem() == Some(crate::combat::api::Elem::Cryst)
                                });
                                weapon_event(
                                    world,
                                    slot_idx,
                                    self.squad,
                                    WeaponEvent::Hit {
                                        kind: hit.kind,
                                        final_strike: hit.is_final_strike,
                                        controller: world.current_controller_slot()
                                            == slot_idx as u8,
                                        cold,
                                    },
                                    observers.trace_mut(),
                                );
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
                            pending_facts,
                            observers,
                        );
                        if let Some((stage_index, total_stages, dur_ms)) = hit.aerial_chain_stage {
                            if hit.is_final_strike
                                && damage > 0.0
                                && world.current_controller_slot() == slot_idx as u8
                            {
                                world.active_slots_mut()[slot_idx].stats.attack_chains += 1;
                            }
                            if let Some(trace) = observers.trace_mut() {
                                let fslot = self.squad[slot_idx].slot;
                                let is_dup = trace.controller_chains.last().is_some_and(|prev| {
                                    prev.is_aerial
                                        && prev.slot == fslot
                                        && prev.hit_combat_ms == now
                                        && prev.stage_index == stage_index
                                });
                                if !is_dup {
                                    let dur_u64 = u64::from(dur_ms.max(80));
                                    let start_el =
                                        world.clock.elapsed_ms.saturating_sub(dur_u64 / 2);
                                    trace.chain_source_program.push(trace.active_program_index);
                                    trace.controller_chains.push(ChainStageSpan {
                                        slot: fslot,
                                        operator_id: self.squad[slot_idx].operator_id.to_string(),
                                        stage_index,
                                        total_stages,
                                        is_final_strike: hit.is_final_strike && damage > 0.0,
                                        is_enhanced_form: false,
                                        is_finisher: false,
                                        is_aerial: true,
                                        start_elapsed_ms: start_el,
                                        end_elapsed_ms: start_el + dur_u64,
                                        hit_elapsed_ms: world.clock.elapsed_ms,
                                        hit_combat_ms: now,
                                        damage,
                                    });
                                }
                            }
                        }
                        if world.target.conditions.allow_target_kill
                            && hit.finishes_ultimate
                            && damage > 0.0
                        {
                            pending_facts.push(CombatFact::TargetDefeated);
                        }
                        if hit.is_final_strike
                            && damage > 0.0
                            && world.current_controller_slot() == slot_idx as u8
                        {
                            self.final_strikes_completed += 1;
                        }
                        damage > 0.0
                    };
                    if origin.cast.kind == HitSkillKind::Combo
                        && hit.kind == HitSkillKind::Combo
                        && hit_landed
                        && std::mem::take(&mut world.active_slots_mut()[slot_idx].combo_hit_pending)
                    {
                        pending_facts.push(CombatFact::AllyComboExecuted {
                            source_slot: slot_idx as u8,
                        });
                    }
                }
                WorldEffect::ApplyArtsInfliction {
                    reaction_override,
                    elem,
                    from_battle,
                    scope,
                } => {
                    if let Some(trace) = observers.trace_mut() {
                        let bidx = if saw_ult_hit {
                            trace.last_ult_program_index_by_slot[slot_idx]
                                .or(trace.active_program_index)
                        } else {
                            trace.active_program_index
                        };
                        if let Some(pidx) = bidx
                            && let Some(b) = trace.step_buckets.get_mut(pidx)
                        {
                            b.seeded_reaction = true;
                        }
                    }
                    apply_arts_infliction(
                        world,
                        slot_idx,
                        self.squad,
                        ApplyInflictionArgs {
                            elem,
                            duration: reaction_override.map(|r| r.duration_ms),
                            enh_rate: reaction_override.map_or(1.0, |r| r.enh_rate),
                            from_battle,
                            scope,
                        },
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::ConsumeArtsInfliction {
                    max_stacks,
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
                            max_stacks,
                            emit_consume_fact,
                            scope,
                        },
                        pending_facts,
                        observers.trace_mut(),
                    );
                }
                WorldEffect::TriggerForcedArtsAnomaly {
                    kind,
                    duration,
                    enh_rate,
                    level,
                    from_battle,
                    scope,
                } => {
                    if let Some(trace) = observers.trace_mut() {
                        let bidx = if saw_ult_hit {
                            trace.last_ult_program_index_by_slot[slot_idx]
                                .or(trace.active_program_index)
                        } else {
                            trace.active_program_index
                        };
                        if let Some(pidx) = bidx
                            && let Some(b) = trace.step_buckets.get_mut(pidx)
                        {
                            b.seeded_reaction = true;
                        }
                    }
                    trigger_forced_arts_anomaly(
                        world,
                        slot_idx,
                        self.squad,
                        ArtsAnomalyArgs {
                            kind,
                            duration,
                            enh_rate,
                            level,
                            from_battle,
                            scope,
                        },
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::ConsumeArtsAnomalies {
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
                    if let Some(trace) = observers.trace_mut() {
                        let bidx = if saw_ult_hit {
                            trace.last_ult_program_index_by_slot[slot_idx]
                                .or(trace.active_program_index)
                        } else {
                            trace.active_program_index
                        };
                        if let Some(pidx) = bidx
                            && let Some(b) = trace.step_buckets.get_mut(pidx)
                        {
                            b.seeded_reaction = true;
                        }
                    }
                    apply_phys_anomaly(
                        world,
                        slot_idx,
                        self.squad,
                        PhysAnomalyArgs {
                            kind,
                            applied_cc,
                            force_control: false,
                            from_battle,
                            crush_mult_scale,
                        },
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::PhysicalControl {
                    kind,
                    duration_ms,
                    forced,
                    from_battle,
                } => {
                    if let Some(trace) = observers.trace_mut() {
                        let bidx = if saw_ult_hit {
                            trace.last_ult_program_index_by_slot[slot_idx]
                                .or(trace.active_program_index)
                        } else {
                            trace.active_program_index
                        };
                        if let Some(pidx) = bidx
                            && let Some(b) = trace.step_buckets.get_mut(pidx)
                        {
                            b.seeded_reaction = true;
                        }
                    }
                    use crate::combat::operators::PhysicalControl;
                    if forced || world.target.break_stacks > 0 {
                        weapon_event(
                            world,
                            slot_idx,
                            self.squad,
                            WeaponEvent::Control(kind, world.target.target_count),
                            observers.trace_mut(),
                        );
                        world.target.airborne_until_ms = match kind {
                            PhysicalControl::Launch => {
                                pending_facts.push(CombatFact::TargetLaunched);
                                world.target.airborne_until_ms.max(now + duration_ms)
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
                        pending_facts,
                        observers,
                    );
                }
                WorldEffect::AddBreakStacksDirectly { count } => {
                    if count > 0 {
                        if let Some(trace) = observers.trace_mut() {
                            let bidx = if saw_ult_hit {
                                trace.last_ult_program_index_by_slot[slot_idx]
                                    .or(trace.active_program_index)
                            } else {
                                trace.active_program_index
                            };
                            if let Some(pidx) = bidx
                                && let Some(b) = trace.step_buckets.get_mut(pidx)
                            {
                                b.seeded_reaction = true;
                            }
                        }
                        apply_break_stacks(
                            world,
                            slot_idx,
                            self.squad,
                            count,
                            origin.cast.kind == HitSkillKind::Battle,
                            observers.trace_mut(),
                        );
                        pending_facts.push(CombatFact::PhysAnomalyApplied {
                            source_slot: slot_idx as u8,
                            kind: PhysAnomalyKind::Break,
                            new_break_stacks: world.target.break_stacks,
                            consumed_break_stacks: 0,
                            applied_cc: false,
                        });
                    }
                }
                WorldEffect::RemoveBuff { key } => {
                    world
                        .buffs
                        .retain(|b| b.owner_slot as usize != slot_idx || b.key != key);
                    if let Some(trace) = observers.trace_mut() {
                        trace.close_buff_span(
                            key,
                            Some(world.formation_slot(slot_idx as u8)),
                            world.clock,
                        );
                    }
                }
                WorldEffect::ExpectedSkillSp { sp_milli } => {
                    world.expected_extra_sp_milli += sp_milli
                }
                WorldEffect::ReduceSelfComboCd { amount_ms } => {
                    if let Some(trace) = observers.trace_mut() {
                        let bidx = if saw_ult_hit {
                            trace.last_ult_program_index_by_slot[slot_idx]
                                .or(trace.active_program_index)
                        } else {
                            trace.active_program_index
                        };
                        if let Some(pidx) = bidx
                            && let Some(b) = trace.step_buckets.get_mut(pidx)
                        {
                            b.combo_cd_reduced_ms = b
                                .combo_cd_reduced_ms
                                .saturating_add(amount_ms.min(u64::from(u32::MAX)) as u32);
                        }
                    }
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.combo_cd_work_remain_x100 =
                        sw.combo_cd_work_remain_x100.saturating_sub(amount_ms * 100);
                }
                WorldEffect::Weaken { rate, duration_ms } => {
                    world.target.weaken_rate = rate;
                    world.target.weaken_until_ms = now + duration_ms;
                    on_status_effect_gear_hooks(
                        world,
                        slot_idx as u8,
                        self.squad,
                        crate::combat::operators::StatusEffectKind::Weaken,
                        observers.trace_mut(),
                    );
                }
                WorldEffect::Shield {
                    amount,
                    duration_ms,
                    attack,
                    target,
                } => {
                    let ctrl = world.current_controller_slot() as usize;
                    let other = if ctrl == slot_idx {
                        usize::from(slot_idx == 0)
                    } else {
                        ctrl
                    };
                    for i in 0..self.squad.len() {
                        if i == slot_idx
                            || matches!(target, ShieldTarget::Team)
                            || (matches!(target, ShieldTarget::SelfAndAlly) && i == other)
                        {
                            let sw = world.health_mut(i);
                            sw.shield = amount
                                * (1.0 + self.squad[slot_idx].panel.weapon_passive.shield_bonus());
                            sw.shield_until_ms = now + duration_ms;
                            sw.shield_atk = attack;
                        }
                    }
                }
                WorldEffect::Heal {
                    target,
                    amount,
                    extra_ratio,
                    source,
                } => {
                    use crate::combat::operators::HealTarget;
                    let ctrl = world.current_controller_slot() as usize;
                    let hp_max = |i: usize| f64::from(self.squad[i].panel.report.hp);
                    let lowest = |except: Option<usize>| {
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
                        HealTarget::Slot(i) => i as usize,
                        HealTarget::ControllerOrLowest if world.health(ctrl).missing_hp == 0.0 => {
                            lowest(None).unwrap()
                        }
                        _ => ctrl,
                    };
                    let second = lowest(Some(first)).filter(|_| extra_ratio > 0.0);
                    for i in 0..self.squad.len() {
                        let ratio = if team_heal || i == first {
                            1.0
                        } else if Some(i) == second {
                            extra_ratio
                        } else {
                            continue;
                        };
                        let low_hp_bonus = match target {
                            HealTarget::TeamWithLowHpBonus { threshold, bonus }
                                if 1.0 - world.health(i).missing_hp / hp_max(i) <= threshold =>
                            {
                                bonus
                            }
                            _ => 0.0,
                        };
                        self.heal(
                            world,
                            Heal {
                                healer: slot_idx,
                                recipient: i,
                                amount: amount * (1.0 + low_hp_bonus) * ratio,
                                source: Some(source),
                            },
                            pending_facts,
                            observers,
                        );
                    }
                    if amount > 0.0 {
                        self.apply_weapon_support(
                            world,
                            slot_idx,
                            SupportEvent::SkillHeal(source),
                            pending_facts,
                            observers,
                        );
                    }
                }
                WorldEffect::RefundCastSp { sp_milli } => {
                    if sp_milli > 0 {
                        world.refund_sp(sp_milli);
                    }
                }
                WorldEffect::RecoverSkillSp { sp_milli } => {
                    if sp_milli > 0 {
                        if let Some(trace) = observers.trace_mut() {
                            let bidx = if saw_ult_hit {
                                trace.last_ult_program_index_by_slot[slot_idx]
                                    .or(trace.active_program_index)
                            } else {
                                trace.active_program_index
                            };
                            if let Some(pidx) = bidx
                                && let Some(b) = trace.step_buckets.get_mut(pidx)
                            {
                                b.sp_recovered_milli += sp_milli;
                            }
                        }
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
                    source,
                } => {
                    world.grant_energy(slot_idx, self.squad, amount_milli, source);
                }
                WorldEffect::ApplyBuff(req) => {
                    upsert_buff(
                        world,
                        slot_idx as u8,
                        BuffOrigin::Operator,
                        &req,
                        observers.trace_mut(),
                    );
                    if req.stack_mode == BuffStackMode::Recalculate {
                        continue;
                    }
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
                    expiry_hit_key,
                    expiry_poise,
                    rate,
                    dur_combat_ms,
                    key,
                } => {
                    let exp = now + dur_combat_ms;
                    let owner_fslot = self.squad[slot_idx].slot;
                    if let Some(trace) = observers.trace_mut() {
                        for sp in &mut trace.buff_spans {
                            if sp.category == BuffCategory::Pool
                                && sp.owner_slot == Some(owner_fslot)
                                && sp.end_combat_ms > now
                            {
                                sp.damage_window_end = Some(DamageWindowEnd::Removal);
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
                        expiry_hit_key,
                        expiry_poise,
                        owner_slot: slot_idx as u8,
                        key,
                        rate,
                        accumulated: 0.0,
                        opened_combat_ms: now,
                        expires_combat_ms: exp,
                    });
                    if let Some(trace) = observers.trace_mut() {
                        trace.buff_spans.push(BuffCoverageSpan {
                            key: format!("pool_{owner_fslot}_{now}"),
                            buff_key: key.to_string(),
                            category: BuffCategory::Pool,
                            damage_window_end: Some(DamageWindowEnd::Expiry),
                            scope: BuffScope::Enemy,
                            stat: BuffStatKind::DamagePool,
                            owner_slot: Some(owner_fslot),
                            element: Some(self.squad[slot_idx].panel.report.element),
                            elem_filter: ElemFilter::All,
                            target: BuffTarget::Enemy,
                            value: rate,
                            start_elapsed_ms: world.clock.elapsed_ms,
                            end_elapsed_ms: world.clock.elapsed_ms + dur_combat_ms,
                            start_combat_ms: now,
                            end_combat_ms: exp,
                        });
                    }
                    self.push_event(
                        exp,
                        5,
                        EventPayload::DamagePoolExpiry {
                            program_index: observers.active_program_index(),
                            press_slot: observers.active_press_slot(),
                            owner_slot: slot_idx as u8,
                            opened_combat_ms: now,
                        },
                    );
                }
                WorldEffect::CloseDamageRecordingPool { poise, hit_key } => {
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
                                b.category == BuffCategory::Pool
                                    && b.owner_slot == Some(owner_fslot)
                                    && b.start_combat_ms == pool.opened_combat_ms
                            })
                        {
                            sp.damage_window_end = Some(DamageWindowEnd::Removal);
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
                                hit_key,
                            },
                            pending_facts,
                            observers,
                        );
                    }
                }
                WorldEffect::OpenField {
                    key,
                    visual_tag,
                    dur_combat_ms,
                    consume_on_plunge,
                    plunge_policy_key,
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
                        visual_tag,
                        consume_on_plunge,
                        plunge_policy_key,
                        cast_kind: origin.cast.kind,
                        cast_bonus: origin.cast.bonus,
                        weapon_stacks: origin.cast.weapon_stacks,
                        link_stacks: origin.cast.link_stacks,
                        opened_combat_ms: now,
                        expires_combat_ms: exp,
                    });
                    if let Some(trace) = observers.trace_mut() {
                        if let Some(pidx) = trace.active_program_index {
                            trace.last_field_program_index.retain(|(k, _)| *k != key);
                            trace.last_field_program_index.push((key, pidx));
                            if (consume_on_plunge || plunge_policy_key.is_some())
                                && let Some(b) = trace.step_buckets.get_mut(pidx)
                            {
                                b.opened_plunge_field =
                                    Some((key, dur_combat_ms.min(u64::from(u32::MAX)) as u32));
                            }
                        }
                        let owner_fslot = self.squad[slot_idx].slot;
                        trace.buff_spans.push(BuffCoverageSpan {
                            key: format!("{field_key_prefix}{now}"),
                            buff_key: key.to_string(),
                            category: BuffCategory::Field,
                            damage_window_end: None,
                            scope: BuffScope::Team,
                            stat: BuffStatKind::Field,
                            owner_slot: Some(owner_fslot),
                            element: Some(self.squad[slot_idx].panel.report.element),
                            elem_filter: ElemFilter::All,
                            target: BuffTarget::AllAllies,
                            value: 1.0,
                            start_elapsed_ms: world.clock.elapsed_ms,
                            end_elapsed_ms: world.clock.elapsed_ms + dur_combat_ms,
                            start_combat_ms: now,
                            end_combat_ms: exp,
                        });
                    }
                    self.push_event(
                        exp,
                        6,
                        EventPayload::FieldExpiry {
                            program_index: observers.active_program_index(),
                            press_slot: observers.active_press_slot(),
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
                    visual_tag,
                    consume_on,
                    dur_combat_ms,
                    status_taken,
                    immobilizes,
                } => {
                    weapon_event(
                        world,
                        slot_idx,
                        self.squad,
                        WeaponEvent::TargetAttached { key },
                        observers.trace_mut(),
                    );
                    pending_facts.push(CombatFact::AttachmentApplied { key });
                    world.target.attachments.retain(|a| a.key != key);
                    world.target.attachments.push(TargetAttachment {
                        key,
                        visual_tag,
                        owner_slot: slot_idx as u8,
                        consume_on,
                        expires_combat_ms: now + dur_combat_ms,
                        status_taken,
                        immobilizes,
                    });
                }
                WorldEffect::ConsumeTargetAttachment { key } => {
                    if let Some(fact) = world.consume_target_attachment(key, slot_idx as u8) {
                        pending_facts.push(fact);
                    }
                }
                WorldEffect::GainLink { duration_ms } => {
                    if let Some(trace) = observers.trace_mut()
                        && let Some(pidx) = trace.active_program_index
                        && let Some(b) = trace.step_buckets.get_mut(pidx)
                    {
                        b.grants_link = true;
                    }
                    let index = usize::from(world.link_stacks.min(3));
                    let expiry = now + duration_ms;
                    if world.link_stacks < 4 || world.link_expiries[index] < expiry {
                        world.link_expiries[index] = expiry;
                    }
                    world.link_stacks = (world.link_stacks + 1).min(4);
                    world.link_expiries[..usize::from(world.link_stacks)]
                        .sort_unstable_by(|a, b| b.cmp(a));
                    weapon_event(
                        world,
                        slot_idx,
                        self.squad,
                        WeaponEvent::Link,
                        observers.trace_mut(),
                    );
                    pending_facts.push(CombatFact::LinkGained {
                        source_slot: slot_idx as u8,
                        stacks: world.link_stacks,
                    });
                }
                WorldEffect::CloseComboOpportunity => world.combo_prompts[slot_idx] = None,
                WorldEffect::OpenComboOpportunity {
                    trigger,
                    dur_combat_ms,
                    consumed_stacks,
                    elem,
                } => {
                    world.open_prompt_for_slot_with_prog(
                        slot_idx as u8,
                        origin.trigger_slot,
                        observers.active_program_index(),
                        trigger,
                        dur_combat_ms,
                        consumed_stacks,
                        elem,
                    );
                }
                WorldEffect::ReduceSlotComboCd {
                    target_slot,
                    amount_ms,
                } => {
                    if let Some(trace) = observers.trace_mut() {
                        let bidx = if saw_ult_hit {
                            trace.last_ult_program_index_by_slot[slot_idx]
                                .or(trace.active_program_index)
                        } else {
                            trace.active_program_index
                        };
                        if let Some(pidx) = bidx
                            && let Some(b) = trace.step_buckets.get_mut(pidx)
                        {
                            b.combo_cd_reduced_ms = b
                                .combo_cd_reduced_ms
                                .saturating_add(amount_ms.min(u64::from(u32::MAX)) as u32);
                        }
                    }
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
                    world.base_controller_slot = slot_idx as u8;
                    world.forced_controller = Some((slot_idx as u8, until_combat_ms));
                    let prog_idx = observers.active_program_index();
                    if prev_ctrl != slot_idx as u8 {
                        self.cancel_controller_swing(true, observers.trace_mut());
                    }
                    if let Some(trace) = observers.trace_mut() {
                        let fslot = self.squad[slot_idx].slot;
                        trace.record_controller_transition(
                            fslot,
                            self.squad[slot_idx].operator_id,
                            ControllerSpanKind::ForcedTakeover,
                            prog_idx.or(trace.last_ult_program_index_by_slot[slot_idx]),
                            world.clock,
                        );
                        if let Some(sp) = trace.stance_spans.iter_mut().rev().find(|s| {
                            s.slot == fslot
                                && s.kind == StanceWindowKind::EnhancedBasicStance
                                && until_combat_ms > s.end_combat_ms
                        }) {
                            let extra = until_combat_ms - sp.end_combat_ms;
                            sp.end_combat_ms = until_combat_ms;
                            sp.end_elapsed_ms += extra;
                        }
                    }
                }
                WorldEffect::LockSelfEnergyGain { until_combat_ms } => {
                    world.active_slots_mut()[slot_idx].energy_lock_until_ms = until_combat_ms;
                    // The lock can start on a delayed cue after the ultimate spends its energy.
                    if until_combat_ms > world.clock.combat_ms {
                        self.cancel_tactical_item_cast(world, slot_idx);
                    }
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
                WorldEffect::ExtendAirborne { until_ms } => {
                    world.target.airborne_until_ms = world.target.airborne_until_ms.max(until_ms);
                }
                WorldEffect::ClearTargetControl { slow, immobilize } => {
                    if slow && let Some(ends) = world.target.slowed_until_ms.as_mut() {
                        ends[slot_idx] = 0;
                    }
                    if immobilize {
                        world.target.immobilized_until_ms = 0;
                    }
                }
                WorldEffect::SetTargetControl {
                    immobilize_ms,
                    slow_ms,
                } => {
                    if immobilize_ms > 0 {
                        weapon_event(
                            world,
                            slot_idx,
                            self.squad,
                            WeaponEvent::Immobilize,
                            observers.trace_mut(),
                        );
                        pending_facts.push(CombatFact::TargetControlApplied);
                        world.target.immobilized_until_ms =
                            world.target.immobilized_until_ms.max(now + immobilize_ms);
                    }
                    if slow_ms > 0 {
                        let ends = world.target.slowed_until_ms.get_or_insert_default();
                        ends[slot_idx] = ends[slot_idx].max(now + slow_ms);
                    }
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
                            press_slot: observers.active_press_slot(),
                            cast: origin.cast,
                            opens_damage_pool: false,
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
                            press_slot: observers.active_press_slot(),
                            cast: origin.cast,
                            opens_damage_pool: false,
                            pending_sp_convert_milli: 0,
                            drains_tail,
                            named_timer: Some((tslot as u8, gen_id)),
                        },
                    );
                }
                WorldEffect::FinishNamedCue {
                    timer_slot,
                    effects,
                } => {
                    let cast = self.finish_named_cue(slot_idx, timer_slot);
                    self.apply_effect_batch(
                        world,
                        EffectOrigin { cast, ..origin },
                        effects,
                        queue,
                        observers,
                    );
                    continue; // Nested effects have already notified synchronous listeners.
                }
                WorldEffect::CancelNamedCue { timer_slot } => {
                    let tslot = (timer_slot as usize).min(3);
                    self.named_timer_gen[slot_idx][tslot] =
                        self.named_timer_gen[slot_idx][tslot].wrapping_add(1);
                }
                WorldEffect::PreserveCastContext { dur_combat_ms } => {
                    if origin.cast.kind != HitSkillKind::Other {
                        world.save_cast_context(slot_idx as u8, origin.cast, now + dur_combat_ms);
                    }
                }
                WorldEffect::WithPreservedCast {
                    kind,
                    consume,
                    effects,
                } => {
                    let cast = world
                        .lookup_saved_cast(slot_idx as u8, kind, consume)
                        .unwrap_or(CastContext {
                            kind,
                            link_stacks: 0,
                            weapon_stacks: 0,
                            bonus: None,
                        });
                    self.apply_effect_batch(
                        world,
                        EffectOrigin { cast, ..origin },
                        effects,
                        queue,
                        observers,
                    );
                    continue; // Nested effects have already notified synchronous listeners.
                }
            }
            if observers.trace_enabled() {
                queue.sources.resize(pending_facts.len(), slot_idx as u8);
            }
            for i in first..queue.facts.len() {
                let fact = queue.facts[i];
                self.notify_listeners(world, Some(slot_idx as u8), &fact, true, queue, observers);
            }
        }

        world.active_slots_mut()[slot_idx].active_cast_kind = prev_cast_kind;
    }
}
