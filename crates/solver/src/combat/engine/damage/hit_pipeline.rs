use crate::combat::api::Elem;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{CombatFact, HitOrder, HitSkillKind};

use super::breakdown::{HitTraceContext, record_fixed_true_damage_trace, record_hit_trace};
use super::zones::accumulate_hit_zones;

const MAX_RESISTANCE: f64 = 90.0;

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
        // 轻超域 (suit_poise01) extra phys dmg on stagger!
        if let Some(s) = squad.get(source_slot as usize)
            && s.panel.suit_passive.kind == SuitProcKind::Aethertech
        {
            let rt = &mut world.slots[source_slot as usize].suit_rt;
            rt.stacks.add_stack(4, now, now + 15_000);
            rt.stacks.extra_until_ms = rt.stacks.extra_until_ms.max(now + 10_000);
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
    if panel.suit_passive.kind == SuitProcKind::MiSecurity {
        let mut rem = (hits as f64) * c_rate;
        while rem > 1e-6 {
            let w = rem.min(1.0);
            world.slots[slot_idx]
                .suit_rt
                .stacks
                .add_weighted_stack(5, now, now + 5_000, w);
            rem -= w;
        }
    }
    if panel.weapon_passive.kind == WeaponProcKind::ArtzyTyrannical
        && matches!(hit.kind, HitSkillKind::Battle | HitSkillKind::Combo)
        && panel.weapon_passive.vals[0] > 0.0
    {
        let wrt = &mut world.slots[slot_idx].weapon_rt;
        if now >= wrt.stacks.icd_until_ms {
            wrt.stacks.icd_until_ms = now + 100;
            let proc_prob = 1.0 - (1.0 - c_rate).powi(hits as i32);
            wrt.stacks
                .add_weighted_stack(3, now, now + 30_000, proc_prob);
        }
    }
}

pub fn deal_hit_damage(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    is_reaction: bool,
    pending_facts: &mut Vec<CombatFact>,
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

    let (zones, mut trace) = accumulate_hit_zones(world, slot_idx, squad, hit, is_reaction);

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
    let is_lupine_scarlet = panel.weapon_passive.kind == WeaponProcKind::LupineScarlet;
    let wb_vals = panel.weapon_passive.vals;

    for _ in 0..hits {
        let wb_bonus = if is_lupine_scarlet && hit_elem == Elem::Physical {
            let wrt = &world.slots[slot_idx].weapon_rt;
            let max_st = (wb_vals[2].round() as u8).max(1);
            let mut b = wb_vals[0] * (wrt.lupine_scarlet_stacks.min(max_st) as f64);
            if wrt.lupine_scarlet_fury_until_ms > now {
                b += wb_vals[1];
            }
            b
        } else {
            0.0
        };
        wb_sum += wb_bonus;
        let seg_dmg = base_expected * (1.0 + zones.dmg_bonus + wb_bonus);
        total_expected += seg_dmg;

        // Non-recursive DamageRecordingPool accumulation (e.g. 祀 笔意真伤池)
        for pool in &mut world.target.damage_pools {
            if pool.expires_combat_ms > now && pool.rate > 0.0 {
                pool.accumulated += seg_dmg * pool.rate;
            }
        }
        if world.trace.enabled {
            for pool in &world.target.damage_pools {
                if pool.expires_combat_ms > now
                    && !trace.active_coverages.iter().any(|x| x == pool.label)
                {
                    trace.active_coverages.push(pool.label.to_string());
                }
            }
        }

        if is_lupine_scarlet {
            let wrt = &mut world.slots[slot_idx].weapon_rt;
            let max_st = (wb_vals[2].round() as u8).max(1);
            let dur_ms = (wb_vals[3].max(5.0) * 1000.0).round() as u64;
            wrt.lupine_scarlet_crit_milli += (c_rate * 1000.0).round() as u32;
            while wrt.lupine_scarlet_crit_milli >= 1000 {
                wrt.lupine_scarlet_crit_milli -= 1000;
                if wrt.lupine_scarlet_stacks < max_st {
                    wrt.lupine_scarlet_stacks += 1;
                }
                if wrt.lupine_scarlet_stacks >= max_st && wrt.lupine_scarlet_fury_until_ms <= now {
                    wrt.lupine_scarlet_fury_until_ms = now + dur_ms;
                }
            }
        }
    }

    // Apply poise AFTER damage calculation (matching official hit resolution order)
    if hit.poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_u8, squad, hit.poise, pending_facts);
    }

    // Post-hit crit stack procs: M.I.警用 & 艺术暴君
    if !is_reaction && c_rate > 0.0 {
        apply_post_hit_crit_procs(world, slot_idx, slot_static, hit, hits, c_rate, now);
    }

    // Bookkeeping totals & exact first-order partial derivatives for gear adaptation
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

    {
        let sens = &mut world.slots[slot_idx].stats.sensitivity;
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
        world.slots[slot_idx].stats.reaction_damage += total_expected;
    } else {
        world.slots[slot_idx].stats.direct_damage += total_expected;
    }

    if world.trace.enabled {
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
        record_hit_trace(world, &ctx, trace);
    }

    total_expected
}

pub fn settle_fixed_true_damage(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    amount: f64,
    poise: f64,
    label: &'static str,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    if poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_idx as u8, squad, poise, pending_facts);
    }
    if amount <= 0.0 {
        return 0.0;
    }
    // IMPORTANT: True damage pool settlement does NOT recursively re-record into any DamageRecordingPool!
    world.total_damage += amount;
    if world.in_burst_section {
        world.burst_damage += amount;
    }
    world.slots[slot_idx].stats.true_damage += amount;

    if world.trace.enabled {
        record_fixed_true_damage_trace(world, slot_idx, &squad[slot_idx], amount, label);
    }

    amount
}
