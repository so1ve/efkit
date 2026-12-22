use crate::combat::api::Elem;
use crate::combat::engine::damage::upsert_buff;
use crate::combat::engine::observers::TraceSink;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::hooks;
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::equipment::{
    GearArtsAnomalyCtx, GearArtsBurstCtx, GearArtsConsumedCtx, GearBuffAppliedCtx, GearBuffBuf,
    GearCastStartCtx, GearExtraHits, GearHealCtx,
};
use crate::combat::operators::{ArtsAnomalyKind, BuffRequest, HitSkillKind, StatusEffectKind};

#[inline]
fn flush_gear_buffs(world: &mut WorldState, buf: &GearBuffBuf, mut trace: Option<&mut TraceSink>) {
    for (owner_slot, req) in buf.iter() {
        upsert_buff(world, owner_slot, req, trace.as_deref_mut());
    }
}

pub fn on_skill_cast_start(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    cast_kind: HitSkillKind,
    trace: Option<&mut TraceSink>,
) {
    let now_ms = world.clock.combat_ms;
    let caster_wisd_will = if cast_kind == HitSkillKind::Ultimate {
        world.runtime_wisd_will(slot_idx, squad)
    } else {
        (0, 0)
    };
    let mut squad_suits = [(0u8, CompiledSuitPassive::default()); 4];
    let suit_len = squad.len().min(4);
    for (i, member) in squad.iter().take(suit_len).enumerate() {
        squad_suits[i] = (i as u8, member.panel.suit_passive);
    }

    let panel = &squad[slot_idx].panel;
    let sw = &mut world.active_slots_mut()[slot_idx];
    sw.active_cast_kind = Some(cast_kind);

    let ctx = GearCastStartCtx {
        now_ms,
        caster_slot: slot_idx as u8,
        cast_kind,
        caster_wisd_will,
        weapon_passive: &panel.weapon_passive,
        suit_passive: &panel.suit_passive,
        squad_suits: &squad_suits[..suit_len],
    };
    let buffs = hooks::on_skill_cast_start(&ctx, &mut sw.weapon_rt, &mut sw.suit_rt);
    flush_gear_buffs(world, &buffs, trace);
}

pub fn on_status_effect_gear_hooks(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    kind: StatusEffectKind,
    trace: Option<&mut TraceSink>,
) {
    let idx = owner_slot as usize;
    let Some(s) = squad.get(idx) else {
        return;
    };
    let buffs = hooks::on_status_effect(
        owner_slot,
        kind,
        &s.panel.suit_passive,
        &mut world.active_slots_mut()[idx].suit_rt,
    );
    flush_gear_buffs(world, &buffs, trace);
}

pub fn on_buff_applied_gear_hooks(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    req: &BuffRequest,
    trace: Option<&mut TraceSink>,
) {
    let idx = owner_slot as usize;
    let Some(s) = squad.get(idx) else {
        return;
    };
    let now_ms = world.clock.combat_ms;
    let sw = &mut world.active_slots_mut()[idx];
    let ctx = GearBuffAppliedCtx {
        now_ms,
        owner_slot,
        active_cast: sw.active_cast_kind,
        req,
        weapon_passive: &s.panel.weapon_passive,
        suit_passive: &s.panel.suit_passive,
    };
    let buffs = hooks::on_buff_applied(&ctx, &mut sw.weapon_rt, &mut sw.suit_rt);
    flush_gear_buffs(world, &buffs, trace);
}

pub fn on_skill_sp_recovered_gear_hooks(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    trace: Option<&mut TraceSink>,
) {
    let Some(s) = squad.get(slot_idx) else {
        return;
    };
    let buffs = hooks::on_skill_sp_recovered(
        slot_idx as u8,
        &s.panel.weapon_passive,
        &s.panel.suit_passive,
    );
    flush_gear_buffs(world, &buffs, trace);
}

pub fn on_heal_proc_gear_hooks(
    world: &mut WorldState,
    healer_slot: usize,
    squad: &[SquadSlotStatic],
    is_combo: bool,
    target_controller_only: bool,
    trace: Option<&mut TraceSink>,
) {
    let Some(s) = squad.get(healer_slot) else {
        return;
    };
    let now_ms = world.clock.combat_ms;
    let healer_crit_rate = world.runtime_crit_rate(healer_slot, squad);
    let controller_slot = world.current_controller_slot();
    let ctx = GearHealCtx {
        now_ms,
        healer_slot: healer_slot as u8,
        healer_crit_rate,
        is_combo,
        target_controller_only,
        controller_slot,
        squad_len: squad.len(),
        weapon_passive: &s.panel.weapon_passive,
        suit_passive: &s.panel.suit_passive,
    };
    let buffs = hooks::on_heal_proc(&ctx, &mut world.active_slots_mut()[healer_slot].weapon_rt);
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_arts_infliction_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    trace: Option<&mut TraceSink>,
) {
    let now_ms = world.clock.combat_ms;
    let sw = &mut world.active_slots_mut()[slot_idx];
    let buffs = hooks::on_arts_infliction_applied(
        now_ms,
        slot_idx as u8,
        sw.active_cast_kind,
        &squad[slot_idx].panel.weapon_passive,
        &mut sw.weapon_rt,
    );
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_arts_burst_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
    same_elem_new_stacks: u8,
    trace: Option<&mut TraceSink>,
) {
    let now_ms = world.clock.combat_ms;
    let panel = &squad[slot_idx].panel;
    let ctx = GearArtsBurstCtx {
        now_ms,
        owner_slot: slot_idx as u8,
        elem,
        same_elem_new_stacks,
        weapon_passive: &panel.weapon_passive,
        suit_passive: &panel.suit_passive,
    };
    let buffs = hooks::on_arts_burst(&ctx, &mut world.active_slots_mut()[slot_idx].suit_rt);
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_arts_anomaly_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    kind: ArtsAnomalyKind,
    from_battle: bool,
    trace: Option<&mut TraceSink>,
) {
    let now_ms = world.clock.combat_ms;
    let panel = &squad[slot_idx].panel;
    let ctx = GearArtsAnomalyCtx {
        now_ms,
        owner_slot: slot_idx as u8,
        kind,
        from_battle,
        weapon_passive: &panel.weapon_passive,
        suit_passive: &panel.suit_passive,
    };
    let buffs =
        hooks::on_arts_anomaly_applied(&ctx, &mut world.active_slots_mut()[slot_idx].weapon_rt);
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_arts_consumed_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    consumed_anomaly: Option<(ArtsAnomalyKind, u8)>,
    trace: Option<&mut TraceSink>,
) {
    let now_ms = world.clock.combat_ms;
    let panel = &squad[slot_idx].panel;
    let sw = &mut world.active_slots_mut()[slot_idx];
    let ctx = GearArtsConsumedCtx {
        now_ms,
        owner_slot: slot_idx as u8,
        active_cast: sw.active_cast_kind,
        consumed_anomaly,
        weapon_passive: &panel.weapon_passive,
        suit_passive: &panel.suit_passive,
    };
    let buffs = hooks::on_arts_consumed(&ctx, &mut sw.weapon_rt, &mut sw.suit_rt);
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_phys_anomaly_start_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
) {
    let now_ms = world.clock.combat_ms;
    hooks::on_phys_anomaly_start(
        now_ms,
        &squad[slot_idx].panel.weapon_passive,
        &mut world.active_slots_mut()[slot_idx].weapon_rt,
    );
}

pub(super) fn trigger_phys_break_applied_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    from_battle: bool,
    trace: Option<&mut TraceSink>,
) {
    let now_ms = world.clock.combat_ms;
    let panel = &squad[slot_idx].panel;
    let buffs = hooks::on_phys_break_applied(
        now_ms,
        slot_idx as u8,
        from_battle,
        &panel.weapon_passive,
        &panel.suit_passive,
        &mut world.active_slots_mut()[slot_idx].suit_rt,
    );
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_phys_break_consumed_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    consumed: u8,
    has_stagger_or_phys_vuln: bool,
    trace: Option<&mut TraceSink>,
) {
    let panel = &squad[slot_idx].panel;
    let buffs = hooks::on_phys_break_consumed(
        slot_idx as u8,
        consumed,
        has_stagger_or_phys_vuln,
        &panel.weapon_passive,
        &panel.suit_passive,
    );
    flush_gear_buffs(world, &buffs, trace);
}

pub(super) fn trigger_phys_crush_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    consumed: u8,
    trace: Option<&mut TraceSink>,
) {
    let buffs = hooks::on_phys_crush(
        slot_idx as u8,
        consumed,
        &squad[slot_idx].panel.weapon_passive,
    );
    flush_gear_buffs(world, &buffs, trace);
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
