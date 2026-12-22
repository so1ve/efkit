use crate::combat::api::Elem;
use crate::combat::operators::HitSkillKind;

use super::hooks::{
    GearHitCtx, GearHitDmgMods, GearPostHitCritCtx, GearPreBuffCtx, GearPreBuffStats,
};
use super::state::{WeaponLocalState, WeightedStacks10, clamp_ms};
use super::weapons::{CompiledWeaponPassive, WeaponProcKind};

#[inline]
pub(super) fn clear_expired_state(state: &mut WeaponLocalState, now_ms: u64) {
    let now32 = clamp_ms(now_ms);
    match state {
        WeaponLocalState::LupineScarlet {
            stacks,
            crit_milli,
            fury_until_ms,
        } if *fury_until_ms > 0 && now32 >= *fury_until_ms => {
            *stacks = 0;
            *crit_milli = 0;
            *fury_until_ms = 0;
        }
        WeaponLocalState::GrandVision {
            armed,
            until_ms,
            armed_at_ms,
            ..
        } if *until_ms > 0 && now32 >= *until_ms => {
            *armed = false;
            *until_ms = 0;
            *armed_at_ms = 0;
        }
        WeaponLocalState::JadeVessel {
            armed, until_ms, ..
        } if *until_ms > 0 && now32 >= *until_ms => {
            *armed = false;
            *until_ms = 0;
        }
        _ => {}
    }
}

pub(super) fn pre_buff_hit_stats(ctx: &GearPreBuffCtx<'_>, out: &mut GearPreBuffStats) {
    let wp = ctx.weapon_passive;
    if wp.kind == WeaponProcKind::SunderingSteel
        && wp.vals[0] > 0.0
        && let WeaponLocalState::SunderingSteel { stacks, .. } = ctx.weapon_state
    {
        out.atk_pct += wp.vals[0] * (stacks.count(ctx.now_ms) as f64);
    }

    let len = ctx.team_weapons.len.min(4);
    for (other_idx, entry) in ctx.team_weapons.slots[..len].iter().enumerate() {
        let Some((other_wp, other_st)) = entry else {
            continue;
        };
        if other_wp.kind == WeaponProcKind::JunctionPoint
            && let WeaponLocalState::JunctionPoint { stacks, .. } = other_st
        {
            let st = stacks.count(ctx.now_ms) as f64;
            if st > 0.0 {
                out.atk_pct += if other_idx == ctx.attacker_slot {
                    other_wp.vals[0] * st
                } else {
                    other_wp.vals[1] * st
                };
            }
        }
    }

    let mut bnd_step_val = 0.0_f64;
    let mut bnd_max_st = 4u8;
    let mut bnd_active_st = 0u8;
    for entry in &ctx.team_weapons.slots[..len] {
        let Some((other_wp, other_st)) = entry else {
            continue;
        };
        if other_wp.kind == WeaponProcKind::BedazzlingNightDebut
            && let WeaponLocalState::BedazzlingNightDebut { per_slot_stacks } = other_st
            && ctx.attacker_slot < 4
        {
            let c = per_slot_stacks[ctx.attacker_slot].count(ctx.now_ms);
            if c > 0 {
                bnd_step_val = bnd_step_val.max(other_wp.vals[0]);
                bnd_max_st = (other_wp.vals[2].round() as u8).clamp(1, 4);
                bnd_active_st = bnd_active_st.saturating_add(c);
            }
        }
    }
    if bnd_step_val > 0.0 && bnd_active_st > 0 {
        out.atk_pct += bnd_step_val * (bnd_active_st.min(bnd_max_st) as f64);
    }
}

pub(super) fn post_buff_hit_dmg_mods(
    ctx: &GearHitCtx<'_>,
    state: &mut WeaponLocalState,
    out: &mut GearHitDmgMods,
) {
    let wp = ctx.weapon_passive;
    let now32 = clamp_ms(ctx.now_ms);
    match wp.kind {
        WeaponProcKind::ArtzyTyrannical if ctx.hit_elem == Elem::Cryst && wp.vals[0] > 0.0 => {
            if let WeaponLocalState::ArtzyTyrannical { stacks, .. } = state {
                let w = stacks.weighted_stacks(ctx.now_ms, 3);
                if w > 0.0 {
                    out.add_traced("wpn_artzy_tyrannical", wp.vals[0] * w);
                }
            }
        }
        WeaponProcKind::PhantomPain if ctx.hit_elem == Elem::Physical && wp.vals[0] > 0.0 => {
            if let WeaponLocalState::PhantomPain { stacks } = state {
                let st = stacks.count(ctx.now_ms) as f64;
                if st > 0.0 {
                    out.add_traced("wpn_phantom_pain", wp.vals[0] * st);
                }
            }
        }
        WeaponProcKind::LoneBarge
            if !ctx.is_reaction
                && ctx.hit_kind == HitSkillKind::Battle
                && ctx.hit_elem == Elem::Pulse
                && wp.vals[0] > 0.0 =>
        {
            if let WeaponLocalState::LoneBarge { stacks } = state {
                let st = stacks.count(ctx.now_ms) as f64;
                if st > 0.0 {
                    out.add_traced("wpn_lone_barge", wp.vals[0] * st);
                }
            }
        }
        WeaponProcKind::MountainBearer if ctx.target_break_stacks > 0 && wp.vals[0] > 0.0 => {
            out.add_traced("wpn_mountain_bearer_break", wp.vals[0]);
        }
        WeaponProcKind::JadeVessel if !ctx.is_reaction && ctx.hit_kind == HitSkillKind::Combo => {
            if let WeaponLocalState::JadeVessel {
                armed,
                until_ms,
                active_cast_armed,
                ..
            } = state
            {
                if *active_cast_armed && wp.vals[1] > 0.0 {
                    out.dmg_bonus += wp.vals[1];
                } else if *armed && *until_ms > now32 && wp.vals[1] > 0.0 {
                    out.dmg_bonus += wp.vals[1];
                    *armed = false;
                    *until_ms = 0;
                }
            }
        }
        WeaponProcKind::GrandVision
            if !ctx.is_reaction
                && matches!(ctx.hit_kind, HitSkillKind::Battle | HitSkillKind::Ultimate)
                && ctx.hit_elem == Elem::Physical =>
        {
            if let WeaponLocalState::GrandVision {
                armed,
                until_ms,
                armed_at_ms,
                active_cast_armed,
            } = state
            {
                if *active_cast_armed && wp.vals[0] > 0.0 {
                    out.dmg_bonus += wp.vals[0];
                } else if *armed && *until_ms > now32 && now32 > *armed_at_ms && wp.vals[0] > 0.0 {
                    out.dmg_bonus += wp.vals[0];
                    *armed = false;
                    *until_ms = 0;
                    *armed_at_ms = 0;
                }
            }
        }
        _ => {}
    }
}

#[inline]
pub(super) fn hit_segment_dmg_bonus(
    wp: &CompiledWeaponPassive,
    state: &WeaponLocalState,
    hit_elem: Elem,
    now_ms: u64,
) -> f64 {
    if wp.kind == WeaponProcKind::LupineScarlet
        && hit_elem == Elem::Physical
        && let WeaponLocalState::LupineScarlet {
            stacks,
            fury_until_ms,
            ..
        } = state
    {
        let max_st = (wp.vals[2].round() as u8).max(1);
        let mut b = wp.vals[0] * ((*stacks).min(max_st) as f64);
        if *fury_until_ms > clamp_ms(now_ms) {
            b += wp.vals[1];
        }
        return b;
    }
    0.0
}

#[inline]
pub(super) fn hit_segment_post(
    wp: &CompiledWeaponPassive,
    state: &mut WeaponLocalState,
    c_rate: f64,
    now_ms: u64,
) {
    if wp.kind != WeaponProcKind::LupineScarlet {
        return;
    }
    if !matches!(state, WeaponLocalState::LupineScarlet { .. }) {
        *state = WeaponLocalState::LupineScarlet {
            stacks: 0,
            crit_milli: 0,
            fury_until_ms: 0,
        };
    }
    if let WeaponLocalState::LupineScarlet {
        stacks,
        crit_milli,
        fury_until_ms,
    } = state
    {
        let max_st = (wp.vals[2].round() as u8).max(1);
        let dur_ms = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
        let now32 = clamp_ms(now_ms);
        *crit_milli += (c_rate * 1000.0).round() as u32;
        while *crit_milli >= 1000 {
            *crit_milli -= 1000;
            if *stacks < max_st {
                *stacks += 1;
            }
            if *stacks >= max_st && *fury_until_ms <= now32 {
                *fury_until_ms = clamp_ms(now_ms + dur_ms);
            }
        }
    }
}

pub(super) fn on_post_hit_crit(ctx: &GearPostHitCritCtx<'_>, state: &mut WeaponLocalState) {
    let wp = ctx.weapon_passive;
    if wp.kind != WeaponProcKind::ArtzyTyrannical
        || !matches!(ctx.hit_kind, HitSkillKind::Battle | HitSkillKind::Combo)
        || wp.vals[0] <= 0.0
    {
        return;
    }
    if !matches!(state, WeaponLocalState::ArtzyTyrannical { .. }) {
        *state = WeaponLocalState::ArtzyTyrannical {
            stacks: WeightedStacks10::default(),
            icd_until_ms: 0,
        };
    }
    if let WeaponLocalState::ArtzyTyrannical {
        stacks,
        icd_until_ms,
    } = state
        && clamp_ms(ctx.now_ms) >= *icd_until_ms
    {
        *icd_until_ms = clamp_ms(ctx.now_ms + 100);
        let proc_prob = 1.0 - (1.0 - ctx.c_rate).powi(ctx.hits as i32);
        stacks.add_weighted_stack(3, ctx.now_ms, ctx.now_ms + 30_000, proc_prob);
    }
}
