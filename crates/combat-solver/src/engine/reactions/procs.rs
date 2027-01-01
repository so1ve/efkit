use smallvec::SmallVec;

use crate::api::{BuffTarget, Elem};
use crate::engine::observers::SimSink;
use crate::engine::types::BuffRequest;
use crate::engine::world::{SquadSlotStatic, WorldState};
use crate::rules::{
    ArtsAnomalyKind, BattleEvent, BuffStat, EventHeader, EventKind, EventPhase, HitSkillKind,
};

pub type EventList = SmallVec<[BattleEvent; 8]>;

/// Synchronous event dispatch bridge allowing `damage/` and `reactions/` to trigger
/// `BeforeCast`, `BeforeHit`, `ImmediateReaction`, and `AfterHit` IR listeners directly.
pub trait SyncEventDispatcher {
    fn dispatch_sync<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        phase: EventPhase,
        event: BattleEvent,
        deferred: &mut EventList,
        sink: &mut S,
    );
}

#[cfg(test)]
#[derive(Clone, Copy, Default)]
pub struct NoopDispatcher;

#[cfg(test)]
impl SyncEventDispatcher for NoopDispatcher {
    fn dispatch_sync<S: SimSink>(
        &mut self,
        _world: &mut WorldState,
        _phase: EventPhase,
        _event: BattleEvent,
        _deferred: &mut EventList,
        _sink: &mut S,
    ) {
    }
}

#[inline]
pub fn make_header(
    world: &WorldState,
    actor: Option<u8>,
    phase: EventPhase,
    program_index: Option<usize>,
) -> EventHeader {
    EventHeader {
        actor,
        instigator: actor,
        controller: world.current_controller_slot(),
        phase,
        program_index,
    }
}

pub fn dispatch_skill_cast_start<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot_idx: usize,
    cast_kind: HitSkillKind,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let mut ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot_idx as u8),
            EventPhase::BeforeCast,
            sink.source().program_index,
        ),
        EventKind::CastStarted,
    );
    ev.skill_kind = Some(cast_kind);
    dispatcher.dispatch_sync(world, EventPhase::BeforeCast, ev, deferred, sink);
}

pub fn dispatch_buff_applied<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    req: &BuffRequest,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let program_index = sink.source().program_index;
    let hdr = make_header(
        world,
        Some(owner_slot),
        EventPhase::ImmediateReaction,
        program_index,
    );
    let mut ev = BattleEvent::simple(hdr, EventKind::BuffApplied);
    ev.buff_stat = Some(req.stat);
    ev.elem_filter = Some(req.elem_filter);
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, ev, deferred, sink);

    match req.stat {
        BuffStat::Vuln if req.target == BuffTarget::Enemy => {
            let mut vev = BattleEvent::simple(hdr, EventKind::VulnerabilityApplied);
            vev.elem_filter = Some(req.elem_filter);
            dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, vev, deferred, sink);
        }
        BuffStat::Amp
            if req.elem_filter.matches_any_spell()
                && (0..squad.len() as u8)
                    .any(|i| i != owner_slot && req.target.applies_to_slot(owner_slot, i)) =>
        {
            let aev = BattleEvent::simple(hdr, EventKind::SpellAmpToAlly);
            dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, aev, deferred, sink);
        }
        _ => {}
    }

    if req.stat == BuffStat::Amp {
        for i in 0..squad.len() {
            if req.target.applies_to_slot(owner_slot, i as u8) {
                let mut rev = BattleEvent::simple(hdr, EventKind::AmpReceived);
                rev.recipient_slot = Some(i as u8);
                rev.elem_filter = Some(req.elem_filter);
                dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, rev, deferred, sink);
            }
        }
    }
}

pub fn dispatch_arts_burst_sync<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    elem: Elem,
    same_elem_new_stacks: u8,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let mut ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot as u8),
            EventPhase::ImmediateReaction,
            sink.source().program_index,
        ),
        EventKind::SpellBurstTriggered,
    );
    ev.elem = Some(elem);
    ev.count = same_elem_new_stacks;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, ev, deferred, sink);
}

#[allow(clippy::too_many_arguments)]
pub fn dispatch_arts_anomaly_sync<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    kind: ArtsAnomalyKind,
    from_battle: bool,
    primary: bool,
    levels: u8,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let hdr = make_header(
        world,
        Some(slot as u8),
        EventPhase::ImmediateReaction,
        sink.source().program_index,
    );
    let mut ev = BattleEvent::simple(hdr, EventKind::ArtsAnomalyApplied);
    ev.arts_kind = Some(kind);
    ev.count = levels;
    ev.flag_a = primary;
    ev.flag_b = from_battle;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, ev, deferred, sink);

    let mut fev = BattleEvent::simple(hdr, EventKind::FieldAnomalyApplied);
    fev.arts_kind = Some(kind);
    fev.flag_b = from_battle;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, fev, deferred, sink);
}

pub fn dispatch_arts_consumed_sync<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    kind: ArtsAnomalyKind,
    levels: u8,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let mut ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot as u8),
            EventPhase::ImmediateReaction,
            sink.source().program_index,
        ),
        EventKind::ArtsAnomalyConsumed,
    );
    ev.arts_kind = Some(kind);
    ev.count = levels;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, ev, deferred, sink);
}

pub fn apply_break_stacks<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    count: u8,
    from_battle: bool,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let before = world.target.break_stacks;
    let new_stacks = (before + count).min(4);
    world.target.break_stacks = new_stacks;
    if before == new_stacks {
        return;
    }
    let mut ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot as u8),
            EventPhase::ImmediateReaction,
            sink.source().program_index,
        ),
        EventKind::BreakStacksApplied,
    );
    ev.count = new_stacks;
    ev.flag_a = before == 0;
    ev.flag_b = from_battle;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, ev, deferred, sink);
}

pub fn dispatch_break_consumed_sync<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot: usize,
    consumed: u8,
    enhanced: bool,
    dispatcher: &mut D,
    deferred: &mut EventList,
    sink: &mut S,
) {
    let mut ev = BattleEvent::simple(
        make_header(
            world,
            Some(slot as u8),
            EventPhase::ImmediateReaction,
            sink.source().program_index,
        ),
        EventKind::BreakStacksConsumed,
    );
    ev.secondary_count = consumed;
    ev.flag_a = enhanced;
    dispatcher.dispatch_sync(world, EventPhase::ImmediateReaction, ev, deferred, sink);
}
