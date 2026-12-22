use crate::combat::api::Elem;
use crate::combat::engine::damage::{deal_hit_damage, upsert_buff};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    ArtsAnomalyKind, AttachmentConsumeOn, BuffConsumeOn, BuffRequest, BuffStat, BuffTarget,
    CombatFact, ElemFilter, HitOrder, HitSkillKind, PhysAnomalyKind, SkillMask,
};

use super::arts::arts_anomaly_enhance;
use super::procs::trigger_weapon_on_arts_inflict_consumed;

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
) -> f64 {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let s = &squad[slot_idx];
    let wp = &s.panel.weapon_passive;
    let enh = arts_anomaly_enhance(world.runtime_arts_intensity(slot_idx, squad));

    // Weapon on-phys-anomaly hooks
    if wp.kind == WeaponProcKind::SunderingSteel {
        let wrt = &mut world.slots[slot_idx].weapon_rt;
        let icd = (wp.vals[3].max(0.05) * 1000.0).round() as u64;
        if now >= wrt.stacks.icd_until_ms {
            wrt.stacks.icd_until_ms = now + icd;
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            let max_st = (wp.vals[2].round() as usize).clamp(1, 5);
            wrt.stacks.add_stack(max_st, now, now + dur);
        }
    }
    if wp.kind == WeaponProcKind::PhantomPain {
        let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
        let max_st = (wp.vals[2].round() as usize).clamp(1, 5);
        world.slots[slot_idx]
            .weapon_rt
            .stacks
            .add_stack(max_st, now, now + dur);
    }

    if args.applied_cc {
        pending_facts.push(CombatFact::TargetControlApplied);
    }

    let mut total_dmg = 0.0;

    // 1. Shatter if target is Frozen
    if world.target.frozen_until_ms > now {
        world.target.frozen_until_ms = 0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Frozen,
        });
        let shatter_hit = HitOrder::new(Elem::Physical, 2.4, HitSkillKind::Other, "碎冰反应", 0.0);
        total_dmg += deal_hit_damage(world, slot_idx, squad, &shatter_hit, true, pending_facts);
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

        if s.panel.suit_passive.kind == SuitProcKind::Aethertech {
            world.slots[slot_idx]
                .suit_rt
                .stacks
                .add_stack(4, now, now + 15_000);
        }
        if wp.kind == WeaponProcKind::StarOfTomorrow && wp.vals[0] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_star_of_tomorrow_team",
                    "明日全队增伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::All,
                    wp.vals[0],
                    20_000,
                ),
            );
        }
        if args.from_battle && wp.kind == WeaponProcKind::MountainBearer && wp.vals[1] > 0.0 {
            let dur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_mountain_bearer_break_attr",
                    "扶山全属性",
                    BuffTarget::SelfOnly,
                    BuffStat::AllAttrPct,
                    ElemFilter::All,
                    wp.vals[1],
                    dur,
                ),
            );
        }

        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Break,
            new_break_stacks: new_stacks,
            consumed_break_stacks: 0,
            applied_cc: args.applied_cc,
        });

        total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts);
        return total_dmg;
    }

    // 4. Consuming existing Break stacks (`Crush` or `Fracture`)
    let consumed = world.target.break_stacks.max(1);
    world.target.break_stacks = 0;

    if wp.kind == WeaponProcKind::EminentRepute && (wp.vals[0] > 0.0 || wp.vals[1] > 0.0) {
        let self_val = wp.vals[0] + wp.vals[1] * (consumed as f64);
        let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
        if self_val > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_eminent_repute_self_atk",
                    "显赫自身攻刃",
                    BuffTarget::SelfOnly,
                    BuffStat::AtkPct,
                    ElemFilter::All,
                    self_val,
                    dur,
                ),
            );
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_eminent_repute_others_atk",
                    "显赫队友攻刃",
                    BuffTarget::OtherAllies,
                    BuffStat::AtkPct,
                    ElemFilter::All,
                    self_val * 0.5,
                    dur,
                ),
            );
        }
    }

    if s.panel.suit_passive.kind == SuitProcKind::GrizzledEdge {
        let has_sp = world.target.stagger_until_ms > now
            || had_phys_vuln_pre
            || world.has_phys_vuln_active();
        let val = s.panel.suit_passive.val1
            * (consumed as f64)
            * if has_sp {
                s.panel.suit_passive.val2
            } else {
                1.0
            };
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::new(
                "suit_grizzled_edge_phys",
                "旧锋物理增伤",
                BuffTarget::SelfOnly,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::Exact(Elem::Physical),
                val,
                20_000,
            ),
        );
    }

    if args.kind == PhysAnomalyKind::Fracture {
        world.slots[slot_idx].stats.anomaly_procs += 1;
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
            "碎甲反应",
            0.0,
        );
        total_dmg += deal_hit_damage(world, slot_idx, squad, &frac_hit, true, pending_facts);
        total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts);
        return total_dmg;
    }

    // Crush (`猛击`)
    if wp.kind == WeaponProcKind::AmaranthineTassel && (wp.vals[2] > 0.0 || wp.vals[3] > 0.0) {
        let bonus = wp.vals[2] + wp.vals[3] * (consumed as f64);
        let dur = (wp.vals[4].max(5.0) * 1000.0).round() as u64;
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::new(
                "wpn_amaranthine_tassel_phys",
                "赤影物理增伤",
                BuffTarget::SelfOnly,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::Exact(Elem::Physical),
                bonus,
                dur,
            ),
        );
    }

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
        "猛击反应",
        0.0,
    );
    total_dmg += deal_hit_damage(world, slot_idx, squad, &crush_hit, true, pending_facts);
    total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts);
    total_dmg
}

fn trigger_extra_phys_anomaly_hits(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    let now = world.clock.combat_ms;
    let s = &squad[slot_idx];
    let mut dmg = 0.0;

    if s.panel.weapon_passive.kind == WeaponProcKind::Valiant
        && s.panel.weapon_passive.vals[0] > 0.0
    {
        let hit = HitOrder::new(
            Elem::Physical,
            s.panel.weapon_passive.vals[0],
            HitSkillKind::Other,
            "骁勇追击",
            0.0,
        );
        dmg += deal_hit_damage(world, slot_idx, squad, &hit, false, pending_facts);
    }

    if s.panel.suit_passive.kind == SuitProcKind::Swordmancer
        && now >= world.slots[slot_idx].suit_rt.swordmancer_cd_until_ms
    {
        world.slots[slot_idx].suit_rt.swordmancer_cd_until_ms = now + 8_000;
        let hit = HitOrder::new(
            Elem::Physical,
            s.panel.suit_passive.val1,
            HitSkillKind::Other,
            "重装震击",
            s.panel.suit_passive.val2,
        );
        dmg += deal_hit_damage(world, slot_idx, squad, &hit, false, pending_facts);
    }
    dmg
}
