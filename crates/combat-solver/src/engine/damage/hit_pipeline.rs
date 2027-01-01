use crate::api::Elem;
use crate::engine::interpreter::{
    eval_final_strike_poise_bonus, eval_hit_segment_dmg_bonus, run_hit_segment_post_blocks,
};
use crate::engine::observers::{HitEventKind, SimEvent, SimSink};
use crate::engine::reactions::{EventList, SyncEventDispatcher};
use crate::engine::types::HitOrder;
use crate::engine::world::{SquadSlotStatic, WorldState};
use crate::rules::{BattleEvent, BuffStat, EventHeader, EventKind, EventPhase, HitSkillKind};

use super::breakdown::{HitTraceContext, record_hit};
use super::zones::accumulate_hit_zones;

const MAX_RESISTANCE: f64 = 90.0;

#[derive(Clone, Copy, Debug)]
pub struct FixedTrueDamageOrder {
    pub amount: f64,
    pub poise: f64,
    pub hit_key: &'static str,
}

pub fn apply_poise_and_check_stagger(
    world: &mut WorldState,
    source_slot: u8,
    squad: &[SquadSlotStatic],
    raw_poise: f64,
    program_index: Option<usize>,
    pending_events: &mut EventList,
) {
    if raw_poise <= 0.0 {
        return;
    }
    let now = world.clock.combat_ms;
    if world.target.stagger_until_ms > now {
        return;
    }
    let before = world.target.poise_current;
    let poise_bonus = squad
        .get(source_slot as usize)
        .map(|s| s.panel.report.poise_bonus)
        .unwrap_or(0.0);
    let added = raw_poise * (1.0 + poise_bonus);
    world.target.poise_current += added;
    let enemy = world.target.enemy;
    let hdr = EventHeader {
        actor: Some(source_slot),
        instigator: Some(source_slot),
        controller: world.current_controller_slot(),
        phase: EventPhase::DeferredReaction,
        program_index,
    };
    if let Some(enemy) = enemy {
        for pct in &enemy.poise_knots {
            let threshold = pct * world.target.poise_max;
            if before < threshold && world.target.poise_current >= threshold {
                pending_events.push(BattleEvent::simple(hdr, EventKind::StaggerNodeReached));
            }
        }
    }
    if world.target.poise_current + 1e-6 >= world.target.poise_max {
        world.target.poise_current = world.target.poise_max;
        let duration = enemy.and_then(|e| e.stagger_seconds).unwrap_or(8.0);
        world.target.stagger_until_ms = now + (duration * 1000.0).round() as u64;
        world.target.finisher_ready = world.target.conditions.enable_finisher;
        pending_events.push(BattleEvent::simple(hdr, EventKind::TargetStaggered));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    Direct,
    Physical,
    Arts,
}

#[allow(clippy::too_many_arguments)]
pub fn deal_hit_damage<S: SimSink, D: SyncEventDispatcher>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    kind: DamageKind,
    dispatcher: &mut D,
    pending_events: &mut EventList,
    sink: &mut S,
) -> f64 {
    let program_index = sink.source().program_index;
    if hit.mult <= 0.0 && hit.flat_damage <= 0.0 {
        if hit.poise > 0.0 {
            apply_poise_and_check_stagger(
                world,
                slot_idx as u8,
                squad,
                hit.poise,
                program_index,
                pending_events,
            );
        }
        return 0.0;
    }

    let mut boosted;
    let hit = if hit.is_final_strike && world.current_controller_slot() == slot_idx as u8 {
        let mut fs_ev = BattleEvent::simple(
            EventHeader {
                actor: Some(slot_idx as u8),
                instigator: Some(slot_idx as u8),
                controller: slot_idx as u8,
                phase: EventPhase::DeferredReaction,
                program_index,
            },
            EventKind::FinalStrikeImpact,
        );
        fs_ev.elem = world.target.primary.active_inflict_elem();
        fs_ev.flag_a = world.target.break_stacks == 0 && world.target.primary.inflict_stacks == 0;
        fs_ev.flag_b = world.target.primary.is_frozen(world.clock.combat_ms);
        pending_events.push(fs_ev);

        boosted = hit.clone();
        boosted.poise *= 1.0 + eval_final_strike_poise_bonus(world, squad, slot_idx);
        for buff in &world.buffs {
            if let BuffStat::FinalStrike { poise } = buff.stat
                && buff.expires_combat_ms > world.clock.combat_ms
                && buff.target.applies_to_slot(buff.owner_slot, slot_idx as u8)
            {
                boosted.mult += buff.value;
                boosted.poise += f64::from(poise);
            }
        }
        &boosted
    } else {
        hit
    };
    let now = world.clock.combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    let slot_u8 = slot_idx as u8;
    let slot_static = &squad[slot_idx];
    let panel = &slot_static.panel;
    let r = &panel.report;
    let hit_elem = hit.elem;
    let is_spell = hit_elem.is_spell();
    let is_reaction = kind != DamageKind::Direct;
    let (zones, mut zone_trace) = accumulate_hit_zones(
        world,
        slot_idx,
        squad,
        hit,
        is_reaction,
        S::ENABLED,
        sink.wants_step_details(),
    );

    if zones.amp > 0.0
        && matches!(
            hit.kind,
            HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
        )
    {
        pending_events.push(BattleEvent::simple(
            EventHeader {
                actor: Some(slot_u8),
                instigator: Some(slot_u8),
                controller: world.current_controller_slot(),
                phase: EventPhase::DeferredReaction,
                program_index,
            },
            EventKind::AmplifiedSkillHit,
        ));
    }
    let ability_scalar = panel.ability_scalar(zones.all_attr_pct);
    let runtime_atk = (((r.base_atk_total as f64) * (1.0 + zones.runtime_atk_pct) + r.flat_atk)
        * (1.0 + ability_scalar))
        .max(0.0);
    let level = f64::from(slot_static.level) - 1.0;
    let level_coeff = match kind {
        DamageKind::Direct => 1.0,
        DamageKind::Arts => 1.0 + level / 196.0,
        DamageKind::Physical => 1.0 + level / 392.0,
    };
    let arts_mult = if is_reaction {
        1.0 + world.arts_intensity_with_bonus(slot_idx, squad, zones.arts_intensity_bonus) / 100.0
    } else {
        1.0
    };
    let c_rate = (r.crit_rate + zones.extra_crit_rate).clamp(0.0, 1.0);
    let crit_mult = (1.0 + c_rate * (r.crit_dmg + zones.extra_crit_dmg)).max(0.0);
    let amp_mult = (1.0 + zones.amp).max(0.0);
    let vuln_mult = (1.0 + zones.vuln).max(0.0) * (1.0 + zones.status_taken).max(0.0);
    let stagger_mult = if zones.is_staggered { 1.3 } else { 1.0 };
    let def_mult = 100.0 / (100.0 + world.target.def);
    let base_res = world.target.base_res[hit_elem.idx()];
    let eff_res = (base_res - zones.shred).min(MAX_RESISTANCE);
    let res_mult = (1.0 - eff_res / 100.0).max(0.1);

    let hits = hit.hit_segments.max(1) as usize;
    let base_expected = ((runtime_atk * hit.mult + hit.flat_damage).max(0.0) / hits as f64)
        * hit.link_mult
        * level_coeff
        * arts_mult
        * crit_mult
        * amp_mult
        * vuln_mult
        * stagger_mult
        * def_mult
        * res_mult;

    let mut total_expected = 0.0;
    let mut wb_sum = 0.0;
    let has_seg = slot_static.program.has_hit_segment_modifiers;

    for _ in 0..hits {
        let wb_bonus = if has_seg {
            eval_hit_segment_dmg_bonus(world, squad, slot_idx, hit, is_reaction)
        } else {
            0.0
        };
        wb_sum += wb_bonus;
        let seg_dmg = base_expected * (1.0 + zones.dmg_bonus + wb_bonus).max(0.0);
        total_expected += seg_dmg;

        for pool in &mut world.target.damage_pools {
            if pool.expires_combat_ms > now && pool.rate > 0.0 {
                pool.accumulated += seg_dmg * pool.rate;
            }
        }
        if S::ENABLED {
            for pool in &world.target.damage_pools {
                if pool.expires_combat_ms > now
                    && !zone_trace.active_coverages.iter().any(|x| x == pool.key)
                {
                    zone_trace.active_coverages.push(pool.key.to_string());
                }
            }
        }

        if has_seg {
            run_hit_segment_post_blocks(world, squad, slot_idx, hit, is_reaction, c_rate);
        }
    }

    if hit.poise > 0.0 {
        apply_poise_and_check_stagger(
            world,
            slot_u8,
            squad,
            hit.poise,
            program_index,
            pending_events,
        );
    }

    if !is_reaction {
        if (slot_static.program.event_interest_mask & EventKind::HitDealt.bit()) != 0 {
            let mut hit_ev = BattleEvent::simple(
                EventHeader {
                    actor: Some(slot_u8),
                    instigator: Some(slot_u8),
                    controller: world.current_controller_slot(),
                    phase: EventPhase::AfterHit,
                    program_index,
                },
                EventKind::HitDealt,
            );
            hit_ev.skill_kind = Some(hit.kind);
            hit_ev.flag_a = hit.is_final_strike;
            hit_ev.flag_b = world.current_controller_slot() == slot_u8;
            hit_ev.flag_c = world.target.primary.active_inflict_elem() == Some(Elem::Cryst);
            dispatcher.dispatch_sync(world, EventPhase::AfterHit, hit_ev, pending_events, sink);
        }
        if c_rate > 0.0
            && (slot_static.program.event_interest_mask & EventKind::PostHitCrit.bit()) != 0
        {
            let mut crit_ev = BattleEvent::simple(
                EventHeader {
                    actor: Some(slot_u8),
                    instigator: Some(slot_u8),
                    controller: world.current_controller_slot(),
                    phase: EventPhase::AfterHit,
                    program_index,
                },
                EventKind::PostHitCrit,
            );
            crit_ev.skill_kind = Some(hit.kind);
            crit_ev.count = hits.min(255) as u8;
            crit_ev.scalar_a = c_rate;
            dispatcher.dispatch_sync(world, EventPhase::AfterHit, crit_ev, pending_events, sink);
        }
    }

    if S::SENSITIVITY
        && let Some(sens_arr) = sink.sensitivity_mut()
        && let Some(sens) = sens_arr.get_mut(slot_idx)
    {
        let active_pool_rate: f64 = world
            .target
            .damage_pools
            .iter()
            .filter(|p| p.expires_combat_ms > now && p.rate > 0.0)
            .map(|p| p.rate)
            .sum();
        let pool_amp = 1.0 + active_pool_rate;
        let team_total_expected = total_expected * pool_amp;
        let dmg_base_sum = (hits as f64) * base_expected * pool_amp;

        if runtime_atk > 1e-6 && hit.flat_damage == 0.0 {
            let atk_ratio = team_total_expected / runtime_atk;
            sens.d_flat_atk += (1.0 + ability_scalar) * atk_ratio;
            sens.d_atk_pct += (r.base_atk_total as f64) * (1.0 + ability_scalar) * atk_ratio;
            sens.d_ability_scalar += ((r.base_atk_total as f64) * (1.0 + zones.runtime_atk_pct)
                + r.flat_atk)
                * atk_ratio;
        }
        sens.d_elem_dmg[hit_elem.idx()] += dmg_base_sum;
        if is_spell {
            sens.d_spell_dmg += dmg_base_sum;
        }
        if zones.is_staggered {
            sens.d_broken_dmg += dmg_base_sum;
        }
        if !is_reaction {
            match hit.kind {
                HitSkillKind::Attack => sens.d_normal_dmg += dmg_base_sum,
                HitSkillKind::Battle => sens.d_battle_dmg += dmg_base_sum,
                HitSkillKind::Combo => sens.d_combo_dmg += dmg_base_sum,
                HitSkillKind::Ultimate => sens.d_ult_dmg += dmg_base_sum,
                HitSkillKind::Other => {}
            }
        }
        if crit_mult > 1e-6 {
            let pre_crit = team_total_expected / crit_mult;
            if r.crit_rate + zones.extra_crit_rate < 1.0 {
                sens.d_crit_rate += pre_crit * (r.crit_dmg + zones.extra_crit_dmg);
            }
            sens.d_crit_dmg += pre_crit * c_rate;
        }
        if is_reaction && arts_mult > 1e-6 {
            sens.d_arts_intensity += (team_total_expected / arts_mult) * 0.01;
        }
    }

    world.total_damage += total_expected;
    if is_reaction {
        world.active_slots_mut()[slot_idx].stats.reaction_damage += total_expected;
    } else {
        world.active_slots_mut()[slot_idx].stats.direct_damage += total_expected;
    }

    if S::ENABLED {
        let avg_wb = wb_sum / (hits as f64);
        let ctx = HitTraceContext {
            hit,
            slot_static,
            kind,
            is_reaction,
            now,
            elapsed_now,
            runtime_atk,
            runtime_atk_pct: zones.runtime_atk_pct,
            ability_scalar,
            level_coeff,
            arts_mult,
            crit_mult,
            dmg_bonus_mult: (1.0 + zones.dmg_bonus + avg_wb).max(0.0),
            amp_mult,
            vuln_mult,
            stagger_mult,
            def_mult,
            res_mult,
            base_res,
            eff_res,
            total_expected,
        };
        record_hit(
            sink,
            &ctx,
            zone_trace,
            sink.source().press_slot.map(|s| world.formation_slot(s)),
        );
    }

    total_expected
}

pub fn settle_fixed_true_damage<S: SimSink>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    order: FixedTrueDamageOrder,
    pending_events: &mut EventList,
    sink: &mut S,
) -> f64 {
    let source = sink.source();
    if order.poise > 0.0 {
        apply_poise_and_check_stagger(
            world,
            slot_idx as u8,
            squad,
            order.poise,
            source.program_index,
            pending_events,
        );
    }
    if order.amount <= 0.0 {
        return 0.0;
    }
    world.total_damage += order.amount;
    world.active_slots_mut()[slot_idx].stats.true_damage += order.amount;

    if S::ENABLED {
        sink.emit(SimEvent::HitDealt {
            program_index: source.program_index,
            press_slot: source.press_slot.map(|s| world.formation_slot(s)),
            slot: squad[slot_idx].slot,
            hit_key: order.hit_key,
            elem: squad[slot_idx].panel.report.element,
            kind: HitEventKind::FixedTrue,
            is_anchor_hit: false,
            is_final_strike: false,
            clock: world.clock,
            damage: order.amount,
            active_coverages: Vec::new(),
            breakdown_idx: None,
        });
    }

    order.amount
}
