use crate::api::Elem;
use crate::engine::damage::{DamageKind, deal_hit_damage};
use crate::engine::observers::SimSink;
use crate::engine::types::HitOrder;
use crate::engine::world::{SquadSlotStatic, WorldState};
use crate::rules::{
    ArtsAnomalyKind, AttachmentConsumeOn, BattleEvent, BuffConsumeOn, BuffStat, EventKind,
    EventPhase, HitSkillKind, PhysAnomalyKind,
};

use super::arts::arts_anomaly_enhance;
use super::procs::{
    EventList, SyncEventDispatcher, apply_break_stacks, dispatch_arts_consumed_sync,
    dispatch_break_consumed_sync, make_header,
};

#[derive(Clone, Copy, Debug)]
pub struct PhysAnomalyArgs {
    pub kind: PhysAnomalyKind,
    pub applied_cc: bool,
    pub force_control: bool,
    pub from_battle: bool,
    pub crush_mult_scale: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn apply_phys_anomaly<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: PhysAnomalyArgs,
    dispatcher: &mut D,
    pending_events: &mut EventList,
    sink: &mut S,
) -> f64 {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let program_index = sink.source().program_index;
    let enh = arts_anomaly_enhance(world.runtime_arts_intensity(slot_idx, squad));

    // BeforeHit gear listeners triggered on any physical anomaly (e.g. SunderingSteel).
    let mut pre_ev = BattleEvent::simple(
        make_header(world, Some(slot_u8), EventPhase::BeforeHit, program_index),
        EventKind::PhysAnomalyApplied,
    );
    pre_ev.phys_kind = Some(args.kind);
    dispatcher.dispatch_sync(world, EventPhase::BeforeHit, pre_ev, pending_events, sink);

    let applied_cc = args.applied_cc
        && args.kind == PhysAnomalyKind::Break
        && (args.force_control || world.target.break_stacks > 0);
    if applied_cc {
        pending_events.push(BattleEvent::simple(
            make_header(
                world,
                Some(slot_u8),
                EventPhase::DeferredReaction,
                program_index,
            ),
            EventKind::TargetControlApplied,
        ));
    }

    let mut total_dmg = 0.0;

    // 1. Shatter if target is Frozen.
    if world.target.primary.is_frozen(now) {
        let level = world.target.primary.frozen_level;
        world.target.primary.frozen_until_ms = 0;
        dispatch_arts_consumed_sync(
            world,
            slot_idx,
            ArtsAnomalyKind::Frozen,
            level,
            dispatcher,
            pending_events,
            sink,
        );
        let hdr = make_header(
            world,
            Some(slot_u8),
            EventPhase::DeferredReaction,
            program_index,
        );
        let mut aev = BattleEvent::simple(hdr, EventKind::ArtsAnomalyConsumed);
        aev.arts_kind = Some(ArtsAnomalyKind::Frozen);
        aev.count = level;
        pending_events.push(aev);
        pending_events.push(BattleEvent::simple(hdr, EventKind::Shattered));

        let shatter_hit = HitOrder::new(
            Elem::Physical,
            1.2 * (1.0 + f64::from(level)),
            HitSkillKind::Other,
            "reaction_shatter",
            0.0,
        );
        total_dmg += deal_hit_damage(
            world,
            slot_idx,
            squad,
            &shatter_hit,
            DamageKind::Arts,
            dispatcher,
            pending_events,
            sink,
        );
    }

    // Attachment bonuses count before the anomaly consumes them.
    let had_phys_vuln = world.target_vuln_elem_mask() & (1 << Elem::Physical.idx()) != 0
        || world.target.attachments.iter().any(|a| {
            a.status_taken
                .is_some_and(|(filter, _)| filter.matches(Elem::Physical))
        });

    let emit_after_hit_and_deferred = |world: &mut WorldState,
                                       dispatcher: &mut D,
                                       pending_events: &mut EventList,
                                       sink: &mut S,
                                       phys_kind: PhysAnomalyKind,
                                       new_break: u8,
                                       consumed_break: u8| {
        let mut def_ev = BattleEvent::simple(
            make_header(
                world,
                Some(slot_u8),
                EventPhase::DeferredReaction,
                program_index,
            ),
            EventKind::PhysAnomalyApplied,
        );
        def_ev.phys_kind = Some(phys_kind);
        def_ev.count = new_break;
        def_ev.secondary_count = consumed_break;
        def_ev.flag_b = applied_cc;
        pending_events.push(def_ev);

        // ImmediateReaction listeners (e.g., live gravity vulnerability recalc)
        let mut imm_ev = def_ev;
        imm_ev.header.phase = EventPhase::ImmediateReaction;
        dispatcher.dispatch_sync(
            world,
            EventPhase::ImmediateReaction,
            imm_ev,
            pending_events,
            sink,
        );

        // AfterHit extra physical anomaly hits (e.g., Valiant, Swordmancer)
        let mut after_ev = def_ev;
        after_ev.header.phase = EventPhase::AfterHit;
        dispatcher.dispatch_sync(world, EventPhase::AfterHit, after_ev, pending_events, sink);
    };

    // 3. 0-Break enemy hit by ANY physical anomaly enters 1 stack Break.
    if args.kind == PhysAnomalyKind::Break || world.target.break_stacks == 0 {
        if applied_cc {
            let intensity = world.runtime_arts_intensity(slot_idx, squad);
            let hit = HitOrder::new(
                Elem::Physical,
                1.2,
                HitSkillKind::Other,
                "reaction_lift_knockdown",
                10.0 * (1.0 + intensity * 0.005),
            );
            total_dmg += deal_physical_reaction(
                world,
                slot_idx,
                squad,
                PhysAnomalyKind::Break,
                hit,
                dispatcher,
                pending_events,
                sink,
            );
        }
        consume_phys_anomaly_attachments(world, slot_u8, program_index, pending_events);
        apply_break_stacks(
            world,
            slot_idx,
            1,
            args.from_battle,
            dispatcher,
            pending_events,
            sink,
        );
        let new_stacks = world.target.break_stacks;
        emit_after_hit_and_deferred(
            world,
            dispatcher,
            pending_events,
            sink,
            PhysAnomalyKind::Break,
            new_stacks,
            0,
        );
        return total_dmg;
    }

    // 4. Consuming existing Break stacks (`Crush` or `Fracture`).
    let consumed = world.target.break_stacks.max(1);
    world.target.break_stacks = 0;

    let has_sp = world.target.stagger_until_ms > now || had_phys_vuln;
    dispatch_break_consumed_sync(
        world,
        slot_idx,
        consumed,
        has_sp,
        dispatcher,
        pending_events,
        sink,
    );

    if args.kind == PhysAnomalyKind::Fracture {
        world.active_slots_mut()[slot_idx].stats.anomaly_procs += 1;
        world.target.fracture_until_ms = now + 6_000 * (u64::from(consumed) + 1);
        world.target.fracture_vuln = (0.12 + 0.04 * ((consumed - 1) as f64)) * (1.0 + enh);
        let frac_hit = HitOrder::new(
            Elem::Physical,
            0.5 * (1.0 + consumed as f64),
            HitSkillKind::Other,
            "reaction_fracture",
            0.0,
        );
        total_dmg += deal_physical_reaction(
            world,
            slot_idx,
            squad,
            PhysAnomalyKind::Fracture,
            frac_hit,
            dispatcher,
            pending_events,
            sink,
        );
        consume_phys_anomaly_attachments(world, slot_u8, program_index, pending_events);
        emit_after_hit_and_deferred(
            world,
            dispatcher,
            pending_events,
            sink,
            PhysAnomalyKind::Fracture,
            0,
            consumed,
        );
        return total_dmg;
    }

    // Crush
    let mut crush_ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot_u8),
            EventPhase::ImmediateReaction,
            program_index,
        ),
        EventKind::CrushTriggered,
    );
    crush_ev.secondary_count = consumed;
    dispatcher.dispatch_sync(
        world,
        EventPhase::ImmediateReaction,
        crush_ev,
        pending_events,
        sink,
    );

    let crush_m = 1.5 * (1.0 + consumed as f64) * args.crush_mult_scale.max(0.1);
    let crush_hit = HitOrder::new(
        Elem::Physical,
        crush_m,
        HitSkillKind::Other,
        "reaction_crush",
        0.0,
    );
    total_dmg += deal_physical_reaction(
        world,
        slot_idx,
        squad,
        PhysAnomalyKind::Crush,
        crush_hit,
        dispatcher,
        pending_events,
        sink,
    );
    consume_phys_anomaly_attachments(world, slot_u8, program_index, pending_events);
    emit_after_hit_and_deferred(
        world,
        dispatcher,
        pending_events,
        sink,
        PhysAnomalyKind::Crush,
        0,
        consumed,
    );
    total_dmg
}

fn consume_phys_anomaly_attachments(
    world: &mut WorldState,
    consumer_slot: u8,
    program_index: Option<usize>,
    pending_events: &mut EventList,
) {
    while let Some(att) = world
        .target
        .attachments
        .iter()
        .find(|att| att.consume_on == AttachmentConsumeOn::PhysAnomaly)
    {
        if let Some(ev) = world.consume_target_attachment(att.key, consumer_slot, program_index) {
            pending_events.push(ev);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn deal_physical_reaction<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    kind: PhysAnomalyKind,
    mut hit: HitOrder,
    dispatcher: &mut D,
    pending_events: &mut EventList,
    sink: &mut S,
) -> f64 {
    if kind == PhysAnomalyKind::Crush {
        hit.mult *= take_crush_scale(world);
    }
    deal_hit_damage(
        world,
        slot_idx,
        squad,
        &hit,
        DamageKind::Physical,
        dispatcher,
        pending_events,
        sink,
    )
}

fn take_crush_scale(world: &mut WorldState) -> f64 {
    let now = world.clock.combat_ms;
    let mut extra_crush_scale = 1.0_f64;
    let mut had_crush_scale = false;
    for b in &world.buffs {
        if b.expires_combat_ms > now && b.stat == BuffStat::CrushScale {
            extra_crush_scale = extra_crush_scale.max(b.value);
            had_crush_scale = true;
        }
    }
    if had_crush_scale {
        world
            .buffs
            .retain(|b| b.consume_on != BuffConsumeOn::NextCrush);
    }

    extra_crush_scale
}
