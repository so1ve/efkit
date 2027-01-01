use crate::api::Elem;
use crate::engine::damage::{DamageKind, deal_hit_damage};
use crate::engine::observers::{SimSink, StatusChangeKind};
use crate::engine::types::HitOrder;
use crate::engine::world::{Burning, InflictOutcome, SquadSlotStatic, TargetAuraState, WorldState};
use crate::rules::{
    ArtsAnomalyKind, BattleEvent, BuffStat, EventKind, EventPhase, HitSkillKind, TargetScope,
};

use super::procs::{
    EventList, SyncEventDispatcher, dispatch_arts_anomaly_sync, dispatch_arts_burst_sync,
    dispatch_arts_consumed_sync, make_header,
};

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

fn spell_burst<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    burst: (Elem, u8, f64),
    dispatcher: &mut D,
    events: &mut EventList,
    sink: &mut S,
) -> f64 {
    let (elem, stacks, rate) = burst;
    dispatch_arts_burst_sync(world, slot, elem, stacks, dispatcher, events, sink);
    let mut bev = BattleEvent::simple(
        make_header(
            world,
            Some(slot as u8),
            EventPhase::DeferredReaction,
            sink.source().program_index,
        ),
        EventKind::SpellBurstTriggered,
    );
    bev.elem = Some(elem);
    bev.count = stacks;
    events.push(bev);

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
    deal_hit_damage(
        world,
        slot,
        squad,
        &hit,
        DamageKind::Arts,
        dispatcher,
        events,
        sink,
    )
}

fn push_anomaly_deferred(
    world: &WorldState,
    events: &mut EventList,
    source_slot: u8,
    kind: ArtsAnomalyKind,
    levels: u8,
    primary: bool,
    program_index: Option<usize>,
) {
    let hdr = make_header(
        world,
        Some(source_slot),
        EventPhase::DeferredReaction,
        program_index,
    );
    if kind == ArtsAnomalyKind::Frozen {
        events.push(BattleEvent::simple(hdr, EventKind::TargetControlApplied));
    }
    let mut ev = BattleEvent::simple(hdr, EventKind::ArtsAnomalyApplied);
    ev.arts_kind = Some(kind);
    ev.count = levels;
    ev.flag_a = primary;
    events.push(ev);
}

#[allow(clippy::too_many_arguments)]
fn apply_status<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    args: ArtsAnomalyArgs,
    dispatcher: &mut D,
    events: &mut EventList,
    sink: &mut S,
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
            target.burning = Some(burning);
            sink.remember_burning();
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
            sink.status(
                world.clock,
                squad[slot].slot,
                StatusChangeKind::CorrosionApplied {
                    until: target.primary.corrupt_until_ms,
                    initial_shred: target.corrupt_initial,
                },
            );
        }
        ArtsAnomalyKind::Frozen => {}
        ArtsAnomalyKind::NaturalBurst => unreachable!(),
    }
    world.active_slots_mut()[slot].stats.anomaly_procs += 1;
    dispatch_arts_anomaly_sync(
        world,
        slot,
        kind,
        args.from_battle,
        true,
        level,
        dispatcher,
        events,
        sink,
    );
    push_anomaly_deferred(
        world,
        events,
        source_slot,
        kind,
        level,
        true,
        sink.source().program_index,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn trigger_forced_arts_anomaly<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    args: ArtsAnomalyArgs,
    dispatcher: &mut D,
    events: &mut EventList,
    sink: &mut S,
) {
    if args.scope == TargetScope::SecondaryOnly {
        if !world.target.secondaries().is_empty() {
            if args.kind == ArtsAnomalyKind::NaturalBurst {
                dispatch_arts_burst_sync(world, slot, Elem::Natural, 0, dispatcher, events, sink);
            } else {
                let now = world.clock.combat_ms;
                for secondary in world.target.secondaries_mut() {
                    secondary.apply_anomaly(args.kind, now, args.level, args.duration);
                }
                dispatch_arts_anomaly_sync(
                    world,
                    slot,
                    args.kind,
                    args.from_battle,
                    false,
                    args.level,
                    dispatcher,
                    events,
                    sink,
                );
            }
        }
    } else if args.kind == ArtsAnomalyKind::NaturalBurst {
        spell_burst(
            world,
            slot,
            squad,
            (Elem::Natural, 0, args.enh_rate),
            dispatcher,
            events,
            sink,
        );
    } else {
        apply_status(world, slot, squad, args, dispatcher, events, sink);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_arts_infliction<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    args: ApplyInflictionArgs,
    dispatcher: &mut D,
    events: &mut EventList,
    sink: &mut S,
) -> f64 {
    let ApplyInflictionArgs {
        elem,
        from_battle,
        scope,
        duration,
        enh_rate,
    } = args;
    let now = world.clock.combat_ms;
    let program_index = sink.source().program_index;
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

    // ImmediateReaction infliction event for gear passives (count = targets holding `elem`).
    let mut count = u8::from(world.target.primary.active_inflict_elem() == Some(elem));
    for sec in world.target.secondaries() {
        if sec.active_inflict_elem() == Some(elem) {
            count += 1;
        }
    }
    let mut inf_sync = BattleEvent::simple(
        make_header(
            world,
            Some(slot as u8),
            EventPhase::ImmediateReaction,
            program_index,
        ),
        EventKind::ArtsInflictionApplied,
    );
    inf_sync.elem = Some(elem);
    inf_sync.count = count;
    inf_sync.flag_a = hits_primary;
    inf_sync.flag_b = from_battle;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, inf_sync, events, sink);

    for secondary in distinct_sec_outcomes[..distinct_sec_len]
        .iter()
        .flatten()
        .copied()
    {
        push_infliction_deferred(
            world,
            events,
            slot as u8,
            elem,
            secondary,
            false,
            program_index,
        );
        match secondary {
            InflictOutcome::CrossElement {
                prev_elem,
                anomaly_kind,
                consumed_stacks,
            } => {
                let mut cev = BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot as u8),
                        EventPhase::ImmediateReaction,
                        program_index,
                    ),
                    EventKind::ArtsInflictionConsumed,
                );
                cev.elem = Some(prev_elem);
                cev.secondary_count = consumed_stacks;
                dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, cev, events, sink);
                dispatch_arts_anomaly_sync(
                    world,
                    slot,
                    anomaly_kind,
                    from_battle,
                    false,
                    consumed_stacks,
                    dispatcher,
                    events,
                    sink,
                );
                push_anomaly_deferred(
                    world,
                    events,
                    slot as u8,
                    anomaly_kind,
                    consumed_stacks,
                    false,
                    program_index,
                );
            }
            InflictOutcome::Stacked { new_stacks } => {
                let mut bev = BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot as u8),
                        EventPhase::DeferredReaction,
                        program_index,
                    ),
                    EventKind::SpellBurstTriggered,
                );
                bev.elem = Some(elem);
                bev.count = new_stacks;
                events.push(bev);
                dispatch_arts_burst_sync(world, slot, elem, new_stacks, dispatcher, events, sink);
            }
            InflictOutcome::AppliedFirst => {}
        }
    }

    let Some(primary) = primary else {
        return 0.0;
    };
    push_infliction_deferred(
        world,
        events,
        slot as u8,
        elem,
        primary,
        true,
        program_index,
    );
    match primary {
        InflictOutcome::AppliedFirst => 0.0,
        InflictOutcome::Stacked { new_stacks } => spell_burst(
            world,
            slot,
            squad,
            (elem, new_stacks, 1.0),
            dispatcher,
            events,
            sink,
        ),
        InflictOutcome::CrossElement {
            prev_elem,
            consumed_stacks,
            anomaly_kind,
        } => {
            let mut cev = BattleEvent::simple(
                make_header(
                    world,
                    Some(slot as u8),
                    EventPhase::ImmediateReaction,
                    program_index,
                ),
                EventKind::ArtsInflictionConsumed,
            );
            cev.elem = Some(prev_elem);
            cev.secondary_count = consumed_stacks;
            dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, cev, events, sink);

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
                dispatcher,
                events,
                sink,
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
            deal_hit_damage(
                world,
                slot,
                squad,
                &hit,
                DamageKind::Arts,
                dispatcher,
                events,
                sink,
            )
        }
    }
}

fn push_infliction_deferred(
    world: &WorldState,
    events: &mut EventList,
    slot: u8,
    elem: Elem,
    outcome: InflictOutcome,
    primary: bool,
    program_index: Option<usize>,
) {
    let hdr = make_header(
        world,
        Some(slot),
        EventPhase::DeferredReaction,
        program_index,
    );
    let new_stacks = match outcome {
        InflictOutcome::AppliedFirst => 1,
        InflictOutcome::Stacked { new_stacks } => new_stacks,
        InflictOutcome::CrossElement { .. } => 0,
    };
    let mut ev = BattleEvent::simple(hdr, EventKind::ArtsInflictionApplied);
    ev.elem = Some(elem);
    ev.count = new_stacks;
    ev.flag_a = primary;
    events.push(ev);
    if let InflictOutcome::CrossElement {
        prev_elem,
        consumed_stacks,
        ..
    } = outcome
    {
        let mut cev = BattleEvent::simple(hdr, EventKind::ArtsInflictionConsumed);
        cev.elem = Some(prev_elem);
        cev.secondary_count = consumed_stacks;
        events.push(cev);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn consume_arts_infliction<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot_idx: usize,
    args: ConsumeInflictionArgs,
    dispatcher: &mut D,
    pending_events: &mut EventList,
    sink: &mut S,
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
    let elem = primary_elem_consumed.or(secondary_elem_consumed);
    let program_index = sink.source().program_index;
    let mut sync_ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot_idx as u8),
            EventPhase::ImmediateReaction,
            program_index,
        ),
        EventKind::ArtsInflictionConsumed,
    );
    sync_ev.elem = elem;
    sync_ev.secondary_count = highest;
    dispatcher.dispatch_sync(
        world,
        EventPhase::ImmediateReaction,
        sync_ev,
        pending_events,
        sink,
    );

    if emit_consume_fact && elem.is_some() {
        let mut def_ev = BattleEvent::simple(
            make_header(
                world,
                Some(slot_idx as u8),
                EventPhase::DeferredReaction,
                program_index,
            ),
            EventKind::ArtsInflictionConsumed,
        );
        def_ev.elem = elem;
        def_ev.secondary_count = highest;
        pending_events.push(def_ev);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn consume_arts_anomalies<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ConsumeAnomaliesArgs,
    dispatcher: &mut D,
    pending_events: &mut EventList,
    sink: &mut S,
) {
    let now = world.clock.combat_ms;
    let program_index = sink.source().program_index;
    for (enabled, kind) in [
        (args.burning, ArtsAnomalyKind::Burning),
        (args.conduct, ArtsAnomalyKind::Conduct),
        (args.frozen, ArtsAnomalyKind::Frozen),
        (args.corrupt, ArtsAnomalyKind::Corrupt),
    ] {
        if !enabled {
            continue;
        }
        let consume_one = |aura: &mut TargetAuraState| -> Option<u8> {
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
                    sink.status(
                        world.clock,
                        squad[slot_idx].slot,
                        StatusChangeKind::CorrosionCleared,
                    );
                }
                _ => {}
            }
            dispatch_arts_consumed_sync(
                world,
                slot_idx,
                kind,
                level,
                dispatcher,
                pending_events,
                sink,
            );
            let mut ev = BattleEvent::simple(
                make_header(
                    world,
                    Some(slot_idx as u8),
                    EventPhase::DeferredReaction,
                    program_index,
                ),
                EventKind::ArtsAnomalyConsumed,
            );
            ev.arts_kind = Some(kind);
            ev.count = level;
            pending_events.push(ev);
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
                dispatch_arts_consumed_sync(
                    world,
                    slot_idx,
                    kind,
                    max_sec_level,
                    dispatcher,
                    pending_events,
                    sink,
                );
                let mut ev = BattleEvent::simple(
                    make_header(
                        world,
                        Some(slot_idx as u8),
                        EventPhase::DeferredReaction,
                        program_index,
                    ),
                    EventKind::ArtsAnomalyConsumed,
                );
                ev.arts_kind = Some(kind);
                ev.count = max_sec_level;
                pending_events.push(ev);
            }
        }
    }
}
