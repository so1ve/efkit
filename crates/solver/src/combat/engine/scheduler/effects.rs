use crate::combat::api::{ControllerSpanKind, DefenseSupportKind};
use crate::combat::engine::damage::{
    BuffOrigin, DamageKind, FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage,
    upsert_buff,
};
use crate::combat::engine::observers::{HitEventKind, SimEvent, SimSink, Source, StatusChangeKind};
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
    BuffConsumeOn, BuffStackMode, CombatFact, EffectEmitter, EnergySourceTag, HitSkillKind,
    PhysAnomalyKind, ShieldTarget, TargetAttachment, TargetScope, WorldEffect,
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

// Each deferred fact retains its emitter for the next combo opportunity.
#[derive(Default)]
struct PendingFacts {
    facts: crate::combat::operators::FactList,
    sources: smallvec::SmallVec<[u8; 8]>,
}

impl<'a> SchedulerCtx<'a> {
    pub(super) fn broadcast_facts<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        source: Option<u8>,
        facts: crate::combat::operators::FactList,
        sink: &mut S,
    ) {
        if !facts.is_empty() {
            world.next_combo_trigger_seq = world.next_combo_trigger_seq.wrapping_add(1).max(1);
        }
        self.dispatch_facts(
            world,
            PendingFacts {
                facts,
                sources: Default::default(),
            },
            source,
            sink,
        );
    }

    fn dispatch_facts<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        mut pending_facts: PendingFacts,
        source: Option<u8>,
        sink: &mut S,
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
                {
                    sink.status(
                        world.clock,
                        world.formation_slot(source_slot),
                        StatusChangeKind::LinkGained {
                            stacks,
                            until: world.link_expiries[0],
                        },
                    );
                }
                self.notify_listeners(world, emitter, fact, false, &mut pending_facts, sink);
            }
        }
    }

    fn notify_listeners<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        source: Option<u8>,
        fact: &CombatFact,
        immediate: bool,
        pending_facts: &mut PendingFacts,
        sink: &mut S,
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
                    sink,
                );
            }
        }
    }

    pub(super) fn process_effects_and_facts<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        batch: CueEffectBatch,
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
            sink,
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
            self.dispatch_facts(world, pending_facts, None, sink);
        }

        self.set_source(sink, prev);
    }

    fn apply_effect_batch<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        origin: EffectOrigin,
        effects: impl IntoIterator<Item = WorldEffect>,
        queue: &mut PendingFacts,
        sink: &mut S,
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
                        sink,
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
                                    sink,
                                );
                            }
                            // Secondary hits trigger gear but the solver scores primary damage only.
                            if S::ENABLED {
                                for i in 1..world.target.target_count {
                                    sink.emit(SimEvent::HitDealt {
                                        program_index: self.source.program_index,
                                        press_slot: self
                                            .source
                                            .press_slot
                                            .map(|s| world.formation_slot(s)),
                                        slot: self.squad[slot_idx].slot,
                                        target_index: i,
                                        hit_key: hit.hit_key,
                                        elem: hit.elem,
                                        kind: HitEventKind::Direct,
                                        is_anchor_hit: hit.is_anchor_payoff,
                                        is_final_strike: hit.is_final_strike,
                                        clock: world.clock,
                                        damage: 0.0,
                                        active_coverages: Vec::new(),
                                        breakdown_idx: None,
                                    });
                                }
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
                            sink,
                        );
                        if let Some((stage_index, total_stages, dur_ms)) = hit.aerial_chain_stage {
                            if hit.is_final_strike
                                && damage > 0.0
                                && world.current_controller_slot() == slot_idx as u8
                            {
                                world.active_slots_mut()[slot_idx].stats.attack_chains += 1;
                            }
                            if S::ENABLED {
                                let duration = u64::from(dur_ms.max(80));
                                let start_elapsed_ms =
                                    world.clock.elapsed_ms.saturating_sub(duration / 2);
                                sink.emit(SimEvent::BasicStageResolved {
                                    program_index: self.source.program_index,
                                    slot: self.squad[slot_idx].slot,
                                    stage_index,
                                    total_stages,
                                    is_final_strike: hit.is_final_strike && damage > 0.0,
                                    is_enhanced: false,
                                    is_finisher: false,
                                    is_aerial: true,
                                    damage,
                                    start_elapsed_ms,
                                    end_elapsed_ms: start_elapsed_ms + duration,
                                    hit: world.clock,
                                });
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
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::ReactionSeeded {
                            ultimate: saw_ult_hit,
                        },
                    );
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
                        sink,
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
                        sink,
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
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::ReactionSeeded {
                            ultimate: saw_ult_hit,
                        },
                    );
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
                        sink,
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
                        sink,
                    );
                }
                WorldEffect::ApplyPhysAnomaly {
                    kind,
                    applied_cc,
                    from_battle,
                    crush_mult_scale,
                } => {
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::ReactionSeeded {
                            ultimate: saw_ult_hit,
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
                            crush_mult_scale,
                        },
                        pending_facts,
                        sink,
                    );
                }
                WorldEffect::PhysicalControl {
                    kind,
                    duration_ms,
                    forced,
                    from_battle,
                } => {
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::ReactionSeeded {
                            ultimate: saw_ult_hit,
                        },
                    );
                    use crate::combat::operators::PhysicalControl;
                    if forced || world.target.break_stacks > 0 {
                        weapon_event(
                            world,
                            slot_idx,
                            self.squad,
                            WeaponEvent::Control(kind, world.target.target_count),
                            sink,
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
                        sink,
                    );
                }
                WorldEffect::AddBreakStacksDirectly { count } => {
                    if count > 0 {
                        sink.status(
                            world.clock,
                            self.squad[slot_idx].slot,
                            StatusChangeKind::ReactionSeeded {
                                ultimate: saw_ult_hit,
                            },
                        );
                        apply_break_stacks(
                            world,
                            slot_idx,
                            self.squad,
                            count,
                            origin.cast.kind == HitSkillKind::Battle,
                            sink,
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
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::BuffClosed {
                            key,
                            owner: Some(self.squad[slot_idx].slot),
                        },
                    );
                }
                WorldEffect::ExpectedSkillSp { sp_milli } => {
                    world.expected_extra_sp_milli += sp_milli
                }
                WorldEffect::ReduceSelfComboCd { amount_ms } => {
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::ComboCdReduced {
                            ms: amount_ms,
                            ultimate: saw_ult_hit,
                        },
                    );
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.combo_cd_work_remain_x100 =
                        sw.combo_cd_work_remain_x100.saturating_sub(amount_ms * 100);
                    world.emit_combo_prompt_ready_update(self.squad, slot_idx, sink);
                }
                WorldEffect::Weaken { rate, duration_ms } => {
                    world.target.weaken_rate = rate;
                    world.target.weaken_until_ms = now + duration_ms;
                    on_status_effect_gear_hooks(
                        world,
                        slot_idx as u8,
                        self.squad,
                        crate::combat::operators::StatusEffectKind::Weaken,
                        sink,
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
                            let amount = sw.shield;
                            sink.defense(
                                world.clock,
                                self.squad[slot_idx].slot,
                                DefenseSupportKind::ShieldApplied {
                                    target_slot: self.squad[i].slot,
                                    amount,
                                    dur_ms: duration_ms,
                                },
                            );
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
                            sink,
                        );
                    }
                    if amount > 0.0 {
                        self.apply_weapon_support(
                            world,
                            slot_idx,
                            SupportEvent::SkillHeal(source),
                            pending_facts,
                            sink,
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
                        sink.status(
                            world.clock,
                            self.squad[slot_idx].slot,
                            StatusChangeKind::SpRecovered {
                                milli: sp_milli,
                                ultimate: saw_ult_hit,
                            },
                        );
                        let next_sp = world.sp_milli + sp_milli;
                        if next_sp > MAX_SP_MILLI {
                            world.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
                            world.sp_milli = MAX_SP_MILLI;
                        } else {
                            world.sp_milli = next_sp;
                        }
                        world.sp_recovered_total_milli += sp_milli;
                        on_skill_sp_recovered_gear_hooks(world, slot_idx, self.squad, sink);
                    }
                }
                WorldEffect::GrantSelfEnergy {
                    amount_milli,
                    source,
                } => {
                    world.grant_energy(slot_idx, self.squad, amount_milli, source);
                }
                WorldEffect::ApplyBuff(req) => {
                    upsert_buff(world, slot_idx as u8, BuffOrigin::Operator, &req, sink);
                    if req.stack_mode == BuffStackMode::Recalculate {
                        continue;
                    }
                    on_buff_applied_gear_hooks(world, slot_idx as u8, self.squad, &req, sink);
                }
                WorldEffect::ApplyStatusEffect { kind } => {
                    on_status_effect_gear_hooks(world, slot_idx as u8, self.squad, kind, sink);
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
                    sink.status(
                        world.clock,
                        owner_fslot,
                        StatusChangeKind::PoolOpened {
                            key,
                            until: exp,
                            rate,
                        },
                    );
                    self.push_event(
                        exp,
                        5,
                        EventPayload::DamagePoolExpiry {
                            program_index: self.source.program_index,
                            press_slot: self.source.press_slot,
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
                        sink.status(world.clock, owner_fslot, StatusChangeKind::PoolClosed);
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
                            sink,
                        );
                    }
                }
                WorldEffect::OpenField {
                    key,
                    dur_combat_ms,
                    consume_on_plunge,
                    plunge_policy_key,
                } => {
                    let exp = now + dur_combat_ms;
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
                        self.squad[slot_idx].slot,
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
                            program_index: self.source.program_index,
                            press_slot: self.source.press_slot,
                            owner_slot: slot_idx as u8,
                            key,
                            opened_combat_ms: now,
                        },
                    );
                }
                WorldEffect::CloseField { key } => {
                    if world.close_field(key) {
                        sink.status(
                            world.clock,
                            self.squad[slot_idx].slot,
                            StatusChangeKind::FieldClosed { key },
                        );
                    }
                }
                WorldEffect::AttachToTarget {
                    key,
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
                        sink,
                    );
                    pending_facts.push(CombatFact::AttachmentApplied { key });
                    world.target.attachments.retain(|a| a.key != key);
                    world.target.attachments.push(TargetAttachment {
                        key,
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
                    let index = usize::from(world.link_stacks.min(3));
                    let expiry = now + duration_ms;
                    if world.link_stacks < 4 || world.link_expiries[index] < expiry {
                        world.link_expiries[index] = expiry;
                    }
                    world.link_stacks = (world.link_stacks + 1).min(4);
                    world.link_expiries[..usize::from(world.link_stacks)]
                        .sort_unstable_by(|a, b| b.cmp(a));
                    weapon_event(world, slot_idx, self.squad, WeaponEvent::Link, sink);
                    pending_facts.push(CombatFact::LinkGained {
                        source_slot: slot_idx as u8,
                        stacks: world.link_stacks,
                    });
                }
                WorldEffect::CloseComboOpportunity => {
                    world.combo_prompts[slot_idx] = None;
                    if S::ENABLED {
                        sink.emit(SimEvent::ComboPromptClosed {
                            slot: self.squad[slot_idx].slot,
                        });
                    }
                }
                WorldEffect::OpenComboOpportunity {
                    trigger,
                    dur_combat_ms,
                    consumed_stacks,
                    elem,
                } => {
                    world.open_prompt_for_slot_with_prog(
                        slot_idx as u8,
                        origin.trigger_slot,
                        self.source.program_index,
                        trigger,
                        dur_combat_ms,
                        consumed_stacks,
                        elem,
                    );
                    world.emit_combo_prompt_opened(self.squad, slot_idx, sink);
                }
                WorldEffect::ReduceSlotComboCd {
                    target_slot,
                    amount_ms,
                } => {
                    sink.status(
                        world.clock,
                        self.squad[slot_idx].slot,
                        StatusChangeKind::ComboCdReduced {
                            ms: amount_ms,
                            ultimate: saw_ult_hit,
                        },
                    );
                    if let Some(d_idx) = self.squad.iter().position(|s| s.slot == target_slot) {
                        if let Some(sw) = world.slot_mut(d_idx) {
                            sw.combo_cd_work_remain_x100 = sw
                                .combo_cd_work_remain_x100
                                .saturating_sub(amount_ms.saturating_mul(100));
                        }
                        world.emit_combo_prompt_ready_update(self.squad, d_idx, sink);
                    }
                }
                WorldEffect::ScaleSelfComboCdRemaining { keep_ratio } => {
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.combo_cd_work_remain_x100 = ((sw.combo_cd_work_remain_x100 as f64)
                        * keep_ratio.clamp(0.0, 1.0))
                    .round() as u64;
                    world.emit_combo_prompt_ready_update(self.squad, slot_idx, sink);
                }
                WorldEffect::SetSelfComboCdRate {
                    rate_x100,
                    until_combat_ms,
                } => {
                    let sw = &mut world.active_slots_mut()[slot_idx];
                    sw.combo_cd_rate_x100 = rate_x100.max(50);
                    sw.combo_cd_rate_until_ms = until_combat_ms;
                    world.emit_combo_prompt_ready_update(self.squad, slot_idx, sink);
                }
                WorldEffect::SetForcedController { until_combat_ms } => {
                    let prev_ctrl = world.current_controller_slot();
                    world.base_controller_slot = slot_idx as u8;
                    world.forced_controller = Some((slot_idx as u8, until_combat_ms));
                    let prog_idx = self.source.program_index;
                    if prev_ctrl != slot_idx as u8 {
                        self.cancel_controller_swing(true);
                    }
                    if S::ENABLED {
                        sink.emit(SimEvent::ControllerChanged {
                            program_index: prog_idx,
                            from_slot: world.formation_slot(prev_ctrl),
                            to_slot: self.squad[slot_idx].slot,
                            kind: ControllerSpanKind::ForcedTakeover,
                            clock: world.clock,
                            forced_until_ms: Some(until_combat_ms),
                        });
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
                    if slow {
                        world.target.slowed_until_ms[slot_idx] = 0;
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
                        weapon_event(world, slot_idx, self.squad, WeaponEvent::Immobilize, sink);
                        pending_facts.push(CombatFact::TargetControlApplied);
                        world.target.immobilized_until_ms =
                            world.target.immobilized_until_ms.max(now + immobilize_ms);
                    }
                    if slow_ms > 0 {
                        let end = &mut world.target.slowed_until_ms[slot_idx];
                        *end = (*end)
                            .max(u32::try_from(now.saturating_add(slow_ms)).unwrap_or(u32::MAX));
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
                            program_index: self.source.program_index,
                            press_slot: self.source.press_slot,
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
                            program_index: self.source.program_index,
                            press_slot: self.source.press_slot,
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
                        sink,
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
                        sink,
                    );
                    continue; // Nested effects have already notified synchronous listeners.
                }
            }
            queue.sources.resize(pending_facts.len(), slot_idx as u8);
            for i in first..queue.facts.len() {
                let fact = queue.facts[i];
                self.notify_listeners(world, Some(slot_idx as u8), &fact, true, queue, sink);
            }
        }

        world.active_slots_mut()[slot_idx].active_cast_kind = prev_cast_kind;
    }
}
