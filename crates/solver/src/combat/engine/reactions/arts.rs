use crate::combat::api::Elem;
use crate::combat::engine::damage::{deal_hit_damage, upsert_buff};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    ArtsAnomalyKind, BuffRequest, BuffStat, BuffTarget, CombatFact, ElemFilter, HitOrder,
    HitSkillKind, SkillMask, TargetScope,
};

use super::procs::{trigger_arts_burst_gear, trigger_weapon_on_arts_inflict_consumed};

#[inline]
pub fn arts_anomaly_enhance(em: f64) -> f64 {
    if em <= 0.0 {
        0.0
    } else {
        (2.0 * em) / (em + 300.0)
    }
}

#[inline]
fn mirror_extra_forced_anomaly(
    world: &mut WorldState,
    kind: ArtsAnomalyKind,
    dur_ms: u64,
    scope: TargetScope,
) {
    if world.target.target_count <= 1 || scope != TargetScope::Aoe {
        return;
    }
    let now = world.clock.combat_ms;
    match kind {
        ArtsAnomalyKind::Burning => {
            world.target.extra_burning_until_ms =
                world.target.extra_burning_until_ms.max(now + dur_ms);
        }
        ArtsAnomalyKind::Conduct => {
            world.target.extra_conduct_until_ms =
                world.target.extra_conduct_until_ms.max(now + dur_ms);
        }
        ArtsAnomalyKind::Frozen => {
            world.target.extra_frozen_until_ms = world
                .target
                .extra_frozen_until_ms
                .max(now + dur_ms.max(6_000));
        }
        ArtsAnomalyKind::Corrupt => {
            world.target.extra_corrupt_until_ms =
                world.target.extra_corrupt_until_ms.max(now + dur_ms);
        }
        ArtsAnomalyKind::NaturalBurst => {}
    }
}

#[inline]
fn mirror_extra_arts_infliction(world: &mut WorldState, elem: Elem, scope: TargetScope) {
    if world.target.target_count <= 1 || scope != TargetScope::Aoe {
        return;
    }
    if world.target.extra_inflict_stacks == 0 || world.target.extra_inflict_elem.is_none() {
        world.target.extra_inflict_elem = Some(elem);
        world.target.extra_inflict_stacks = 1;
        return;
    }
    if world.target.extra_inflict_elem == Some(elem) {
        world.target.extra_inflict_stacks = (world.target.extra_inflict_stacks + 1).min(4);
        return;
    }
    // Cross-element Arts Anomaly on extra targets (status-only mirror; no extra damage/facts)
    world.target.extra_inflict_elem = None;
    world.target.extra_inflict_stacks = 0;
    let (anom_kind, dur_ms) = match elem {
        Elem::Fire => (ArtsAnomalyKind::Burning, 10_000),
        Elem::Pulse => (ArtsAnomalyKind::Conduct, 10_000),
        Elem::Cryst => (ArtsAnomalyKind::Frozen, 6_000),
        _ => (ArtsAnomalyKind::Corrupt, 12_000),
    };
    mirror_extra_forced_anomaly(world, anom_kind, dur_ms, TargetScope::Aoe);
}

#[derive(Clone, Copy, Debug)]
pub struct ForcedArtsAnomalyArgs {
    pub kind: ArtsAnomalyKind,
    pub dur_ms: u64,
    pub enh_rate: f64,
    pub extra_levels: u8,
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
    pub burning: bool,
    pub conduct: bool,
    pub frozen: bool,
    pub corrupt: bool,
}

pub fn trigger_forced_arts_anomaly(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ForcedArtsAnomalyArgs,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    let ForcedArtsAnomalyArgs {
        kind,
        dur_ms,
        enh_rate,
        extra_levels,
        from_battle,
        scope,
    } = args;
    mirror_extra_forced_anomaly(world, kind, dur_ms, scope);
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let s = &squad[slot_idx];
    let em = world.runtime_arts_intensity(slot_idx, squad);
    let enh = arts_anomaly_enhance(em);
    let wp = &s.panel.weapon_passive;

    if kind == ArtsAnomalyKind::NaturalBurst {
        trigger_arts_burst_gear(world, slot_idx, squad, Elem::Natural);
        pending_facts.push(CombatFact::ArtsAnomalyApplied {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::NaturalBurst,
            levels: 1,
        });
        let hit = HitOrder::new(
            Elem::Natural,
            1.6 * enh_rate,
            HitSkillKind::Other,
            "法术爆发",
            0.0,
        );
        return deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts);
    }

    match kind {
        ArtsAnomalyKind::Burning => {
            world.slots[slot_idx].stats.anomaly_procs += 1;
            world.target.burning_until_ms = world.target.burning_until_ms.max(now + dur_ms);
            world.target.burning_vuln = 0.12 * (1.0 + enh);
            if s.panel.suit_passive.kind == SuitProcKind::HotWork {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_hot_work_fire",
                        "动火用灼热增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Fire),
                        s.panel.suit_passive.val1,
                        10_000,
                    ),
                );
            }
            if wp.kind == WeaponProcKind::WhiteNightNova {
                let bdur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
                if wp.vals[0] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_white_night_nova_spell",
                            "白夜新星法伤",
                            BuffTarget::SelfOnly,
                            BuffStat::DmgBonus(SkillMask::ALL),
                            ElemFilter::AllSpell,
                            wp.vals[0],
                            bdur,
                        ),
                    );
                }
                if wp.vals[1] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_white_night_nova_arts",
                            "白夜新星技艺",
                            BuffTarget::SelfOnly,
                            BuffStat::ArtsIntensity,
                            ElemFilter::All,
                            wp.vals[1],
                            bdur,
                        ),
                    );
                }
            }
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Burning,
                levels: 1,
            });
            let hit = HitOrder::new(
                Elem::Fire,
                2.2 * enh_rate,
                HitSkillKind::Other,
                "燃烧反应",
                0.0,
            );
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
        ArtsAnomalyKind::Conduct => {
            world.slots[slot_idx].stats.anomaly_procs += 1;
            let step_lv = (1 + extra_levels).max(1);
            let was_active = world.target.conduct_until_ms > now;
            world.target.conduct_level = if was_active {
                (world.target.conduct_level + step_lv).min(4)
            } else {
                step_lv.min(4)
            };
            world.target.conduct_until_ms = world.target.conduct_until_ms.max(now + dur_ms);
            world.target.conduct_vuln =
                (0.12 + 0.04 * ((world.target.conduct_level - 1) as f64)) * (1.0 + enh);

            if s.panel.suit_passive.kind == SuitProcKind::PulserLabs {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_pulser_labs_pulse",
                        "脉冲式电磁增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Pulse),
                        s.panel.suit_passive.val1,
                        10_000,
                    ),
                );
            }
            if wp.kind == WeaponProcKind::WildWanderer && wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_wild_wanderer_phys",
                        "迷失荒野物伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Physical),
                        wp.vals[0],
                        15_000,
                    ),
                );
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_wild_wanderer_pulse",
                        "迷失荒野电伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Pulse),
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.kind == WeaponProcKind::LunarCalling && wp.vals[0] > 0.0 {
                let bdur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_lunar_calling_atk",
                        "幻月全队攻刃",
                        BuffTarget::AllAllies,
                        BuffStat::AtkPct,
                        ElemFilter::All,
                        wp.vals[0],
                        bdur,
                    ),
                );
            }
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Conduct,
                levels: world.target.conduct_level,
            });
            let hit = HitOrder::new(Elem::Pulse, 1.4, HitSkillKind::Other, "导电反应", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
        ArtsAnomalyKind::Frozen => {
            world.target.frozen_until_ms =
                world.target.frozen_until_ms.max(now + dur_ms.max(6_000));
            if wp.kind == WeaponProcKind::GrandVision && wp.vals[0] > 0.0 {
                let bdur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
                let wrt = &mut world.slots[slot_idx].weapon_rt;
                wrt.grand_vision_bonus = wp.vals[0];
                wrt.grand_vision_until_ms = now + bdur;
                wrt.grand_vision_armed_at_ms = now;
            }
            if from_battle && wp.kind == WeaponProcKind::Finchaser30 && wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_finchaser_30_vuln",
                        "竹林寒冷脆弱",
                        BuffTarget::Enemy,
                        BuffStat::Vuln,
                        ElemFilter::Exact(Elem::Cryst),
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if s.panel.suit_passive.kind == SuitProcKind::PulserLabs {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_pulser_labs_cryst",
                        "脉冲式寒冷增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Cryst),
                        s.panel.suit_passive.val2,
                        10_000,
                    ),
                );
            }
            pending_facts.push(CombatFact::TargetControlApplied);
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Frozen,
                levels: 1,
            });
            let hit = HitOrder::new(Elem::Cryst, 1.5, HitSkillKind::Other, "冻结反应", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
        ArtsAnomalyKind::Corrupt | ArtsAnomalyKind::NaturalBurst => {
            world.slots[slot_idx].stats.anomaly_procs += 1;
            let step_lv = (1 + extra_levels).max(1);
            let was_active = world.target.corrupt_until_ms > now;
            if !was_active {
                world.target.corrupt_shred = 0.0;
            }
            world.target.corrupt_level = if was_active {
                (world.target.corrupt_level + step_lv).min(4)
            } else {
                step_lv.min(4)
            };
            world.target.corrupt_until_ms = world.target.corrupt_until_ms.max(now + dur_ms);
            world.target.corrupt_shred = world
                .target
                .corrupt_shred
                .max((12.0 * (1.0 + enh) * enh_rate).round());
            if s.panel.suit_passive.kind == SuitProcKind::HotWork {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_hot_work_nat",
                        "动火用自然增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Natural),
                        s.panel.suit_passive.val2,
                        10_000,
                    ),
                );
            }
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Corrupt,
                levels: world.target.corrupt_level,
            });
            let hit = HitOrder::new(Elem::Natural, 1.4, HitSkillKind::Other, "腐蚀反应", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
    }
}

pub fn apply_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
    from_battle: bool,
    scope: TargetScope,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    mirror_extra_arts_infliction(world, elem, scope);
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let s = &squad[slot_idx];
    world.target.last_arts_elem = Some(elem);

    // Weapon on-arts-infliction hooks (deduped with on_buff_applied_gear_hooks per cast!)
    let wp = &s.panel.weapon_passive;
    let active_cast = world.slots[slot_idx].weapon_rt.active_cast_kind;
    if wp.kind == WeaponProcKind::JunctionPoint
        && active_cast == Some(HitSkillKind::Combo)
        && !world.slots[slot_idx]
            .weapon_rt
            .cast_triggered_junction_point
    {
        world.slots[slot_idx]
            .weapon_rt
            .cast_triggered_junction_point = true;
        world.slots[slot_idx]
            .weapon_rt
            .stacks
            .add_stack(2, now, now + 20_000);
    }
    if wp.kind == WeaponProcKind::Farsight {
        if wp.vals[0] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_farsight_team_dmg",
                    "遥望全队增伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::All,
                    wp.vals[0],
                    15_000,
                ),
            );
        }
        if wp.vals[1] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_farsight_arts",
                    "遥望源石技艺",
                    BuffTarget::SelfOnly,
                    BuffStat::ArtsIntensity,
                    ElemFilter::All,
                    wp.vals[1],
                    15_000,
                ),
            );
        }
    }

    if world.target.inflict_stacks == 0 || world.target.inflict_elem.is_none() {
        world.target.inflict_elem = Some(elem);
        world.target.inflict_stacks = 1;
        pending_facts.push(CombatFact::ArtsInflictionApplied {
            elem,
            new_stacks: 1,
        });
        return 0.0;
    }

    if world.target.inflict_elem == Some(elem) {
        let new_stacks = (world.target.inflict_stacks + 1).min(4);
        world.target.inflict_stacks = new_stacks;
        pending_facts.push(CombatFact::ArtsInflictionApplied { elem, new_stacks });
        pending_facts.push(CombatFact::SpellBurstTriggered { elem });
        if s.panel.suit_passive.kind == SuitProcKind::TideSurge && new_stacks >= 2 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "suit_tide_surge_spell",
                    "潮涌法术增伤",
                    BuffTarget::SelfOnly,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::AllSpell,
                    s.panel.suit_passive.val2,
                    15_000,
                ),
            );
        }
        trigger_arts_burst_gear(world, slot_idx, squad, elem);
        let hit = HitOrder::new(elem, 1.6, HitSkillKind::Other, "法术爆发", 0.0);
        return deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts);
    }

    // Cross-element Arts Anomaly! Consumes existing infliction stacks and triggers anomaly of `elem`
    let prev_elem = world.target.inflict_elem.unwrap_or(elem);
    let consumed = world.target.inflict_stacks;
    world.target.inflict_elem = None;
    world.target.inflict_stacks = 0;

    pending_facts.push(CombatFact::ArtsInflictionApplied {
        elem,
        new_stacks: 0,
    });
    pending_facts.push(CombatFact::ArtsInflictionConsumed {
        elem: prev_elem,
        consumed_stacks: consumed,
    });
    trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);

    let (anom_kind, dur_ms) = match elem {
        Elem::Fire => (ArtsAnomalyKind::Burning, 10_000),
        Elem::Pulse => (ArtsAnomalyKind::Conduct, 10_000),
        Elem::Cryst => (ArtsAnomalyKind::Frozen, 6_000),
        _ => (ArtsAnomalyKind::Corrupt, 12_000),
    };
    trigger_forced_arts_anomaly(
        world,
        slot_idx,
        squad,
        ForcedArtsAnomalyArgs {
            kind: anom_kind,
            dur_ms,
            enh_rate: 1.0,
            extra_levels: consumed.saturating_sub(1),
            from_battle,
            scope: TargetScope::Single,
        },
        pending_facts,
    )
}

pub fn consume_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ConsumeInflictionArgs,
    pending_facts: &mut Vec<CombatFact>,
) {
    let ConsumeInflictionArgs {
        filter,
        max_stacks,
        emit_consume_fact,
        scope,
    } = args;
    let mut extra_consumed = 0u8;
    let mut extra_elem_consumed: Option<Elem> = None;
    if world.target.target_count > 1
        && scope == TargetScope::Aoe
        && world.target.extra_inflict_stacks > 0
        && let Some(e_elem) = world.target.extra_inflict_elem
        && filter.is_none_or(|f| f == e_elem)
    {
        extra_consumed = world
            .target
            .extra_inflict_stacks
            .saturating_mul(world.target.target_count.saturating_sub(1));
        extra_elem_consumed = Some(e_elem);
        world.target.extra_inflict_stacks = 0;
        world.target.extra_inflict_elem = None;
    }

    let mut primary_consumed = 0u8;
    let mut primary_elem_consumed: Option<Elem> = None;
    if world.target.inflict_stacks > 0
        && let Some(cur_elem) = world.target.inflict_elem
        && filter.is_none_or(|f| f == cur_elem)
    {
        primary_consumed = if max_stacks == 0 || max_stacks >= world.target.inflict_stacks {
            let c = world.target.inflict_stacks;
            world.target.inflict_stacks = 0;
            world.target.inflict_elem = None;
            c
        } else {
            world.target.inflict_stacks -= max_stacks;
            max_stacks
        };
        primary_elem_consumed = Some(cur_elem);
    }

    let total_consumed = primary_consumed.saturating_add(extra_consumed);
    if total_consumed == 0 {
        return;
    }
    trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
    if emit_consume_fact && let Some(elem) = primary_elem_consumed.or(extra_elem_consumed) {
        pending_facts.push(CombatFact::ArtsInflictionConsumed {
            elem,
            consumed_stacks: total_consumed.min(4),
        });
    }
}

pub fn consume_arts_anomalies(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ConsumeAnomaliesArgs,
    pending_facts: &mut Vec<CombatFact>,
) {
    let ConsumeAnomaliesArgs {
        burning,
        conduct,
        frozen,
        corrupt,
    } = args;
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;

    if burning && world.target.burning_until_ms > now {
        world.target.burning_until_ms = 0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Burning,
        });
    }
    if conduct && world.target.conduct_until_ms > now {
        let lv = world.target.conduct_level.max(1);
        world.target.conduct_until_ms = 0;
        world.target.conduct_level = 0;
        world.buffs.retain(|b| b.stat != BuffStat::ConductOmni);
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        if squad[slot_idx].panel.suit_passive.kind == SuitProcKind::Xiranflow {
            let st = &mut world.slots[slot_idx].suit_rt.stacks;
            for _ in 0..lv {
                st.add_stack(3, now, now + 25_000);
            }
        }
        let wp = &squad[slot_idx].panel.weapon_passive;
        if wp.kind == WeaponProcKind::LunarCalling && wp.vals[1] > 0.0 {
            let bdur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_lunar_calling_pulse",
                    "幻月电磁增伤",
                    BuffTarget::SelfOnly,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::Exact(Elem::Pulse),
                    wp.vals[1],
                    bdur,
                ),
            );
        }
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Conduct,
        });
    }
    if frozen && world.target.frozen_until_ms > now {
        world.target.frozen_until_ms = 0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Frozen,
        });
    }
    if corrupt && world.target.corrupt_until_ms > now {
        let lv = world.target.corrupt_level.max(1);
        world.target.corrupt_until_ms = 0;
        world.target.corrupt_level = 0;
        world.target.corrupt_shred = 0.0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        if squad[slot_idx].panel.suit_passive.kind == SuitProcKind::Xiranflow {
            let st = &mut world.slots[slot_idx].suit_rt.stacks;
            for _ in 0..lv {
                st.add_stack(3, now, now + 25_000);
            }
        }
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Corrupt,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::api::{
        ElemResMap, ResolvedRole, RoleIntent, ScenarioMode, SlotLoadoutInput, TargetInput,
    };
    use crate::combat::build::panel::compute_squad_panels;
    use crate::combat::catalog::global_catalog;
    use crate::combat::engine::world::PreCompiledSquadTemplate;
    use crate::combat::equipment::suits::CompiledSuitPassive;

    #[test]
    fn test_xiranflow_stacks_only_on_conduct_or_corrupt_consume() {
        let cat = global_catalog();
        let op = cat.operator_by_name("庄方宜").unwrap();
        let inputs = vec![SlotLoadoutInput {
            operator_id: op.id.clone(),
            operator_name: op.name.clone(),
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
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }];
        let panels = compute_squad_panels(cat, &inputs);
        let tmpl = PreCompiledSquadTemplate::build(cat, &inputs, &panels);
        let mut squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::PrimaryCore,
                ResolvedRole::SubCore,
                ResolvedRole::PureSupport,
                ResolvedRole::PureSupport,
            ],
        );
        squad[0].panel.suit_passive = CompiledSuitPassive {
            kind: SuitProcKind::Xiranflow,
            val1: 0.15,
            val2: 0.0,
            dur_ms: 25_000,
        };
        let target = TargetInput {
            enemy_id: "dummy_test".to_string(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };
        let mut w = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0, false, 0);
        let mut facts = Vec::new();

        // 1. Ordinary arts infliction consume must NOT grant Xiranflow stacks.
        w.target.inflict_elem = Some(Elem::Pulse);
        w.target.inflict_stacks = 2;
        consume_arts_infliction(
            &mut w,
            0,
            &squad,
            ConsumeInflictionArgs {
                filter: None,
                max_stacks: 0,
                emit_consume_fact: true,
                scope: TargetScope::Single,
            },
            &mut facts,
        );
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 0);

        // 2. Frozen consume must NOT grant Xiranflow stacks.
        w.target.frozen_until_ms = 10_000;
        consume_arts_anomalies(
            &mut w,
            0,
            &squad,
            ConsumeAnomaliesArgs {
                frozen: true,
                ..Default::default()
            },
            &mut facts,
        );
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 0);

        // 3. Cross-element apply consuming 2 infliction stacks creates level-2 Corrupt.
        w.target.inflict_elem = Some(Elem::Pulse);
        w.target.inflict_stacks = 2;
        apply_arts_infliction(
            &mut w,
            0,
            &squad,
            Elem::Natural,
            false,
            TargetScope::Single,
            &mut facts,
        );
        assert_eq!(w.target.corrupt_level, 2);
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 0);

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
        );
        assert_eq!(w.target.corrupt_level, 0);
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 2);

        // 4. Consuming level-3 Conduct adds up to cap (3 stacks).
        trigger_forced_arts_anomaly(
            &mut w,
            0,
            &squad,
            ForcedArtsAnomalyArgs {
                kind: ArtsAnomalyKind::Conduct,
                dur_ms: 10_000,
                enh_rate: 1.0,
                extra_levels: 2,
                from_battle: false,
                scope: TargetScope::Single,
            },
            &mut facts,
        );
        assert_eq!(w.target.conduct_level, 3);
        consume_arts_anomalies(
            &mut w,
            0,
            &squad,
            ConsumeAnomaliesArgs {
                conduct: true,
                ..Default::default()
            },
            &mut facts,
        );
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 3);
    }
}
