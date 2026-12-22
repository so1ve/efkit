use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::GearPostHitCritCtx;
use crate::combat::equipment::hooks::{
    on_post_hit_crit, on_target_staggered, weapon_hit_segment_dmg_bonus, weapon_hit_segment_post,
};
use crate::combat::operators::{CombatFact, HitOrder, HitSkillKind};

use super::breakdown::{HitTraceContext, record_fixed_true_damage_trace, record_hit_trace};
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
    pending_facts: &mut Vec<CombatFact>,
) {
    if raw_poise <= 0.0 {
        return;
    }
    let now = world.clock.combat_ms;
    if world.target.stagger_until_ms > now {
        return;
    }
    let poise_bonus = squad
        .get(source_slot as usize)
        .map(|s| s.panel.report.poise_bonus)
        .unwrap_or(0.0);
    let added = raw_poise * (1.0 + poise_bonus);
    world.target.poise_current += added;
    if world.target.poise_current + 1e-6 >= world.target.poise_max {
        world.target.poise_current = world.target.poise_max;
        world.target.stagger_until_ms = now + 8_000;
        if let Some(s) = squad.get(source_slot as usize) {
            on_target_staggered(
                now,
                &s.panel.suit_passive,
                &mut world.active_slots_mut()[source_slot as usize].suit_rt,
            );
        }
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
    now: u64,
) {
    let panel = &slot_static.panel;
    let sw = &mut world.active_slots_mut()[slot_idx];
    on_post_hit_crit(
        &GearPostHitCritCtx {
            now_ms: now,
            hit_kind: hit.kind,
            hits,
            c_rate,
            weapon_passive: &panel.weapon_passive,
            suit_passive: &panel.suit_passive,
        },
        &mut sw.weapon_rt,
        &mut sw.suit_rt,
    );
}

pub fn deal_hit_damage(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    is_reaction: bool,
    pending_facts: &mut Vec<CombatFact>,
    observers: &mut SimObservers<'_>,
) -> f64 {
    if hit.mult <= 0.0 {
        if hit.poise > 0.0 {
            apply_poise_and_check_stagger(world, slot_idx as u8, squad, hit.poise, pending_facts);
        }
        return 0.0;
    }

    let now = world.clock.combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    let slot_u8 = slot_idx as u8;
    let slot_static = &squad[slot_idx];
    let panel = &slot_static.panel;
    let r = &panel.report;
    let hit_elem = hit.elem;
    let is_spell = hit_elem.is_spell();
    let trace_enabled = observers.trace_enabled();

    let (zones, mut zone_trace) =
        accumulate_hit_zones(world, slot_idx, squad, hit, is_reaction, trace_enabled);

    let attr_pct = world.runtime_all_attr_pct(slot_idx);
    let ability_scalar = r.ability_atk_scalar + panel.raw_ability_atk_scalar * attr_pct;
    let runtime_atk = ((r.base_atk_total as f64) * (1.0 + zones.runtime_atk_pct) + r.flat_atk)
        * (1.0 + ability_scalar);
    let level_coeff = if is_reaction {
        if is_spell {
            1.0 + ((slot_static.level as f64) - 1.0) / 196.0
        } else {
            1.0 + ((slot_static.level as f64) - 1.0) / 392.0
        }
    } else {
        1.0
    };
    let arts_mult = if is_reaction {
        1.0 + world.runtime_arts_intensity(slot_idx, squad) / 100.0
    } else {
        1.0
    };
    let c_rate = (r.crit_rate + zones.extra_crit_rate).clamp(0.0, 1.0);
    let crit_mult = 1.0 + c_rate * (r.crit_dmg + zones.extra_crit_dmg);
    let amp_mult = 1.0 + zones.amp;
    let vuln_mult = (1.0 + zones.vuln) * (1.0 + zones.status_taken);
    let stagger_mult = if zones.is_staggered { 1.3 } else { 1.0 };
    let def_mult = 100.0 / (100.0 + world.target.def);
    let base_res = world.target.base_res[hit_elem.idx()];
    let eff_res = (base_res - zones.shred).min(MAX_RESISTANCE);
    let res_mult = (1.0 - eff_res / 100.0).max(0.1);

    let hits = hit.hit_segments.max(1) as usize;
    let per_hit_mult = hit.mult / (hits as f64);
    let base_expected = runtime_atk
        * per_hit_mult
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
        let seg_dmg = base_expected * (1.0 + zones.dmg_bonus + wb_bonus);
        total_expected += seg_dmg;

        // Non-recursive DamageRecordingPool accumulation (e.g. 祀 笔意真伤池)
        for pool in &mut world.target.damage_pools {
            if pool.expires_combat_ms > now && pool.rate > 0.0 {
                pool.accumulated += seg_dmg * pool.rate;
            }
        }
        if trace_enabled {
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

    // Post-hit crit stack procs: M.I.警用 & 艺术暴君
    if !is_reaction && c_rate > 0.0 {
        apply_post_hit_crit_procs(world, slot_idx, slot_static, hit, hits, c_rate, now);
    }

    // Optional first-order partial derivatives for gear adaptation (skipped on beam hot path!)
    if let Some(sens_arr) = observers.sensitivity.as_deref_mut()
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

        if runtime_atk > 1e-6 {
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
    if world.in_burst_section {
        world.burst_damage += total_expected;
    }
    if is_reaction {
        world.active_slots_mut()[slot_idx].stats.reaction_damage += total_expected;
    } else {
        world.active_slots_mut()[slot_idx].stats.direct_damage += total_expected;
    }

    if let Some(trace_sink) = observers.trace_mut() {
        let avg_wb = wb_sum / (hits as f64);
        let ctx = HitTraceContext {
            hit,
            slot_static,
            slot_u8,
            is_reaction,
            now,
            elapsed_now,
            runtime_atk,
            runtime_atk_pct: zones.runtime_atk_pct,
            ability_scalar,
            level_coeff,
            arts_mult,
            crit_mult,
            dmg_bonus_mult: 1.0 + zones.dmg_bonus + avg_wb,
            amp_mult,
            vuln_mult,
            stagger_mult,
            def_mult,
            res_mult,
            base_res,
            eff_res,
            total_expected,
        };
        record_hit_trace(trace_sink, &ctx, zone_trace);
    }

    total_expected
}

pub fn settle_fixed_true_damage(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    order: FixedTrueDamageOrder,
    pending_facts: &mut Vec<CombatFact>,
    observers: &mut SimObservers<'_>,
) -> f64 {
    if order.poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_idx as u8, squad, order.poise, pending_facts);
    }
    if order.amount <= 0.0 {
        return 0.0;
    }
    // IMPORTANT: True damage pool settlement does NOT recursively re-record into any DamageRecordingPool!
    world.total_damage += order.amount;
    if world.in_burst_section {
        world.burst_damage += order.amount;
    }
    world.active_slots_mut()[slot_idx].stats.true_damage += order.amount;

    if let Some(trace_sink) = observers.trace_mut() {
        record_fixed_true_damage_trace(
            world,
            trace_sink,
            slot_idx,
            &squad[slot_idx],
            order.amount,
            order.hit_key,
        );
    }

    order.amount
}
