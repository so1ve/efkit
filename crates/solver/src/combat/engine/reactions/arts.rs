use crate::combat::api::Elem;
use crate::combat::engine::damage::deal_hit_damage;
use crate::combat::engine::observers::{SimObservers, TraceSink};
use crate::combat::engine::world::{InflictOutcome, SquadSlotStatic, WorldState};
use crate::combat::operators::{
    ArtsAnomalyKind, BuffStat, CombatFact, HitOrder, HitSkillKind, TargetScope,
};

use super::procs::{
    trigger_arts_anomaly_gear, trigger_arts_burst_gear, trigger_arts_consumed_gear,
    trigger_arts_infliction_gear,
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
    pub elem: Elem,
    pub from_battle: bool,
    pub scope: TargetScope,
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
    observers: &mut SimObservers<'_>,
) -> f64 {
    let ForcedArtsAnomalyArgs {
        kind,
        dur_ms,
        enh_rate,
        extra_levels,
        from_battle,
        scope,
    } = args;
    let now = world.clock.combat_ms;
    if scope == TargetScope::Aoe
        && let Some(sec) = world.target.secondary.as_mut()
    {
        sec.apply_anomaly_timer(kind, now, dur_ms);
    }

    let slot_u8 = slot_idx as u8;
    let em = world.runtime_arts_intensity(slot_idx, squad);
    let enh = arts_anomaly_enhance(em);

    if kind == ArtsAnomalyKind::NaturalBurst {
        trigger_arts_burst_gear(
            world,
            slot_idx,
            squad,
            Elem::Natural,
            0,
            observers.trace_mut(),
        );
        pending_facts.push(CombatFact::ArtsAnomalyApplied {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::NaturalBurst,
            levels: 1,
        });
        let hit = HitOrder::new(
            Elem::Natural,
            1.6 * enh_rate,
            HitSkillKind::Other,
            "reaction_spell_burst",
            0.0,
        );
        return deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts, observers);
    }

    match kind {
        ArtsAnomalyKind::Burning => {
            world.active_slots_mut()[slot_idx].stats.anomaly_procs += 1;
            world
                .target
                .primary
                .apply_anomaly_timer(ArtsAnomalyKind::Burning, now, dur_ms);
            world.target.burning_vuln = 0.12 * (1.0 + enh);
            trigger_arts_anomaly_gear(
                world,
                slot_idx,
                squad,
                ArtsAnomalyKind::Burning,
                from_battle,
                observers.trace_mut(),
            );
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Burning,
                levels: 1,
            });
            let hit = HitOrder::new(
                Elem::Fire,
                2.2 * enh_rate,
                HitSkillKind::Other,
                "reaction_burning",
                0.0,
            );
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts, observers)
        }
        ArtsAnomalyKind::Conduct => {
            world.active_slots_mut()[slot_idx].stats.anomaly_procs += 1;
            let step_lv = (1 + extra_levels).max(1);
            let was_active = world.target.primary.is_conduct(now);
            world.target.conduct_level = if was_active {
                (world.target.conduct_level + step_lv).min(4)
            } else {
                step_lv.min(4)
            };
            world
                .target
                .primary
                .apply_anomaly_timer(ArtsAnomalyKind::Conduct, now, dur_ms);
            world.target.conduct_vuln =
                (0.12 + 0.04 * ((world.target.conduct_level - 1) as f64)) * (1.0 + enh);
            trigger_arts_anomaly_gear(
                world,
                slot_idx,
                squad,
                ArtsAnomalyKind::Conduct,
                from_battle,
                observers.trace_mut(),
            );
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Conduct,
                levels: world.target.conduct_level,
            });
            let hit = HitOrder::new(
                Elem::Pulse,
                1.4,
                HitSkillKind::Other,
                "reaction_conduct",
                0.0,
            );
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts, observers)
        }
        ArtsAnomalyKind::Frozen => {
            world
                .target
                .primary
                .apply_anomaly_timer(ArtsAnomalyKind::Frozen, now, dur_ms);
            trigger_arts_anomaly_gear(
                world,
                slot_idx,
                squad,
                ArtsAnomalyKind::Frozen,
                from_battle,
                observers.trace_mut(),
            );
            pending_facts.push(CombatFact::TargetControlApplied);
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Frozen,
                levels: 1,
            });
            let hit = HitOrder::new(
                Elem::Cryst,
                1.5,
                HitSkillKind::Other,
                "reaction_frozen",
                0.0,
            );
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts, observers)
        }
        ArtsAnomalyKind::Corrupt | ArtsAnomalyKind::NaturalBurst => {
            world.active_slots_mut()[slot_idx].stats.anomaly_procs += 1;
            let step_lv = (1 + extra_levels).max(1);
            let was_active = world.target.primary.is_corrupt(now);
            if !was_active {
                world.target.corrupt_shred = 0.0;
            }
            world.target.corrupt_level = if was_active {
                (world.target.corrupt_level + step_lv).min(4)
            } else {
                step_lv.min(4)
            };
            world
                .target
                .primary
                .apply_anomaly_timer(ArtsAnomalyKind::Corrupt, now, dur_ms);
            world.target.corrupt_shred = world
                .target
                .corrupt_shred
                .max((12.0 * (1.0 + enh) * enh_rate).round());
            trigger_arts_anomaly_gear(
                world,
                slot_idx,
                squad,
                ArtsAnomalyKind::Corrupt,
                from_battle,
                observers.trace_mut(),
            );
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Corrupt,
                levels: world.target.corrupt_level,
            });
            let hit = HitOrder::new(
                Elem::Natural,
                1.4,
                HitSkillKind::Other,
                "reaction_corrupt",
                0.0,
            );
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts, observers)
        }
    }
}

pub fn apply_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ApplyInflictionArgs,
    pending_facts: &mut Vec<CombatFact>,
    observers: &mut SimObservers<'_>,
) -> f64 {
    let ApplyInflictionArgs {
        elem,
        from_battle,
        scope,
    } = args;
    let now = world.clock.combat_ms;
    if scope == TargetScope::Aoe
        && let Some(sec) = world.target.secondary.as_mut()
        && let InflictOutcome::CrossElement {
            anomaly_kind,
            dur_ms,
            ..
        } = sec.apply_inflict(elem)
    {
        sec.apply_anomaly_timer(anomaly_kind, now, dur_ms);
    }

    world.target.last_arts_elem = Some(elem);
    trigger_arts_infliction_gear(world, slot_idx, squad, observers.trace_mut());

    match world.target.primary.apply_inflict(elem) {
        InflictOutcome::AppliedFirst => {
            pending_facts.push(CombatFact::ArtsInflictionApplied {
                elem,
                new_stacks: 1,
            });
            0.0
        }
        InflictOutcome::Stacked { new_stacks } => {
            pending_facts.push(CombatFact::ArtsInflictionApplied { elem, new_stacks });
            pending_facts.push(CombatFact::SpellBurstTriggered { elem });
            trigger_arts_burst_gear(
                world,
                slot_idx,
                squad,
                elem,
                new_stacks,
                observers.trace_mut(),
            );
            let hit = HitOrder::new(elem, 1.6, HitSkillKind::Other, "reaction_spell_burst", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts, observers)
        }
        InflictOutcome::CrossElement {
            prev_elem,
            consumed_stacks,
            anomaly_kind,
            dur_ms,
        } => {
            pending_facts.push(CombatFact::ArtsInflictionApplied {
                elem,
                new_stacks: 0,
            });
            pending_facts.push(CombatFact::ArtsInflictionConsumed {
                elem: prev_elem,
                consumed_stacks,
            });
            trigger_arts_consumed_gear(world, slot_idx, squad, None, observers.trace_mut());
            trigger_forced_arts_anomaly(
                world,
                slot_idx,
                squad,
                ForcedArtsAnomalyArgs {
                    kind: anomaly_kind,
                    dur_ms,
                    enh_rate: 1.0,
                    extra_levels: consumed_stacks.saturating_sub(1),
                    from_battle,
                    scope: TargetScope::Single,
                },
                pending_facts,
                observers,
            )
        }
    }
}

pub fn consume_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    args: ConsumeInflictionArgs,
    pending_facts: &mut Vec<CombatFact>,
    trace: Option<&mut TraceSink>,
) {
    let ConsumeInflictionArgs {
        filter,
        max_stacks,
        emit_consume_fact,
        scope,
    } = args;
    let secondary_res = if scope == TargetScope::Aoe {
        world
            .target
            .secondary
            .as_mut()
            .and_then(|sec| sec.consume_inflict(filter, 0))
    } else {
        None
    };
    let secondary_consumed = secondary_res
        .map(|(_, c)| c.saturating_mul(world.target.target_count.saturating_sub(1)))
        .unwrap_or(0);
    let secondary_elem_consumed = secondary_res.map(|(e, _)| e);

    let primary_res = world.target.primary.consume_inflict(filter, max_stacks);
    let primary_consumed = primary_res.map(|(_, c)| c).unwrap_or(0);
    let primary_elem_consumed = primary_res.map(|(e, _)| e);

    let total_consumed = primary_consumed.saturating_add(secondary_consumed);
    if total_consumed == 0 {
        return;
    }
    trigger_arts_consumed_gear(world, slot_idx, squad, None, trace);
    if emit_consume_fact && let Some(elem) = primary_elem_consumed.or(secondary_elem_consumed) {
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
    mut trace: Option<&mut TraceSink>,
) {
    let ConsumeAnomaliesArgs {
        burning,
        conduct,
        frozen,
        corrupt,
    } = args;
    let now = world.clock.combat_ms;

    if burning && world.target.primary.is_burning(now) {
        world.target.primary.burning_until_ms = 0;
        trigger_arts_consumed_gear(
            world,
            slot_idx,
            squad,
            Some((ArtsAnomalyKind::Burning, 1)),
            trace.as_deref_mut(),
        );
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Burning,
        });
    }
    if conduct && world.target.primary.is_conduct(now) {
        let lv = world.target.conduct_level.max(1);
        world.target.primary.conduct_until_ms = 0;
        world.target.conduct_level = 0;
        world.buffs.retain(|b| b.stat != BuffStat::ConductOmni);
        trigger_arts_consumed_gear(
            world,
            slot_idx,
            squad,
            Some((ArtsAnomalyKind::Conduct, lv)),
            trace.as_deref_mut(),
        );
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Conduct,
        });
    }
    if frozen && world.target.primary.is_frozen(now) {
        world.target.primary.frozen_until_ms = 0;
        trigger_arts_consumed_gear(
            world,
            slot_idx,
            squad,
            Some((ArtsAnomalyKind::Frozen, 1)),
            trace.as_deref_mut(),
        );
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            kind: ArtsAnomalyKind::Frozen,
        });
    }
    if corrupt && world.target.primary.is_corrupt(now) {
        let lv = world.target.corrupt_level.max(1);
        world.target.primary.corrupt_until_ms = 0;
        world.target.corrupt_level = 0;
        world.target.corrupt_shred = 0.0;
        trigger_arts_consumed_gear(
            world,
            slot_idx,
            squad,
            Some((ArtsAnomalyKind::Corrupt, lv)),
            trace,
        );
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
    use crate::combat::catalog::CATALOG;
    use crate::combat::engine::world::PreCompiledSquadTemplate;
    use crate::combat::equipment::suits::CompiledSuitPassive;

    #[test]
    fn test_xiranflow_stacks_only_on_conduct_or_corrupt_consume() {
        let cat = &*CATALOG;
        let op = cat
            .operator_by_id(crate::combat::operators::OperatorId::ZhuangFangyi.as_char_id())
            .unwrap();
        let inputs = vec![SlotLoadoutInput {
            operator_id: op.id.clone(),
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
        let panels = compute_squad_panels(&inputs);
        let tmpl = PreCompiledSquadTemplate::build(&inputs, &panels);
        let mut squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::PrimaryCore,
                ResolvedRole::SubCore,
                ResolvedRole::PureSupport,
                ResolvedRole::PureSupport,
            ],
        );
        squad[0].panel.suit_passive =
            CompiledSuitPassive::compile("suit_expend_spell01", &rustc_hash::FxHashMap::default());
        let target = TargetInput {
            enemy_id: "dummy_test".to_string(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };
        let mut w = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0);
        let mut facts = Vec::new();
        let xiranflow_stacks = |world: &mut WorldState| -> u8 {
            let now_ms = world.clock.combat_ms;
            let sw = &mut world.active_slots_mut()[0];
            let mods = crate::combat::equipment::hooks::gear_post_buff_hit_dmg_mods(
                &crate::combat::equipment::GearHitCtx {
                    now_ms,
                    hit_elem: Elem::Pulse,
                    hit_kind: HitSkillKind::Battle,
                    is_reaction: false,
                    target_break_stacks: 0,
                    weapon_passive:
                        &crate::combat::equipment::weapons::CompiledWeaponPassive::default(),
                    suit_passive: &squad[0].panel.suit_passive,
                },
                &mut sw.weapon_rt,
                &sw.suit_rt,
            );
            (mods.dmg_bonus / squad[0].panel.suit_passive.val1).round() as u8
        };

        // 1. Ordinary arts infliction consume must NOT grant Xiranflow stacks.
        w.target.primary.inflict_elem = Some(Elem::Pulse);
        w.target.primary.inflict_stacks = 2;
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
            None,
        );
        assert_eq!(xiranflow_stacks(&mut w), 0);

        // 2. Frozen consume must NOT grant Xiranflow stacks.
        w.target.primary.frozen_until_ms = 10_000;
        consume_arts_anomalies(
            &mut w,
            0,
            &squad,
            ConsumeAnomaliesArgs {
                frozen: true,
                ..Default::default()
            },
            &mut facts,
            None,
        );
        assert_eq!(xiranflow_stacks(&mut w), 0);

        // 3. Cross-element apply consuming 2 infliction stacks creates level-2 Corrupt.
        w.target.primary.inflict_elem = Some(Elem::Pulse);
        w.target.primary.inflict_stacks = 2;
        apply_arts_infliction(
            &mut w,
            0,
            &squad,
            ApplyInflictionArgs {
                elem: Elem::Natural,
                from_battle: false,
                scope: TargetScope::Single,
            },
            &mut facts,
            &mut SimObservers::none(),
        );
        assert_eq!(w.target.corrupt_level, 2);
        assert_eq!(xiranflow_stacks(&mut w), 0);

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
            None,
        );
        assert_eq!(w.target.corrupt_level, 0);
        assert_eq!(xiranflow_stacks(&mut w), 2);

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
            &mut SimObservers::none(),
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
            None,
        );
        assert_eq!(xiranflow_stacks(&mut w), 3);
    }
}
