use crate::combat::api::Elem;
use crate::combat::engine::damage::{DamageKind, deal_hit_damage};
use crate::combat::engine::observers::{SimObservers, TraceSink};
use crate::combat::engine::world::{Burning, InflictOutcome, SquadSlotStatic, WorldState};
use crate::combat::operators::{
    ArtsAnomalyKind, BuffStat, CombatFact, HitOrder, HitSkillKind, TargetScope,
};

use super::procs::{
    trigger_arts_anomaly_gear, trigger_arts_burst_gear, trigger_arts_consumed_gear, weapon_event,
};
use crate::combat::equipment::hooks::WeaponEvent;

#[inline]
pub fn arts_anomaly_enhance(em: f64) -> f64 {
    if em <= 0.0 {
        0.0
    } else {
        (2.0 * em) / (em + 300.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ApplyInflictionArgs {
    pub duration: Option<u64>,
    pub enh_rate: f64,
    pub elem: Elem,
    pub from_battle: bool,
    pub scope: TargetScope,
}

#[derive(Clone, Copy, Debug)]
pub struct ArtsAnomalyArgs {
    pub kind: ArtsAnomalyKind,
    pub duration: Option<u64>,
    pub enh_rate: f64,
    pub level: u8,
    pub from_battle: bool,
    pub scope: TargetScope,
}

#[derive(Clone, Copy, Debug)]
pub struct ConsumeInflictionArgs {
    pub filter: Option<Elem>,
    pub max_stacks: u8,
    pub emit_consume_fact: bool,
    pub scope: TargetScope,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ConsumeAnomaliesArgs {
    pub scope: TargetScope,
    pub burning: bool,
    pub conduct: bool,
    pub frozen: bool,
    pub corrupt: bool,
}

fn spell_burst(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    burst: (Elem, u8, f64),
    facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let (elem, stacks, rate) = burst;
    trigger_arts_burst_gear(world, slot, squad, elem, stacks, observers.trace_mut());
    facts.push(CombatFact::SpellBurstTriggered { elem });
    let hit = HitOrder::new(
        elem,
        1.6 * rate
            * (1.0
                + world
                    .buffs
                    .iter()
                    .filter(|b| {
                        b.stat == BuffStat::BurstTaken
                            && b.elem_filter.matches(elem)
                            && b.expires_combat_ms > world.clock.combat_ms
                    })
                    .map(|b| b.value)
                    .sum::<f64>()),
        HitSkillKind::Other,
        "reaction_spell_burst",
        0.0,
    );
    deal_hit_damage(world, slot, squad, &hit, DamageKind::Arts, facts, observers)
}

fn anomaly_facts(
    facts: &mut crate::combat::operators::FactList,
    source_slot: u8,
    kind: ArtsAnomalyKind,
    levels: u8,
    primary: bool,
) {
    if kind == ArtsAnomalyKind::Frozen {
        facts.push(CombatFact::TargetControlApplied);
    }
    facts.push(CombatFact::ArtsAnomalyApplied {
        primary,
        source_slot,
        kind,
        levels,
    });
}

fn apply_status(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    args: ArtsAnomalyArgs,
    facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
) {
    let now = world.clock.combat_ms;
    let kind = args.kind;
    let source_slot = slot as u8;
    let strength =
        (1.0 + arts_anomaly_enhance(world.runtime_arts_intensity(slot, squad))) * args.enh_rate;
    let target = &mut world.target;
    let old_shred = target.corrupt_shred(now);
    let level = target
        .primary
        .apply_anomaly(kind, now, args.level, args.duration);
    let sec_limit = match args.scope {
        TargetScope::AllTargets => target.secondary_count(),
        TargetScope::UpTo(limit) => usize::from(limit.saturating_sub(1)),
        TargetScope::PrimaryOnly | TargetScope::SecondaryOnly => 0,
    };
    for sec in target.secondaries_mut().iter_mut().take(sec_limit) {
        sec.apply_anomaly(kind, now, level, args.duration);
    }
    match kind {
        ArtsAnomalyKind::Burning => {
            let burning = Burning {
                source_slot,
                next_tick_ms: std::num::NonZeroU64::new(now + 1_000).unwrap(),
                enh_rate: args.enh_rate,
            };
            **target.burning.get_or_insert_with(|| Box::new(burning)) = burning;
            if let Some(trace) = observers.trace_mut() {
                trace.burning_program_index = trace.active_program_index;
            }
        }
        ArtsAnomalyKind::Conduct => {
            world.buffs.retain(|b| b.stat != BuffStat::ConductOmni);
            target.conduct_vuln = (0.08 + 0.04 * f64::from(level)) * strength;
        }
        ArtsAnomalyKind::Corrupt => {
            let cap = (8.0 + 4.0 * f64::from(level)) * strength;
            target.corrupt_cap = cap.max(old_shred);
            target.corrupt_initial = (cap * 0.3).max(old_shred);
            target.corrupt_started_ms = now;
            if let Some(trace) = observers.trace_mut() {
                trace.record_corrosion(
                    world.clock,
                    squad[slot].slot,
                    target.primary.corrupt_until_ms,
                    target.corrupt_initial,
                );
            }
        }
        ArtsAnomalyKind::Frozen => {}
        ArtsAnomalyKind::NaturalBurst => unreachable!(),
    }
    world.active_slots_mut()[slot].stats.anomaly_procs += 1;
    trigger_arts_anomaly_gear(
        world,
        slot,
        squad,
        kind,
        args.from_battle,
        observers.trace_mut(),
    );
    anomaly_facts(facts, source_slot, kind, level, true);
}

pub fn trigger_forced_arts_anomaly(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    args: ArtsAnomalyArgs,
    facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
) {
    if args.scope == TargetScope::SecondaryOnly {
        if !world.target.secondaries().is_empty() {
            if args.kind == ArtsAnomalyKind::NaturalBurst {
                trigger_arts_burst_gear(
                    world,
                    slot,
                    squad,
                    Elem::Natural,
                    0,
                    observers.trace_mut(),
                );
            } else {
                let now = world.clock.combat_ms;
                for secondary in world.target.secondaries_mut() {
                    secondary.apply_anomaly(args.kind, now, args.level, args.duration);
                }
                trigger_arts_anomaly_gear(
                    world,
                    slot,
                    squad,
                    args.kind,
                    args.from_battle,
                    observers.trace_mut(),
                );
            }
        }
    } else if args.kind == ArtsAnomalyKind::NaturalBurst {
        spell_burst(
            world,
            slot,
            squad,
            (Elem::Natural, 0, args.enh_rate),
            facts,
            observers,
        );
    } else {
        apply_status(world, slot, squad, args, facts, observers);
    }
}

pub fn apply_arts_infliction(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    args: ApplyInflictionArgs,
    facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let ApplyInflictionArgs {
        elem,
        from_battle,
        scope,
        duration,
        enh_rate,
    } = args;
    let now = world.clock.combat_ms;
    let hits_primary = !matches!(scope, TargetScope::SecondaryOnly | TargetScope::UpTo(0));
    let primary = hits_primary.then(|| world.target.primary.apply_inflict(elem, now));
    let sec_limit = match scope {
        TargetScope::PrimaryOnly => 0,
        TargetScope::SecondaryOnly | TargetScope::AllTargets => world.target.secondary_count(),
        TargetScope::UpTo(limit) => usize::from(limit.saturating_sub(1)),
    };
    let mut distinct_sec_outcomes: [Option<InflictOutcome>; 3] = [None; 3];
    let mut distinct_sec_len = 0usize;
    for sec in world.target.secondaries_mut().iter_mut().take(sec_limit) {
        let outcome = sec.apply_inflict(elem, now);
        if let InflictOutcome::CrossElement {
            anomaly_kind,
            consumed_stacks,
            ..
        } = outcome
        {
            sec.apply_anomaly(anomaly_kind, now, consumed_stacks, duration);
        }
        if Some(outcome) != primary
            && !distinct_sec_outcomes[..distinct_sec_len].contains(&Some(outcome))
        {
            distinct_sec_outcomes[distinct_sec_len] = Some(outcome);
            distinct_sec_len += 1;
        }
    }
    // Reacting targets lose their infliction, while untouched targets can retain one.
    let mut count = u8::from(world.target.primary.active_inflict_elem() == Some(elem));
    for sec in world.target.secondaries() {
        if sec.active_inflict_elem() == Some(elem) {
            count += 1;
        }
    }
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::Infliction(elem, count, from_battle),
        observers.trace_mut(),
    );
    // Identical outcomes are one team trigger. Divergent secondary auras still
    // notify the squad, without adding secondary damage to the primary DPS.
    for secondary in distinct_sec_outcomes[..distinct_sec_len]
        .iter()
        .flatten()
        .copied()
    {
        infliction_facts(facts, elem, secondary, false);
        match secondary {
            InflictOutcome::CrossElement {
                anomaly_kind,
                consumed_stacks,
                ..
            } => {
                weapon_event(
                    world,
                    slot,
                    squad,
                    WeaponEvent::ConsumeInfliction(consumed_stacks),
                    observers.trace_mut(),
                );
                trigger_arts_anomaly_gear(
                    world,
                    slot,
                    squad,
                    anomaly_kind,
                    from_battle,
                    observers.trace_mut(),
                );
                anomaly_facts(facts, slot as u8, anomaly_kind, consumed_stacks, false);
            }
            InflictOutcome::Stacked { new_stacks } => {
                facts.push(CombatFact::SpellBurstTriggered { elem });
                trigger_arts_burst_gear(
                    world,
                    slot,
                    squad,
                    elem,
                    new_stacks,
                    observers.trace_mut(),
                );
            }
            InflictOutcome::AppliedFirst => {}
        }
    }
    let Some(primary) = primary else {
        return 0.0;
    };
    infliction_facts(facts, elem, primary, true);
    match primary {
        InflictOutcome::AppliedFirst => 0.0,
        InflictOutcome::Stacked { new_stacks } => spell_burst(
            world,
            slot,
            squad,
            (elem, new_stacks, 1.0),
            facts,
            observers,
        ),
        InflictOutcome::CrossElement {
            consumed_stacks,
            anomaly_kind,
            ..
        } => {
            weapon_event(
                world,
                slot,
                squad,
                WeaponEvent::ConsumeInfliction(consumed_stacks),
                observers.trace_mut(),
            );
            apply_status(
                world,
                slot,
                squad,
                ArtsAnomalyArgs {
                    kind: anomaly_kind,
                    duration,
                    enh_rate,
                    level: consumed_stacks,
                    from_battle,
                    scope: TargetScope::PrimaryOnly,
                },
                facts,
                observers,
            );
            let key = match anomaly_kind {
                ArtsAnomalyKind::Burning => "reaction_burning",
                ArtsAnomalyKind::Conduct => "reaction_conduct",
                ArtsAnomalyKind::Frozen => "reaction_frozen",
                ArtsAnomalyKind::Corrupt => "reaction_corrupt",
                ArtsAnomalyKind::NaturalBurst => unreachable!(),
            };
            let hit = HitOrder::new(
                elem,
                0.8 * (1.0 + f64::from(consumed_stacks)),
                HitSkillKind::Other,
                key,
                0.0,
            );
            deal_hit_damage(world, slot, squad, &hit, DamageKind::Arts, facts, observers)
        }
    }
}

fn infliction_facts(
    facts: &mut crate::combat::operators::FactList,
    elem: Elem,
    outcome: InflictOutcome,
    primary: bool,
) {
    let new_stacks = match outcome {
        InflictOutcome::AppliedFirst => 1,
        InflictOutcome::Stacked { new_stacks } => new_stacks,
        InflictOutcome::CrossElement { .. } => 0,
    };
    facts.push(CombatFact::ArtsInflictionApplied {
        elem,
        new_stacks,
        primary,
    });
    if let InflictOutcome::CrossElement {
        prev_elem,
        consumed_stacks,
        ..
    } = outcome
    {
        facts.push(CombatFact::ArtsInflictionConsumed {
            elem: prev_elem,
            consumed_stacks,
        });
    }
}

pub fn consume_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ConsumeInflictionArgs,
    pending_facts: &mut crate::combat::operators::FactList,
    trace: Option<&mut TraceSink>,
) {
    let ConsumeInflictionArgs {
        filter,
        max_stacks,
        emit_consume_fact,
        scope,
    } = args;
    let hits_primary = !matches!(scope, TargetScope::SecondaryOnly | TargetScope::UpTo(0));
    let primary_res = if hits_primary {
        world.target.primary.consume_inflict(filter, max_stacks)
    } else {
        None
    };
    let primary_consumed = primary_res.map(|(_, c)| c).unwrap_or(0);
    let primary_elem_consumed = primary_res.map(|(e, _)| e);

    let sec_limit = match scope {
        TargetScope::PrimaryOnly => 0,
        TargetScope::SecondaryOnly | TargetScope::AllTargets => world.target.secondary_count(),
        TargetScope::UpTo(limit) => usize::from(limit.saturating_sub(1)),
    };
    let mut secondary_consumed = 0u8;
    let mut secondary_elem_consumed: Option<Elem> = None;
    if sec_limit > 0 {
        let mut consumed_targets = 0usize;
        for sec in world.target.secondaries_mut() {
            if consumed_targets >= sec_limit {
                break;
            }
            if let Some((e, c)) = sec.consume_inflict(filter, max_stacks) {
                consumed_targets += 1;
                if c > secondary_consumed {
                    secondary_consumed = c;
                    secondary_elem_consumed = Some(e);
                }
            }
        }
    }

    let highest = primary_consumed.max(secondary_consumed);
    if highest == 0 {
        return;
    }
    weapon_event(
        world,
        slot_idx,
        squad,
        WeaponEvent::ConsumeInfliction(highest),
        trace,
    );
    if emit_consume_fact && let Some(elem) = primary_elem_consumed.or(secondary_elem_consumed) {
        pending_facts.push(CombatFact::ArtsInflictionConsumed {
            elem,
            consumed_stacks: highest,
        });
    }
}

pub fn consume_arts_anomalies(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ConsumeAnomaliesArgs,
    pending_facts: &mut crate::combat::operators::FactList,
    mut trace: Option<&mut TraceSink>,
) {
    let now = world.clock.combat_ms;
    for (enabled, kind) in [
        (args.burning, ArtsAnomalyKind::Burning),
        (args.conduct, ArtsAnomalyKind::Conduct),
        (args.frozen, ArtsAnomalyKind::Frozen),
        (args.corrupt, ArtsAnomalyKind::Corrupt),
    ] {
        if !enabled {
            continue;
        }
        let consume_one = |aura: &mut crate::combat::engine::world::TargetAuraState| -> Option<u8> {
            match kind {
                ArtsAnomalyKind::Burning if aura.is_burning(now) => {
                    aura.burning_until_ms = 0;
                    Some(aura.burning_level)
                }
                ArtsAnomalyKind::Conduct if aura.is_conduct(now) => {
                    aura.conduct_until_ms = 0;
                    Some(std::mem::take(&mut aura.conduct_level).max(1))
                }
                ArtsAnomalyKind::Frozen if aura.is_frozen(now) => {
                    aura.frozen_until_ms = 0;
                    Some(aura.frozen_level)
                }
                ArtsAnomalyKind::Corrupt if aura.is_corrupt(now) => {
                    aura.corrupt_until_ms = 0;
                    Some(std::mem::take(&mut aura.corrupt_level).max(1))
                }
                _ => None,
            }
        };

        if !matches!(
            args.scope,
            TargetScope::SecondaryOnly | TargetScope::UpTo(0)
        ) && let Some(level) = consume_one(&mut world.target.primary)
        {
            match kind {
                ArtsAnomalyKind::Burning => world.target.burning = None,
                ArtsAnomalyKind::Conduct => world.buffs.retain(|b| b.stat != BuffStat::ConductOmni),
                ArtsAnomalyKind::Corrupt => {
                    if let Some(trace) = trace.as_deref_mut() {
                        trace.close_buff_span("status_corrupt", None, world.clock);
                    }
                }
                _ => {}
            }
            trigger_arts_consumed_gear(world, slot_idx, squad, (kind, level), trace.as_deref_mut());
            pending_facts.push(CombatFact::ArtsAnomalyConsumed { kind });
        }

        let sec_limit = match args.scope {
            TargetScope::PrimaryOnly => 0,
            TargetScope::SecondaryOnly | TargetScope::AllTargets => world.target.secondary_count(),
            TargetScope::UpTo(limit) => usize::from(limit.saturating_sub(1)),
        };
        if sec_limit > 0 {
            let mut max_sec_level = 0u8;
            let mut consumed_targets = 0usize;
            for secondary in world.target.secondaries_mut() {
                if consumed_targets >= sec_limit {
                    break;
                }
                if let Some(level) = consume_one(secondary) {
                    consumed_targets += 1;
                    max_sec_level = max_sec_level.max(level);
                }
            }
            if max_sec_level > 0 {
                trigger_arts_consumed_gear(
                    world,
                    slot_idx,
                    squad,
                    (kind, max_sec_level),
                    trace.as_deref_mut(),
                );
                pending_facts.push(CombatFact::ArtsAnomalyConsumed { kind });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::api::{
        ElemResMap, ResolvedRole, RoleIntent, ScenarioMode, SlotLoadoutInput, TargetInput,
    };
    use crate::combat::build::panel::compute_squad_panels;
    use crate::combat::catalog::CATALOG;
    use crate::combat::engine::world::PreCompiledSquadTemplate;
    use crate::combat::equipment::suits::CompiledSuitPassive;

    #[test]
    fn test_xiranflow_stacks_only_on_conduct_or_corrupt_consume() {
        let cat = &*CATALOG;
        let op = cat
            .operator_by_id(crate::combat::operators::OperatorId::ZhuangFangyi.as_char_id())
            .unwrap();
        let inputs = vec![SlotLoadoutInput {
            operator_id: op.id.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: op.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [1, 1, 1],
            equip_ids: [String::new(), String::new(), String::new(), String::new()],
            equip_forge: 0,
            role_intent: RoleIntent::Auto,
            weapon_locked: false,
            equip_locked: [false; 4],
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }];
        let panels = compute_squad_panels(&inputs);
        let tmpl = PreCompiledSquadTemplate::build(&inputs, &panels);
        let mut squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::PrimaryCore,
                ResolvedRole::SubCore,
                ResolvedRole::PureSupport,
                ResolvedRole::PureSupport,
            ],
        );
        squad[0].panel.suit_passive =
            CompiledSuitPassive::compile("suit_expend_spell01", &rustc_hash::FxHashMap::default());
        let target = TargetInput {
            enemy_id: "dummy_test".to_string(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
            conditions: Default::default(),
        };
        let mut w = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0);
        let mut facts = crate::combat::operators::FactList::new();
        let xiranflow_stacks = |world: &mut WorldState| -> u8 {
            let now_ms = world.clock.combat_ms;
            let sw = &mut world.active_slots_mut()[0];
            let mods = crate::combat::equipment::hooks::gear_post_buff_hit_dmg_mods(
                &crate::combat::equipment::GearHitCtx {
                    event: crate::combat::equipment::hooks::GearEvent {
                        now_ms,
                        ..Default::default()
                    },
                    hit_elem: Elem::Pulse,
                    hit_kind: HitSkillKind::Battle,
                    is_reaction: false,
                    target_break_stacks: 0,
                    cold: false,
                    weapon_stacks: 0,
                    weapon_passive:
                        &crate::combat::equipment::weapons::CompiledWeaponPassive::default(),
                    suit_passive: &squad[0].panel.suit_passive,
                },
                &mut sw.weapon_rt,
                &sw.suit_rt,
            );
            (mods.dmg_bonus / squad[0].panel.suit_passive.val1).round() as u8
        };

        // 1. Ordinary arts infliction consume must NOT grant Xiranflow stacks.
        w.target.primary.inflict_elem = Some(Elem::Pulse);
        w.target.primary.inflict_stacks = 2;
        consume_arts_infliction(
            &mut w,
            0,
            &squad,
            ConsumeInflictionArgs {
                filter: None,
                max_stacks: 0,
                emit_consume_fact: true,
                scope: TargetScope::PrimaryOnly,
            },
            &mut facts,
            None,
        );
        assert_eq!(xiranflow_stacks(&mut w), 0);

        // 2. Frozen consume must NOT grant Xiranflow stacks.
        w.target.primary.frozen_until_ms = 10_000;
        consume_arts_anomalies(
            &mut w,
            0,
            &squad,
            ConsumeAnomaliesArgs {
                frozen: true,
                ..Default::default()
            },
            &mut facts,
            None,
        );
        assert_eq!(xiranflow_stacks(&mut w), 0);

        // 3. Cross-element apply consuming 2 infliction stacks creates level-2 Corrupt.
        w.target.primary.inflict_elem = Some(Elem::Pulse);
        w.target.primary.inflict_stacks = 2;
        apply_arts_infliction(
            &mut w,
            0,
            &squad,
            ApplyInflictionArgs {
                elem: Elem::Natural,
                enh_rate: 1.0,
                duration: None,
                from_battle: false,
                scope: TargetScope::PrimaryOnly,
            },
            &mut facts,
            &mut SimObservers::none(),
        );
        assert_eq!(w.target.primary.corrupt_level, 2);
        assert_eq!(xiranflow_stacks(&mut w), 0);

        // Consuming level-2 Corrupt grants 2 Xiranflow stacks and resets corrupt_level.
        consume_arts_anomalies(
            &mut w,
            0,
            &squad,
            ConsumeAnomaliesArgs {
                corrupt: true,
                ..Default::default()
            },
            &mut facts,
            None,
        );
        assert_eq!(w.target.primary.corrupt_level, 0);
        assert_eq!(xiranflow_stacks(&mut w), 2);

        // 4. Consuming level-3 Conduct adds up to cap (3 stacks).
        trigger_forced_arts_anomaly(
            &mut w,
            0,
            &squad,
            ArtsAnomalyArgs {
                kind: ArtsAnomalyKind::Conduct,
                duration: None,
                enh_rate: 1.0,
                level: 3,
                from_battle: false,
                scope: TargetScope::PrimaryOnly,
            },
            &mut facts,
            &mut SimObservers::none(),
        );
        assert_eq!(w.target.primary.conduct_level, 3);
        consume_arts_anomalies(
            &mut w,
            0,
            &squad,
            ConsumeAnomaliesArgs {
                conduct: true,
                ..Default::default()
            },
            &mut facts,
            None,
        );
        assert_eq!(xiranflow_stacks(&mut w), 3);
    }
}
