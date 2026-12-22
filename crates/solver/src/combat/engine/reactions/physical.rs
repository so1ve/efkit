use crate::combat::api::Elem;
use crate::combat::engine::damage::deal_hit_damage;
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::operators::{
    ArtsAnomalyKind, AttachmentConsumeOn, BuffConsumeOn, BuffStat, CombatFact, HitOrder,
    HitSkillKind, PhysAnomalyKind,
};

use super::arts::arts_anomaly_enhance;
use super::procs::{
    collect_phys_anomaly_extra_hits, trigger_arts_consumed_gear, trigger_phys_anomaly_start_gear,
    trigger_phys_break_applied_gear, trigger_phys_break_consumed_gear, trigger_phys_crush_gear,
};

#[derive(Clone, Copy, Debug)]
pub struct PhysAnomalyArgs {
    pub kind: PhysAnomalyKind,
    pub applied_cc: bool,
    pub from_battle: bool,
    pub crush_mult_scale: f64,
}

pub fn apply_phys_anomaly(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: PhysAnomalyArgs,
    pending_facts: &mut Vec<CombatFact>,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let enh = arts_anomaly_enhance(world.runtime_arts_intensity(slot_idx, squad));

    trigger_phys_anomaly_start_gear(world, slot_idx, squad);

    if args.applied_cc {
        pending_facts.push(CombatFact::TargetControlApplied);
    }

    let mut total_dmg = 0.0;

    // 1. Shatter if target is Frozen
    if world.target.primary.is_frozen(now) {
        world.target.primary.frozen_until_ms = 0;
        trigger_arts_consumed_gear(
            world,
            slot_idx,
            squad,
            Some((ArtsAnomalyKind::Frozen, 1)),
            observers.trace_mut(),
        );
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Frozen,
        });
        let shatter_hit = HitOrder::new(
            Elem::Physical,
            2.4,
            HitSkillKind::Other,
            "reaction_shatter",
            0.0,
        );
        total_dmg += deal_hit_damage(
            world,
            slot_idx,
            squad,
            &shatter_hit,
            true,
            pending_facts,
            observers,
        );
    }

    // 2. Consume any target attachments triggered by Physical Anomaly (e.g. Originium Crystal)
    let had_phys_vuln_pre = world.has_phys_vuln_active();
    let mut att_idx = 0;
    while att_idx < world.target.attachments.len() {
        if world.target.attachments[att_idx].consume_on == AttachmentConsumeOn::PhysAnomaly {
            let att = world.target.attachments.remove(att_idx);
            if let Some(bkey) = att.linked_buff_key {
                world.buffs.retain(|b| b.key != bkey);
            }
            pending_facts.push(CombatFact::AttachmentConsumed {
                key: att.key,
                owner_slot: att.owner_slot,
                consumer_slot: slot_u8,
            });
        } else {
            att_idx += 1;
        }
    }

    // 3. Official rule: 0-Break enemy hit by ANY physical anomaly enters 1 stack Break
    if args.kind == PhysAnomalyKind::Break || world.target.break_stacks == 0 {
        let new_stacks = (world.target.break_stacks + 1).min(4);
        world.target.break_stacks = new_stacks;

        trigger_phys_break_applied_gear(
            world,
            slot_idx,
            squad,
            args.from_battle,
            observers.trace_mut(),
        );

        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Break,
            new_break_stacks: new_stacks,
            consumed_break_stacks: 0,
            applied_cc: args.applied_cc,
        });

        total_dmg +=
            trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts, observers);
        return total_dmg;
    }

    // 4. Consuming existing Break stacks (`Crush` or `Fracture`)
    let consumed = world.target.break_stacks.max(1);
    world.target.break_stacks = 0;

    let has_sp =
        world.target.stagger_until_ms > now || had_phys_vuln_pre || world.has_phys_vuln_active();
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
        world.target.fracture_until_ms = now + 15_000;
        world.target.fracture_vuln = (0.12 + 0.04 * ((consumed - 1) as f64)) * (1.0 + enh);
        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Fracture,
            new_break_stacks: 0,
            consumed_break_stacks: consumed,
            applied_cc: args.applied_cc,
        });
        let frac_hit = HitOrder::new(
            Elem::Physical,
            0.5 * (1.0 + consumed as f64),
            HitSkillKind::Other,
            "reaction_fracture",
            0.0,
        );
        total_dmg += deal_hit_damage(
            world,
            slot_idx,
            squad,
            &frac_hit,
            true,
            pending_facts,
            observers,
        );
        total_dmg +=
            trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts, observers);
        return total_dmg;
    }

    // Crush (`猛击`)
    trigger_phys_crush_gear(world, slot_idx, squad, consumed, observers.trace_mut());

    pending_facts.push(CombatFact::PhysAnomalyApplied {
        source_slot: slot_u8,
        kind: PhysAnomalyKind::Crush,
        new_break_stacks: 0,
        consumed_break_stacks: consumed,
        applied_cc: args.applied_cc,
    });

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

    let crush_m =
        1.5 * (1.0 + consumed as f64) * args.crush_mult_scale.max(0.1) * extra_crush_scale.max(1.0);
    let crush_hit = HitOrder::new(
        Elem::Physical,
        crush_m,
        HitSkillKind::Other,
        "reaction_crush",
        0.0,
    );
    total_dmg += deal_hit_damage(
        world,
        slot_idx,
        squad,
        &crush_hit,
        true,
        pending_facts,
        observers,
    );
    total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts, observers);
    total_dmg
}

fn trigger_extra_phys_anomaly_hits(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    pending_facts: &mut Vec<CombatFact>,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let extra = collect_phys_anomaly_extra_hits(world, slot_idx, squad);
    let mut dmg = 0.0;
    for hit in extra.iter() {
        dmg += deal_hit_damage(world, slot_idx, squad, hit, false, pending_facts, observers);
    }
    dmg
}
