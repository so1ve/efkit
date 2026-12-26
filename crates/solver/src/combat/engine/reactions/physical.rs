use crate::combat::api::Elem;
use crate::combat::engine::damage::{DamageKind, deal_hit_damage};
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::operators::{
    ArtsAnomalyKind, AttachmentConsumeOn, BuffConsumeOn, BuffStat, CombatFact, HitOrder,
    HitSkillKind, PhysAnomalyKind,
};

use super::arts::arts_anomaly_enhance;
use super::procs::{
    apply_break_stacks, collect_phys_anomaly_extra_hits, trigger_arts_consumed_gear,
    trigger_phys_break_consumed_gear, weapon_event,
};
use crate::combat::equipment::hooks::WeaponEvent;

#[derive(Clone, Copy, Debug)]
pub struct PhysAnomalyArgs {
    pub kind: PhysAnomalyKind,
    pub applied_cc: bool,
    pub force_control: bool,
    pub from_battle: bool,
    pub crush_mult_scale: f64,
}

pub fn apply_phys_anomaly(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: PhysAnomalyArgs,
    pending_facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let enh = arts_anomaly_enhance(world.runtime_arts_intensity(slot_idx, squad));

    weapon_event(
        world,
        slot_idx,
        squad,
        WeaponEvent::PhysicalAnomaly,
        observers.trace_mut(),
    );

    let applied_cc = args.applied_cc
        && args.kind == PhysAnomalyKind::Break
        && (args.force_control || world.target.break_stacks > 0);
    if applied_cc {
        pending_facts.push(CombatFact::TargetControlApplied);
    }

    let mut total_dmg = 0.0;

    // 1. Shatter if target is Frozen
    if world.target.primary.is_frozen(now) {
        let level = world.target.primary.frozen_level;
        world.target.primary.frozen_until_ms = 0;
        trigger_arts_consumed_gear(
            world,
            slot_idx,
            squad,
            (ArtsAnomalyKind::Frozen, level),
            observers.trace_mut(),
        );
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Frozen,
        });
        pending_facts.push(CombatFact::Shattered {
            source_slot: slot_u8,
        });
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
            pending_facts,
            observers,
        );
    }

    // Attachment bonuses count before the anomaly consumes them.
    let had_phys_vuln = world.target_vuln_elem_mask() & (1 << Elem::Physical.idx()) != 0
        || world.target.attachments.iter().any(|a| {
            a.status_taken
                .is_some_and(|(filter, _)| filter.matches(Elem::Physical))
        });

    // 3. Official rule: 0-Break enemy hit by ANY physical anomaly enters 1 stack Break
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
                pending_facts,
                observers,
            );
        }
        consume_phys_anomaly_attachments(world, slot_u8, pending_facts);
        apply_break_stacks(
            world,
            slot_idx,
            squad,
            1,
            args.from_battle,
            observers.trace_mut(),
        );
        let new_stacks = world.target.break_stacks;
        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Break,
            new_break_stacks: new_stacks,
            consumed_break_stacks: 0,
            applied_cc,
        });

        total_dmg +=
            trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts, observers);
        return total_dmg;
    }

    // 4. Consuming existing Break stacks (`Crush` or `Fracture`)
    let consumed = world.target.break_stacks.max(1);
    world.target.break_stacks = 0;

    let has_sp = world.target.stagger_until_ms > now || had_phys_vuln;
    trigger_phys_break_consumed_gear(
        world,
        slot_idx,
        squad,
        consumed,
        has_sp,
        observers.trace_mut(),
    );

    if args.kind == PhysAnomalyKind::Fracture {
        world.active_slots_mut()[slot_idx].stats.anomaly_procs += 1;
        world.target.fracture_until_ms = now + 6_000 * (u64::from(consumed) + 1);
        world.target.fracture_vuln = (0.12 + 0.04 * ((consumed - 1) as f64)) * (1.0 + enh);
        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Fracture,
            new_break_stacks: 0,
            consumed_break_stacks: consumed,
            applied_cc,
        });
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
            pending_facts,
            observers,
        );
        consume_phys_anomaly_attachments(world, slot_u8, pending_facts);
        total_dmg +=
            trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts, observers);
        return total_dmg;
    }

    // Crush
    weapon_event(
        world,
        slot_idx,
        squad,
        WeaponEvent::Crush(consumed),
        observers.trace_mut(),
    );

    pending_facts.push(CombatFact::PhysAnomalyApplied {
        source_slot: slot_u8,
        kind: PhysAnomalyKind::Crush,
        new_break_stacks: 0,
        consumed_break_stacks: consumed,
        applied_cc,
    });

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
        pending_facts,
        observers,
    );
    consume_phys_anomaly_attachments(world, slot_u8, pending_facts);
    total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts, observers);
    total_dmg
}

fn consume_phys_anomaly_attachments(
    world: &mut WorldState,
    consumer_slot: u8,
    pending_facts: &mut crate::combat::operators::FactList,
) {
    while let Some(att) = world
        .target
        .attachments
        .iter()
        .find(|att| att.consume_on == AttachmentConsumeOn::PhysAnomaly)
    {
        pending_facts.push(
            world
                .consume_target_attachment(att.key, consumer_slot)
                .unwrap(),
        );
    }
}

pub fn deal_physical_reaction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    kind: PhysAnomalyKind,
    mut hit: HitOrder,
    pending_facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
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
        pending_facts,
        observers,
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

fn trigger_extra_phys_anomaly_hits(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    pending_facts: &mut crate::combat::operators::FactList,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let extra = collect_phys_anomaly_extra_hits(world, slot_idx, squad);
    let mut dmg = 0.0;
    for hit in extra.iter() {
        dmg += deal_hit_damage(
            world,
            slot_idx,
            squad,
            hit,
            DamageKind::Direct,
            pending_facts,
            observers,
        );
    }
    dmg
}
