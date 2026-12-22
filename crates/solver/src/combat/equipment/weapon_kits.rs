use crate::combat::api::Elem;
use crate::combat::operators::{
    BuffRequest, BuffStackMode, BuffStat, BuffTarget, ElemFilter, HitSkillKind, SkillMask,
};

use super::hooks::{GearBuffAppliedCtx, GearBuffBuf, GearCastStartCtx, GearHealCtx};
use super::state::{FixedStacks, WeaponLocalState, clamp_ms};
use super::weapons::{CompiledWeaponPassive, WeaponProcKind};

pub(super) fn on_skill_cast_start(
    ctx: &GearCastStartCtx<'_>,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    let now32 = clamp_ms(ctx.now_ms);
    match state {
        WeaponLocalState::CastOnceFlag { triggered } => *triggered = false,
        WeaponLocalState::JunctionPoint { cast_triggered, .. } => *cast_triggered = false,
        WeaponLocalState::JadeVessel {
            armed,
            until_ms,
            active_cast_armed,
            cast_triggered,
        } => {
            *cast_triggered = false;
            *active_cast_armed = false;
            if ctx.cast_kind == HitSkillKind::Combo && *armed && *until_ms > now32 {
                *active_cast_armed = true;
                *armed = false;
                *until_ms = 0;
            }
        }
        WeaponLocalState::GrandVision {
            armed,
            until_ms,
            armed_at_ms,
            active_cast_armed,
        } => {
            *active_cast_armed = false;
            if matches!(ctx.cast_kind, HitSkillKind::Battle | HitSkillKind::Ultimate)
                && *armed
                && *until_ms > now32
                && now32 > *armed_at_ms
            {
                *active_cast_armed = true;
                *armed = false;
                *until_ms = 0;
                *armed_at_ms = 0;
            }
        }
        _ => {}
    }

    let wp = ctx.weapon_passive;
    let slot_u8 = ctx.caster_slot;
    match wp.kind {
        WeaponProcKind::Jet
            if matches!(ctx.cast_kind, HitSkillKind::Battle | HitSkillKind::Combo) =>
        {
            let (key, val) = if ctx.cast_kind == HitSkillKind::Battle {
                ("wpn_jet_b", wp.vals[0])
            } else {
                ("wpn_jet_c", wp.vals[1])
            };
            if val > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(key, ElemFilter::AllSpell, val, 15_000),
                );
            }
        }
        WeaponProcKind::GoldenAge
            if ctx.cast_kind == HitSkillKind::Ultimate && wp.vals[0] > 0.0 =>
        {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
                    "wpn_golden_age_team",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::AllSpell,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        WeaponProcKind::Type42SolemnPhalanx if ctx.cast_kind == HitSkillKind::Ultimate => {
            let (wisd, will) = ctx.caster_wisd_will;
            if wisd >= will {
                if wp.vals[0] > 0.0 {
                    out.push(
                        slot_u8,
                        BuffRequest::self_dmg(
                            "wpn_type42_solemn_phalanx_self_spell",
                            ElemFilter::AllSpell,
                            wp.vals[0],
                            20_000,
                        ),
                    );
                }
                if wp.vals[2] > 0.0 {
                    out.push(
                        slot_u8,
                        BuffRequest::shared_gear(
                            "wpn_type42_solemn_phalanx_vuln_wisd",
                            BuffTarget::Enemy,
                            BuffStat::Vuln,
                            ElemFilter::AllSpell,
                            wp.vals[2],
                            20_000,
                        ),
                    );
                }
            } else {
                if wp.vals[1] > 0.0 {
                    out.push(
                        slot_u8,
                        BuffRequest::shared_gear(
                            "wpn_type42_solemn_phalanx_others_atk",
                            BuffTarget::OtherAllies,
                            BuffStat::AtkPct,
                            ElemFilter::All,
                            wp.vals[1],
                            20_000,
                        ),
                    );
                }
                if wp.vals[3] > 0.0 {
                    out.push(
                        slot_u8,
                        BuffRequest::shared_gear(
                            "wpn_type42_solemn_phalanx_vuln_will",
                            BuffTarget::Enemy,
                            BuffStat::Vuln,
                            ElemFilter::AllSpell,
                            wp.vals[3],
                            20_000,
                        ),
                    );
                }
            }
        }
        WeaponProcKind::Oblivion
            if matches!(ctx.cast_kind, HitSkillKind::Combo | HitSkillKind::Ultimate) =>
        {
            let (key, val) = if ctx.cast_kind == HitSkillKind::Ultimate {
                ("wpn_oblivion_u", wp.vals[0])
            } else {
                ("wpn_oblivion_c", wp.vals[1])
            };
            if val > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(key, ElemFilter::AllSpell, val, 20_000),
                );
            }
        }
        WeaponProcKind::Khravengger if ctx.cast_kind == HitSkillKind::Ultimate => {
            let val = wp.vals[0] + wp.vals[1];
            if val > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(
                        "wpn_khravengger_cryst",
                        ElemFilter::Exact(Elem::Cryst),
                        val,
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::ForgebornScathe
            if ctx.cast_kind == HitSkillKind::Ultimate && wp.vals[0] > 0.0 =>
        {
            out.push(
                slot_u8,
                BuffRequest::new(
                    "wpn_forgeborn_scathe_norm",
                    BuffTarget::SelfOnly,
                    BuffStat::DmgBonus(SkillMask::ATTACK),
                    ElemFilter::All,
                    wp.vals[0],
                    20_000,
                ),
            );
        }
        WeaponProcKind::BlessingOfLustrousCarmine if ctx.cast_kind == HitSkillKind::Ultimate => {
            if wp.vals[0] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_atk(
                        "wpn_blessing_of_lustrous_carmine_atk",
                        wp.vals[0],
                        20_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::shared_gear(
                        "wpn_blessing_of_lustrous_carmine_fire",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Fire),
                        wp.vals[1],
                        20_000,
                    ),
                );
            }
        }
        WeaponProcKind::ObjArtsIdentifier
            if ctx.cast_kind == HitSkillKind::Combo && wp.vals[0] > 0.0 =>
        {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
                    "wpn_obj_arts_identifier_team",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::All,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

pub(super) fn on_buff_applied(
    ctx: &GearBuffAppliedCtx<'_>,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    if ctx.req.target != BuffTarget::Enemy || ctx.req.stat != BuffStat::Vuln {
        return;
    }
    let wp = ctx.weapon_passive;
    let is_spell_vuln = ctx.req.elem_filter.matches_any_spell();
    let is_phys_vuln = ctx.req.elem_filter.matches(Elem::Physical);

    if is_spell_vuln
        && wp.kind == WeaponProcKind::JunctionPoint
        && ctx.active_cast == Some(HitSkillKind::Combo)
    {
        if !matches!(state, WeaponLocalState::JunctionPoint { .. }) {
            *state = WeaponLocalState::JunctionPoint {
                stacks: FixedStacks::default(),
                cast_triggered: false,
            };
        }
        if let WeaponLocalState::JunctionPoint {
            stacks,
            cast_triggered,
        } = state
            && !*cast_triggered
        {
            *cast_triggered = true;
            stacks.add_stack(2, ctx.now_ms, ctx.now_ms + 20_000);
        }
    }

    if is_spell_vuln
        && matches!(
            wp.kind,
            WeaponProcKind::DreamsOfTheStarryBeach | WeaponProcKind::DetonationUnit
        )
        && wp.vals[0] > 0.0
    {
        if !matches!(state, WeaponLocalState::CastOnceFlag { .. }) {
            *state = WeaponLocalState::CastOnceFlag { triggered: false };
        }
        if let WeaponLocalState::CastOnceFlag { triggered } = state
            && !*triggered
        {
            *triggered = true;
            out.push(
                ctx.owner_slot,
                BuffRequest::shared_gear(
                    "wpn_spell_taken_vuln",
                    BuffTarget::Enemy,
                    BuffStat::Vuln,
                    ElemFilter::AllSpell,
                    wp.vals[0],
                    15_000,
                ),
            );
        }
    }

    if is_phys_vuln {
        match wp.kind {
            WeaponProcKind::JadeVessel => {
                if !matches!(state, WeaponLocalState::JadeVessel { .. }) {
                    *state = WeaponLocalState::JadeVessel {
                        armed: false,
                        until_ms: 0,
                        active_cast_armed: false,
                        cast_triggered: false,
                    };
                }
                if let WeaponLocalState::JadeVessel {
                    armed,
                    until_ms,
                    cast_triggered,
                    ..
                } = state
                    && !*cast_triggered
                {
                    *cast_triggered = true;
                    if wp.vals[0] > 0.0 {
                        out.push(
                            ctx.owner_slot,
                            BuffRequest::shared_gear(
                                "wpn_jade_vessel_vuln",
                                BuffTarget::Enemy,
                                BuffStat::Vuln,
                                ElemFilter::All,
                                wp.vals[0],
                                15_000,
                            ),
                        );
                    }
                    if wp.vals[1] > 0.0 {
                        *armed = true;
                        *until_ms = clamp_ms(ctx.now_ms + 20_000);
                    }
                }
            }
            WeaponProcKind::MountainBearer => {
                if !matches!(state, WeaponLocalState::CastOnceFlag { .. }) {
                    *state = WeaponLocalState::CastOnceFlag { triggered: false };
                }
                if let WeaponLocalState::CastOnceFlag { triggered } = state
                    && !*triggered
                {
                    *triggered = true;
                    if ctx.active_cast == Some(HitSkillKind::Battle) && wp.vals[2] > 0.0 {
                        let dur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
                        out.push(
                            ctx.owner_slot,
                            BuffRequest::new(
                                "wpn_mountain_bearer_vuln_attr",
                                BuffTarget::SelfOnly,
                                BuffStat::AllAttrPct,
                                ElemFilter::All,
                                wp.vals[2],
                                dur,
                            ),
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn on_skill_sp_recovered(
    owner_slot: u8,
    wp: &CompiledWeaponPassive,
    out: &mut GearBuffBuf,
) {
    match wp.kind {
        WeaponProcKind::NeverRest => {
            if wp.vals[0] > 0.0 {
                out.push(
                    owner_slot,
                    BuffRequest::self_dmg(
                        "wpn_never_rest_self",
                        ElemFilter::Exact(Elem::Physical),
                        wp.vals[0],
                        20_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                out.push(
                    owner_slot,
                    BuffRequest::other_allies_dmg(
                        "wpn_never_rest_others",
                        ElemFilter::Exact(Elem::Physical),
                        wp.vals[1],
                        20_000,
                    ),
                );
            }
        }
        WeaponProcKind::ThermiteCutter if wp.vals[0] > 0.0 => out.push(
            owner_slot,
            BuffRequest::shared_gear(
                "wpn_thermite_cutter_team_atk",
                BuffTarget::AllAllies,
                BuffStat::AtkPct,
                ElemFilter::All,
                wp.vals[0],
                15_000,
            ),
        ),
        WeaponProcKind::SweetDeal if wp.vals[0] > 0.0 => {
            let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            let max_st = (wp.vals[3].round() as u8).clamp(1, 5);
            out.push(
                owner_slot,
                BuffRequest::team_atk("wpn_sweet_deal_atk", wp.vals[0], dur)
                    .with_stack_mode(BuffStackMode::SharedStack { max_stacks: max_st }),
            );
        }
        _ => {}
    }
}

pub(super) fn on_heal_proc(
    ctx: &GearHealCtx<'_>,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    let wp = ctx.weapon_passive;
    match wp.kind {
        WeaponProcKind::BedazzlingNightDebut if wp.vals[0] > 0.0 => {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            let max_st = (wp.vals[2].round() as usize).clamp(1, 4);
            if !matches!(state, WeaponLocalState::BedazzlingNightDebut { .. }) {
                *state = WeaponLocalState::BedazzlingNightDebut {
                    per_slot_stacks: [FixedStacks::default(); 4],
                };
            }
            if let WeaponLocalState::BedazzlingNightDebut { per_slot_stacks } = state {
                let ctrl = ctx.controller_slot as usize;
                for (tidx, slot_stacks) in per_slot_stacks
                    .iter_mut()
                    .enumerate()
                    .take(ctx.squad_len.min(4))
                {
                    if ctx.target_controller_only && tidx != ctrl {
                        continue;
                    }
                    slot_stacks.add_stack(max_st, ctx.now_ms, ctx.now_ms + dur);
                }
            }
        }
        WeaponProcKind::ChivalricVirtues if ctx.is_combo && wp.vals[0] > 0.0 => {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            out.push(
                ctx.healer_slot,
                BuffRequest::shared_gear(
                    "wpn_chivalric_virtues_team_atk",
                    BuffTarget::AllAllies,
                    BuffStat::AtkPct,
                    ElemFilter::All,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        _ => {}
    }
}
