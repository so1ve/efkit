use crate::combat::engine::observers::{HitEventKind, SimEvent, SimSink};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::GearPostHitCritCtx;
use crate::combat::equipment::hooks::{
    WeaponEvent, on_post_hit_crit, weapon_hit_segment_dmg_bonus, weapon_hit_segment_post,
};
use crate::combat::operators::{CombatFact, HitOrder, HitSkillKind};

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
    pending_facts: &mut crate::combat::operators::FactList,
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
    if let Some(enemy) = enemy {
        for pct in &enemy.poise_knots {
            let threshold = pct * world.target.poise_max;
            if before < threshold && world.target.poise_current >= threshold {
                pending_facts.push(CombatFact::StaggerNodeReached);
            }
        }
    }
    if world.target.poise_current + 1e-6 >= world.target.poise_max {
        world.target.poise_current = world.target.poise_max;
        let duration = enemy.and_then(|e| e.stagger_seconds).unwrap_or(8.0);
        world.target.stagger_until_ms = now + (duration * 1000.0).round() as u64;
        world.target.finisher_ready = world.target.conditions.enable_finisher;
        pending_facts.push(CombatFact::TargetStaggered);
    }
}

#[inline]
fn apply_post_hit_crit_procs(
    world: &mut WorldState,
    slot_idx: usize,
    slot_static: &SquadSlotStatic,
    hit: &HitOrder,
    hits: usize,
    c_rate: f64,
) {
    let panel = &slot_static.panel;
    let event = world.gear_event();
    let sw = &mut world.active_slots_mut()[slot_idx];
    on_post_hit_crit(
        &GearPostHitCritCtx {
            event,
            hit_kind: hit.kind,
            hits,
            c_rate,
            suit_passive: &panel.suit_passive,
        },
        &mut sw.weapon_rt,
        &mut sw.suit_rt,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    Direct,
    Physical,
    Arts,
}

pub fn deal_hit_damage<S: SimSink>(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    kind: DamageKind,
    pending_facts: &mut crate::combat::operators::FactList,
    sink: &mut S,
) -> f64 {
    if hit.mult <= 0.0 && hit.flat_damage <= 0.0 {
        if hit.poise > 0.0 {
            apply_poise_and_check_stagger(world, slot_idx as u8, squad, hit.poise, pending_facts);
        }
        return 0.0;
    }

    let mut boosted;
    let hit = if hit.is_final_strike && world.current_controller_slot() == slot_idx as u8 {
        pending_facts.push(CombatFact::FinalStrikeImpact {
            controller_slot: slot_idx as u8,
            infliction: world.target.primary.active_inflict_elem(),
            frozen: world.target.primary.is_frozen(world.clock.combat_ms),
            target_was_clean: world.target.break_stacks == 0
                && world.target.primary.inflict_stacks == 0,
        });
        boosted = hit.clone();
        boosted.poise *= 1.0 + squad[slot_idx].panel.weapon_passive.final_strike_poise();
        for buff in &world.buffs {
            if let crate::combat::operators::BuffStat::FinalStrike { poise } = buff.stat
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
        sink.wants_hud_snapshots(),
    );

    if zones.amp > 0.0
        && matches!(
            hit.kind,
            HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
        )
    {
        pending_facts.push(CombatFact::AmplifiedSkillHit {
            source_slot: slot_u8,
        });
    }
    let attr_pct = world.runtime_all_attr_pct(slot_idx);
    let ability_scalar = panel.ability_scalar(attr_pct);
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
        1.0 + world.runtime_arts_intensity(slot_idx, squad) / 100.0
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

    for _ in 0..hits {
        let wb_bonus = weapon_hit_segment_dmg_bonus(
            &panel.weapon_passive,
            &world.active_slots()[slot_idx].weapon_rt,
            hit_elem,
            now,
        );
        wb_sum += wb_bonus;
        let seg_dmg = base_expected * (1.0 + zones.dmg_bonus + wb_bonus).max(0.0);
        total_expected += seg_dmg;

        // Exclude subsequent true damage settlements from the pool.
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

        weapon_hit_segment_post(
            &panel.weapon_passive,
            &mut world.active_slots_mut()[slot_idx].weapon_rt,
            c_rate,
            now,
        );
    }

    // Apply poise AFTER damage calculation (matching official hit resolution order)
    if hit.poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_u8, squad, hit.poise, pending_facts);
    }

    if !is_reaction && panel.weapon_passive.listens_to_hit() {
        crate::combat::engine::reactions::weapon_event(
            world,
            slot_idx,
            squad,
            WeaponEvent::Hit {
                kind: hit.kind,
                final_strike: hit.is_final_strike,
                controller: world.current_controller_slot() == slot_u8,
                cold: world.target.primary.active_inflict_elem()
                    == Some(crate::combat::api::Elem::Cryst),
            },
            sink,
        );
    }
    // Apply crit stacks after damage.
    if !is_reaction && c_rate > 0.0 {
        apply_post_hit_crit_procs(world, slot_idx, slot_static, hit, hits, c_rate);
    }

    // Optional first-order partial derivatives for gear adaptation (skipped on beam hot path!)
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
    pending_facts: &mut crate::combat::operators::FactList,
    sink: &mut S,
) -> f64 {
    if order.poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_idx as u8, squad, order.poise, pending_facts);
    }
    if order.amount <= 0.0 {
        return 0.0;
    }
    // IMPORTANT: True damage pool settlement does NOT recursively re-record into any DamageRecordingPool!
    world.total_damage += order.amount;
    world.active_slots_mut()[slot_idx].stats.true_damage += order.amount;

    if S::ENABLED {
        let source = sink.source();
        sink.emit(SimEvent::HitDealt {
            program_index: source.program_index,
            press_slot: source.press_slot.map(|s| world.formation_slot(s)),
            slot: squad[slot_idx].slot,
            target_index: 0,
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
