use crate::api::{BuffTarget, Elem};
use crate::engine::damage::{BuffOrigin, upsert_buff};
use crate::engine::observers::SimSink;
use crate::engine::world::{SquadSlotStatic, WorldState};
use crate::equipment::hooks::{self, WeaponContext, WeaponEvent};
use crate::equipment::suits::CompiledSuitPassive;
use crate::equipment::{GearBuffBuf, GearExtraHits, SuitEvent};
use crate::operators::{ArtsAnomalyKind, BuffRequest, BuffStat, HitSkillKind};

#[inline]
fn flush_gear_buffs<S: SimSink>(world: &mut WorldState, buf: &GearBuffBuf, sink: &mut S) {
    for &(owner_slot, ref req) in buf {
        upsert_buff(world, owner_slot, BuffOrigin::Gear, req, sink);
    }
}

#[inline]
fn suit_event<S: SimSink>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    event: SuitEvent<'_>,
    sink: &mut S,
) {
    let gear_event = world.gear_event();
    let buffs = hooks::on_suit_event(
        slot_idx as u8,
        gear_event,
        event,
        &squad[slot_idx].panel.suit_passive,
        &mut world.active_slots_mut()[slot_idx].suit_rt,
    );
    flush_gear_buffs(world, &buffs, sink);
}

pub fn weapon_event<S: SimSink>(
    world: &mut WorldState,
    idx: usize,
    squad: &[SquadSlotStatic],
    event: WeaponEvent,
    sink: &mut S,
) {
    let panel = &squad[idx].panel;
    let weapon = panel.weapon_passive;
    let now = world.clock.combat_ms;
    if !weapon.accepts_event(
        event,
        now,
        world.active_slots().iter().map(|slot| &slot.weapon_rt),
    ) {
        return;
    }
    let sw = &mut world.active_slots_mut()[idx];
    let mut buffs = GearBuffBuf::new();
    hooks::on_weapon_event(
        WeaponContext {
            now,
            owner: idx as u8,
            cast: sw.active_cast_kind,
            weapon,
            wisdom_stance: panel.report.wisd_val >= panel.report.will_val,
            element: panel.report.element,
            elements: squad.iter().map(|member| member.panel.report.element),
        },
        event,
        &mut sw.weapon_rt,
        &mut buffs,
    );
    flush_gear_buffs(world, &buffs, sink);
}

pub fn on_skill_cast_start<S: SimSink>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    cast_kind: HitSkillKind,
    sink: &mut S,
) {
    let mut squad_suits = [(0u8, CompiledSuitPassive::default()); 4];
    for (i, member) in squad.iter().enumerate() {
        squad_suits[i] = (i as u8, member.panel.suit_passive);
    }
    suit_event(
        world,
        slot_idx,
        squad,
        SuitEvent::CastStart {
            kind: cast_kind,
            squad_suits: &squad_suits[..squad.len()],
        },
        sink,
    );
    weapon_event(world, slot_idx, squad, WeaponEvent::Cast(cast_kind), sink);
}

pub fn on_weaken_applied_gear_hooks<S: SimSink>(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    sink: &mut S,
) {
    let idx = owner_slot as usize;
    suit_event(world, idx, squad, SuitEvent::WeakenApplied, sink);
    weapon_event(world, idx, squad, WeaponEvent::Weaken, sink);
}

pub fn on_buff_applied_gear_hooks<S: SimSink>(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    req: &BuffRequest,
    sink: &mut S,
) {
    let idx = owner_slot as usize;
    suit_event(world, idx, squad, SuitEvent::BuffApplied(req.stat), sink);
    match req.stat {
        BuffStat::Vuln if req.target == BuffTarget::Enemy => weapon_event(
            world,
            idx,
            squad,
            WeaponEvent::Vulnerability(req.elem_filter),
            sink,
        ),
        BuffStat::Amp
            if req.elem_filter.matches_any_spell()
                && (0..squad.len() as u8)
                    .any(|i| i != owner_slot && req.target.applies_to_slot(owner_slot, i)) =>
        {
            weapon_event(world, idx, squad, WeaponEvent::SpellAmpToAlly, sink);
        }
        _ => {}
    }
    if req.stat == BuffStat::Amp {
        for i in 0..squad.len() {
            if req.target.applies_to_slot(owner_slot, i as u8) {
                weapon_event(
                    world,
                    i,
                    squad,
                    WeaponEvent::AmpReceived(req.elem_filter),
                    sink,
                );
            }
        }
    }
}

pub fn on_skill_sp_recovered_gear_hooks<S: SimSink>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    sink: &mut S,
) {
    suit_event(world, slot_idx, squad, SuitEvent::SkillSpRecovered, sink);
    weapon_event(world, slot_idx, squad, WeaponEvent::SkillSp, sink);
}

#[derive(Clone, Copy, Debug)]
pub struct HealProcEvent {
    pub source: Option<HitSkillKind>,
    pub recipient: u8,
    pub overhealed: bool,
    pub overflow_hp: f64,
}

pub fn on_heal_proc_gear_hooks<S: SimSink>(
    world: &mut WorldState,
    healer: usize,
    squad: &[SquadSlotStatic],
    event: HealProcEvent,
    sink: &mut S,
) {
    suit_event(
        world,
        healer,
        squad,
        SuitEvent::Healed {
            recipient: event.recipient,
            overhealed: event.overhealed,
            overflow_hp: event.overflow_hp,
        },
        sink,
    );
    if let Some(kind) = event.source {
        weapon_event(
            world,
            healer,
            squad,
            WeaponEvent::Healed {
                recipient: event.recipient,
                combo: kind == HitSkillKind::Combo,
            },
            sink,
        );
    }
}

pub fn on_slot_hp_lost_gear_hooks<S: SimSink>(
    world: &mut WorldState,
    slot: u8,
    amount: f64,
    hp_ratio: f64,
    from_enemy: bool,
    squad: &[SquadSlotStatic],
    sink: &mut S,
) {
    if amount <= 0.0 {
        return;
    }
    for i in 0..squad.len() {
        suit_event(
            world,
            i,
            squad,
            SuitEvent::SlotHpLost {
                slot,
                amount,
                hp_ratio,
                from_enemy,
            },
            sink,
        );
        weapon_event(
            world,
            i,
            squad,
            WeaponEvent::SlotHpLost {
                slot,
                hp_ratio,
                from_enemy,
            },
            sink,
        );
    }
}

pub(super) fn trigger_arts_burst_gear<S: SimSink>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
    same_elem_new_stacks: u8,
    sink: &mut S,
) {
    suit_event(
        world,
        slot,
        squad,
        SuitEvent::ArtsBurst {
            elem,
            same_elem_new_stacks,
        },
        sink,
    );
    weapon_event(world, slot, squad, WeaponEvent::Burst(elem), sink);
}

pub fn trigger_arts_anomaly_gear<S: SimSink>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    kind: ArtsAnomalyKind,
    from_battle: bool,
    sink: &mut S,
) {
    suit_event(
        world,
        slot,
        squad,
        SuitEvent::ArtsAnomalyApplied(kind),
        sink,
    );
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::Anomaly(kind, from_battle),
        sink,
    );
    for i in 0..squad.len() {
        weapon_event(
            world,
            i,
            squad,
            WeaponEvent::FieldAnomaly(kind, i == slot),
            sink,
        );
    }
}

pub fn trigger_arts_consumed_gear<S: SimSink>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    consumed: (ArtsAnomalyKind, u8),
    sink: &mut S,
) {
    suit_event(
        world,
        slot,
        squad,
        SuitEvent::ArtsConsumed {
            kind: consumed.0,
            levels: consumed.1,
        },
        sink,
    );
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::ConsumeAnomaly(consumed.0),
        sink,
    );
}

pub fn apply_break_stacks<S: SimSink>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    count: u8,
    from_battle: bool,
    sink: &mut S,
) {
    let before = world.target.break_stacks;
    let new_stacks = (before + count).min(4);
    world.target.break_stacks = new_stacks;
    if before == new_stacks {
        return;
    }
    suit_event(
        world,
        slot,
        squad,
        SuitEvent::PhysBreakApplied { new_stacks },
        sink,
    );
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::Break {
            first: before == 0,
            from_battle,
        },
        sink,
    );
}

pub(super) fn trigger_phys_break_consumed_gear<S: SimSink>(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    consumed: u8,
    enhanced: bool,
    sink: &mut S,
) {
    suit_event(
        world,
        slot,
        squad,
        SuitEvent::PhysBreakConsumed { consumed, enhanced },
        sink,
    );
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::ConsumeBreak(consumed),
        sink,
    );
}

pub(super) fn collect_phys_anomaly_extra_hits(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
) -> GearExtraHits {
    let now_ms = world.clock.combat_ms;
    let panel = &squad[slot_idx].panel;
    hooks::on_phys_anomaly_extra_hits(
        now_ms,
        &panel.weapon_passive,
        &panel.suit_passive,
        &mut world.active_slots_mut()[slot_idx].suit_rt,
    )
}
