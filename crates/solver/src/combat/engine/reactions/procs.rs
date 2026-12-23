use crate::combat::api::Elem;
use crate::combat::engine::damage::{BuffOrigin, upsert_buff};
use crate::combat::engine::observers::TraceSink;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::hooks::{self, WeaponContext, WeaponEvent};
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::equipment::{
    GearArtsAnomalyCtx, GearArtsBurstCtx, GearArtsConsumedCtx, GearBuffAppliedCtx, GearBuffBuf,
    GearCastStartCtx, GearExtraHits, GearHealCtx,
};
use crate::combat::operators::{
    ArtsAnomalyKind, BuffRequest, BuffStat, BuffTarget, HitSkillKind, StatusEffectKind,
};

#[inline]
fn flush_gear_buffs(world: &mut WorldState, buf: &GearBuffBuf, mut trace: Option<&mut TraceSink>) {
    for (owner_slot, req) in buf.iter() {
        upsert_buff(
            world,
            owner_slot,
            BuffOrigin::Gear,
            req,
            trace.as_deref_mut(),
        );
    }
}

pub fn weapon_event(
    world: &mut WorldState,
    idx: usize,
    squad: &[SquadSlotStatic],
    event: WeaponEvent,
    trace: Option<&mut TraceSink>,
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
    let mut buffs = GearBuffBuf::default();
    hooks::trigger_weapon(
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
    flush_gear_buffs(world, &buffs, trace);
}

pub fn on_skill_cast_start(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    cast_kind: HitSkillKind,
    mut trace: Option<&mut TraceSink>,
) {
    let mut squad_suits = [(0u8, CompiledSuitPassive::default()); 4];
    for (i, member) in squad.iter().enumerate() {
        squad_suits[i] = (i as u8, member.panel.suit_passive);
    }
    let ctx = GearCastStartCtx {
        event: world.gear_event(),
        caster_slot: slot_idx as u8,
        cast_kind,
        suit_passive: &squad[slot_idx].panel.suit_passive,
        squad_suits: &squad_suits[..squad.len()],
    };
    let buffs = hooks::on_skill_cast_start(&ctx, &mut world.active_slots_mut()[slot_idx].suit_rt);
    flush_gear_buffs(world, &buffs, trace.as_deref_mut());
    weapon_event(world, slot_idx, squad, WeaponEvent::Cast(cast_kind), trace);
}

pub fn on_status_effect_gear_hooks(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    kind: StatusEffectKind,
    mut trace: Option<&mut TraceSink>,
) {
    let idx = owner_slot as usize;
    let buffs = hooks::on_status_effect(owner_slot, kind, &squad[idx].panel.suit_passive);
    flush_gear_buffs(world, &buffs, trace.as_deref_mut());
    if kind == StatusEffectKind::Weaken {
        weapon_event(world, idx, squad, WeaponEvent::Weaken, trace);
    }
}

pub fn on_buff_applied_gear_hooks(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    req: &BuffRequest,
    mut trace: Option<&mut TraceSink>,
) {
    let idx = owner_slot as usize;
    let ctx = GearBuffAppliedCtx {
        owner_slot,
        req,
        suit_passive: &squad[idx].panel.suit_passive,
    };
    let buffs = hooks::on_buff_applied(&ctx);
    flush_gear_buffs(world, &buffs, trace.as_deref_mut());
    match req.stat {
        BuffStat::Vuln if req.target == BuffTarget::Enemy => weapon_event(
            world,
            idx,
            squad,
            WeaponEvent::Vulnerability(req.elem_filter),
            trace.as_deref_mut(),
        ),
        BuffStat::Amp
            if req.elem_filter.matches_any_spell()
                && (0..squad.len() as u8)
                    .any(|i| i != owner_slot && req.target.applies_to_slot(owner_slot, i)) =>
        {
            weapon_event(
                world,
                idx,
                squad,
                WeaponEvent::SpellAmpToAlly,
                trace.as_deref_mut(),
            );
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
                    trace.as_deref_mut(),
                );
            }
        }
    }
}

pub fn on_skill_sp_recovered_gear_hooks(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    mut trace: Option<&mut TraceSink>,
) {
    let buffs = hooks::on_skill_sp_recovered(slot_idx as u8, &squad[slot_idx].panel.suit_passive);
    flush_gear_buffs(world, &buffs, trace.as_deref_mut());
    weapon_event(world, slot_idx, squad, WeaponEvent::SkillSp, trace);
}

pub fn on_heal_proc_gear_hooks(
    world: &mut WorldState,
    healer: usize,
    squad: &[SquadSlotStatic],
    source: Option<HitSkillKind>,
    recipient: u8,
    mut trace: Option<&mut TraceSink>,
) {
    let ctx = GearHealCtx {
        event: world.gear_event(),
        healer_slot: healer as u8,
        recipient,
        suit_passive: &squad[healer].panel.suit_passive,
    };
    flush_gear_buffs(world, &hooks::on_heal_proc(&ctx), trace.as_deref_mut());
    if let Some(kind) = source {
        weapon_event(
            world,
            healer,
            squad,
            WeaponEvent::Healed {
                recipient,
                combo: kind == HitSkillKind::Combo,
            },
            trace,
        );
    }
}

pub(super) fn trigger_arts_burst_gear(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
    same_elem_new_stacks: u8,
    mut trace: Option<&mut TraceSink>,
) {
    let ctx = GearArtsBurstCtx {
        event: world.gear_event(),
        owner_slot: slot as u8,
        elem,
        same_elem_new_stacks,
        suit_passive: &squad[slot].panel.suit_passive,
    };
    let buffs = hooks::on_arts_burst(&ctx, &mut world.active_slots_mut()[slot].suit_rt);
    flush_gear_buffs(world, &buffs, trace.as_deref_mut());
    weapon_event(world, slot, squad, WeaponEvent::Burst(elem), trace);
}

pub fn trigger_arts_anomaly_gear(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    kind: ArtsAnomalyKind,
    from_battle: bool,
    mut trace: Option<&mut TraceSink>,
) {
    let ctx = GearArtsAnomalyCtx {
        owner_slot: slot as u8,
        kind,
        suit_passive: &squad[slot].panel.suit_passive,
    };
    flush_gear_buffs(
        world,
        &hooks::on_arts_anomaly_applied(&ctx),
        trace.as_deref_mut(),
    );
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::Anomaly(kind, from_battle),
        trace.as_deref_mut(),
    );
    for i in 0..squad.len() {
        weapon_event(
            world,
            i,
            squad,
            WeaponEvent::FieldAnomaly(kind, i == slot),
            trace.as_deref_mut(),
        );
    }
}

pub fn trigger_arts_consumed_gear(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    consumed: (ArtsAnomalyKind, u8),
    trace: Option<&mut TraceSink>,
) {
    let ctx = GearArtsConsumedCtx {
        event: world.gear_event(),
        consumed_anomaly: consumed,
        suit_passive: &squad[slot].panel.suit_passive,
    };
    hooks::on_arts_consumed(&ctx, &mut world.active_slots_mut()[slot].suit_rt);
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::ConsumeAnomaly(consumed.0),
        trace,
    );
}

pub fn apply_break_stacks(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    count: u8,
    from_battle: bool,
    trace: Option<&mut TraceSink>,
) {
    let before = world.target.break_stacks;
    let new_stacks = (before + count).min(4);
    world.target.break_stacks = new_stacks;
    if before == new_stacks {
        return;
    }
    hooks::on_phys_break_applied(
        world.clock.combat_ms,
        new_stacks,
        &squad[slot].panel.suit_passive,
        &mut world.active_slots_mut()[slot].suit_rt,
    );
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::Break {
            first: before == 0,
            from_battle,
        },
        trace,
    );
}

pub(super) fn trigger_phys_break_consumed_gear(
    world: &mut WorldState,
    slot: usize,
    squad: &[SquadSlotStatic],
    consumed: u8,
    enhanced: bool,
    mut trace: Option<&mut TraceSink>,
) {
    let buffs = hooks::on_phys_break_consumed(
        slot as u8,
        consumed,
        enhanced,
        &squad[slot].panel.suit_passive,
    );
    flush_gear_buffs(world, &buffs, trace.as_deref_mut());
    weapon_event(
        world,
        slot,
        squad,
        WeaponEvent::ConsumeBreak(consumed),
        trace,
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
