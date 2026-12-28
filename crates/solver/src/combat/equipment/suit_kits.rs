use crate::combat::api::{BuffTarget, Elem, ElemFilter};
use crate::combat::operators::{
    ArtsAnomalyKind, BuffConsumeOn, BuffRequest, BuffStackMode, BuffStat, HitOrder, HitSkillKind,
    SkillMask, StatusEffectKind,
};

use super::hooks::{
    GearBuffBuf, GearEvent, GearExtraHits, GearHitCtx, GearHitDmgMods, GearPostHitCritCtx,
    GearPreBuffStats, SuitEvent,
};
use super::state::{SuitLocalState, clamp_ms};
use super::suits::{
    CompiledSuitPassive, SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG, SUIT_BUFF_FRONTIERS_TEAM_DMG,
    SUIT_BUFF_LYNX_DMG_RED,
};

fn try_trigger_eternal_xiranite(owner_slot: u8, sp: &CompiledSuitPassive, out: &mut GearBuffBuf) {
    if let CompiledSuitPassive::EternalXiranite { others_dmg, dur_ms } = *sp {
        out.push((
            owner_slot,
            BuffRequest::shared_gear(
                SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG,
                BuffTarget::OtherAllies,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::All,
                others_dmg,
                dur_ms,
            ),
        ));
    }
}

pub(super) fn on_suit_event(
    owner_slot: u8,
    event: GearEvent,
    suit_event: SuitEvent<'_>,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
    out: &mut GearBuffBuf,
) {
    use CompiledSuitPassive::*;
    match suit_event {
        SuitEvent::CastStart { kind, squad_suits } => {
            // Type 50 Yinglung can trigger on a teammate's Battle cast.
            if kind == HitSkillKind::Battle {
                for &(member_slot, member_suit) in squad_suits {
                    if let Type50Yinglung { combo_dmg } = member_suit {
                        out.push((
                            member_slot,
                            BuffRequest::new(
                                "suit_type50_yinglung_next_combo",
                                BuffTarget::SelfOnly,
                                BuffStat::DmgBonus(SkillMask::COMBO),
                                ElemFilter::All,
                                combo_dmg,
                                u64::from(u32::MAX),
                            )
                            .with_stack_mode(BuffStackMode::OwnerStack { max_stacks: 3 })
                            .with_consume_on(BuffConsumeOn::NextCast(HitSkillKind::Combo)),
                        ));
                    }
                }
            }
            match (*sp, kind) {
                (Bonekrusha { battle_dmg }, HitSkillKind::Combo) => {
                    out.push((
                        owner_slot,
                        BuffRequest::new(
                            "suit_bonekrusha_cross_skill",
                            BuffTarget::SelfOnly,
                            BuffStat::DmgBonus(SkillMask::BATTLE),
                            ElemFilter::All,
                            battle_dmg,
                            u64::from(u32::MAX),
                        )
                        .with_stack_mode(BuffStackMode::OwnerStack { max_stacks: 2 })
                        .with_consume_on(BuffConsumeOn::NextCast(HitSkillKind::Battle)),
                    ));
                }
                (Qingbo { .. }, HitSkillKind::Combo) => {
                    if let SuitLocalState::Qingbo { stacks } = state {
                        stacks.add_stack(2, event.now_ms, event.now_ms + 15_000);
                    }
                }
                _ => {}
            }
        }
        SuitEvent::StatusEffect(kind) => {
            if matches!(kind, StatusEffectKind::Shelter | StatusEffectKind::Weaken) {
                try_trigger_eternal_xiranite(owner_slot, sp, out);
            }
        }
        SuitEvent::BuffApplied(stat) => {
            if matches!(stat, BuffStat::Amp | BuffStat::Vuln) {
                try_trigger_eternal_xiranite(owner_slot, sp, out);
            }
        }
        SuitEvent::SkillSpRecovered => {
            if let Frontiers { team_dmg, dur_ms } = *sp {
                out.push((
                    owner_slot,
                    BuffRequest::shared_gear(
                        SUIT_BUFF_FRONTIERS_TEAM_DMG,
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::All,
                        team_dmg,
                        dur_ms,
                    ),
                ));
            }
        }
        SuitEvent::Healed { recipient } => {
            if let Lynx {
                dmg_red,
                overheal_dmg_red,
                dur_ms,
            } = *sp
                && dmg_red > 0.0
            {
                let red = if event.conditions.assume_overheal {
                    overheal_dmg_red
                } else {
                    dmg_red
                };
                out.push((
                    owner_slot,
                    BuffRequest::shared_gear(
                        SUIT_BUFF_LYNX_DMG_RED,
                        BuffTarget::Slot(recipient),
                        BuffStat::DmgReduction,
                        ElemFilter::All,
                        red,
                        dur_ms,
                    ),
                ));
            }
        }
        SuitEvent::ArtsBurst {
            elem,
            same_elem_new_stacks,
        } => match *sp {
            TideSurge { spell_dmg } if same_elem_new_stacks >= 2 => {
                out.push((
                    owner_slot,
                    BuffRequest::self_dmg(
                        "suit_tide_surge_spell",
                        ElemFilter::AllSpell,
                        spell_dmg,
                        15_000,
                    ),
                ));
            }
            DeepRampart { .. } if matches!(elem, Elem::Natural | Elem::Cryst) => {
                if let SuitLocalState::DeepRampart {
                    stacks,
                    icd_until_ms,
                } = state
                    && clamp_ms(event.now_ms) >= *icd_until_ms
                {
                    *icd_until_ms = clamp_ms(event.now_ms + 100);
                    stacks.add_stack(3, event.now_ms, event.now_ms + 20_000);
                }
            }
            _ => {}
        },
        SuitEvent::ArtsAnomalyApplied(kind) => match (kind, *sp) {
            (ArtsAnomalyKind::Burning, HotWork { fire_dmg, .. }) => out.push((
                owner_slot,
                BuffRequest::self_dmg(
                    "suit_hot_work_fire",
                    ElemFilter::Exact(Elem::Fire),
                    fire_dmg,
                    10_000,
                ),
            )),
            (ArtsAnomalyKind::Corrupt, HotWork { nature_dmg, .. }) => out.push((
                owner_slot,
                BuffRequest::self_dmg(
                    "suit_hot_work_nat",
                    ElemFilter::Exact(Elem::Natural),
                    nature_dmg,
                    10_000,
                ),
            )),
            (ArtsAnomalyKind::Conduct, PulserLabs { pulse_dmg, .. }) => out.push((
                owner_slot,
                BuffRequest::self_dmg(
                    "suit_pulser_labs_pulse",
                    ElemFilter::Exact(Elem::Pulse),
                    pulse_dmg,
                    10_000,
                ),
            )),
            (ArtsAnomalyKind::Frozen, PulserLabs { cryst_dmg, .. }) => out.push((
                owner_slot,
                BuffRequest::self_dmg(
                    "suit_pulser_labs_cryst",
                    ElemFilter::Exact(Elem::Cryst),
                    cryst_dmg,
                    10_000,
                ),
            )),
            _ => {}
        },
        SuitEvent::ArtsConsumed { kind, levels } => {
            if matches!(*sp, Xiranflow { .. })
                && matches!(kind, ArtsAnomalyKind::Conduct | ArtsAnomalyKind::Corrupt)
                && let SuitLocalState::Xiranflow { stacks } = state
            {
                for _ in 0..levels {
                    stacks.add_stack(3, event.now_ms, event.now_ms + 25_000);
                }
            }
        }
        SuitEvent::PhysBreakApplied { new_stacks } => {
            if let Aethertech { dur_ms, .. } = *sp
                && let SuitLocalState::Aethertech {
                    stacks,
                    extra_until_ms,
                } = state
            {
                stacks.add_stack(4, event.now_ms, event.now_ms + dur_ms);
                if new_stacks == 4 {
                    *extra_until_ms = clamp_ms(event.now_ms + 10_000);
                }
            }
        }
        SuitEvent::PhysBreakConsumed { consumed, enhanced } => {
            if let GrizzledEdge {
                phys_dmg_per_stack,
                enhanced_mult,
            } = *sp
            {
                let mult = if enhanced { enhanced_mult } else { 1.0 };
                out.push((
                    owner_slot,
                    BuffRequest::self_dmg(
                        "suit_grizzled_edge_phys",
                        ElemFilter::Exact(Elem::Physical),
                        phys_dmg_per_stack * f64::from(consumed) * mult,
                        20_000,
                    ),
                ));
            }
        }
    }
}

pub(super) fn on_phys_anomaly_extra_hits(
    now_ms: u64,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
    out: &mut GearExtraHits,
) {
    if let CompiledSuitPassive::Swordmancer {
        atk_scale,
        poise,
        cd_ms,
    } = *sp
        && let SuitLocalState::Swordmancer { cd_until_ms } = state
        && clamp_ms(now_ms) >= *cd_until_ms
    {
        *cd_until_ms = clamp_ms(now_ms + cd_ms);
        out.push(HitOrder::new(
            Elem::Physical,
            atk_scale,
            HitSkillKind::Other,
            "suit_heavy_shockwave",
            poise,
        ));
    }
}

#[inline]
pub(super) fn runtime_crit_rate_bonus(
    sp: &CompiledSuitPassive,
    state: &SuitLocalState,
    now_ms: u64,
) -> f64 {
    if let CompiledSuitPassive::MiSecurity { full_crit_rate, .. } = *sp
        && let SuitLocalState::MiSecurity { stacks } = state
    {
        return full_crit_rate * stacks.full_probability(now_ms);
    }
    0.0
}

#[inline]
pub(super) fn runtime_arts_intensity_bonus(
    sp: &CompiledSuitPassive,
    state: &SuitLocalState,
    now_ms: u64,
) -> f64 {
    if let CompiledSuitPassive::DeepRampart { arts_per_stack } = *sp
        && let SuitLocalState::DeepRampart { stacks, .. } = state
    {
        return f64::from(stacks.count(now_ms)) * arts_per_stack;
    }
    0.0
}

#[inline]
pub(super) fn pre_buff_hit_stats(
    now_ms: u64,
    sp: &CompiledSuitPassive,
    state: &SuitLocalState,
    out: &mut GearPreBuffStats,
) {
    if let CompiledSuitPassive::MiSecurity {
        atk_per_stack,
        full_crit_rate,
        ..
    } = *sp
        && let SuitLocalState::MiSecurity { stacks } = state
    {
        let (expected, full_prob) = stacks.expected_and_full(now_ms, 5);
        out.atk_pct += atk_per_stack * expected;
        out.crit_rate += full_crit_rate * full_prob;
    }
}

pub(super) fn post_buff_hit_dmg_mods(
    ctx: &GearHitCtx<'_>,
    state: &SuitLocalState,
    out: &mut GearHitDmgMods,
) {
    match *ctx.suit_passive {
        CompiledSuitPassive::Qingbo { skill_dmg }
            if !ctx.is_reaction
                && matches!(
                    ctx.hit_kind,
                    HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
                ) =>
        {
            if let SuitLocalState::Qingbo { stacks } = state {
                let st = f64::from(stacks.count(ctx.event.now_ms));
                if st > 0.0 {
                    out.add_traced("suit_qingbo_stacks", skill_dmg * st);
                }
            }
        }
        CompiledSuitPassive::Aethertech {
            phys_dmg_per_stack,
            max_stack_phys_dmg,
            ..
        } if ctx.hit_elem == Elem::Physical => {
            if let SuitLocalState::Aethertech {
                stacks,
                extra_until_ms,
            } = state
            {
                let st = f64::from(stacks.count(ctx.event.now_ms));
                let mut add = phys_dmg_per_stack * st;
                if *extra_until_ms > clamp_ms(ctx.event.now_ms) {
                    add += max_stack_phys_dmg;
                }
                if add > 0.0 {
                    out.add_traced("suit_aethertech", add);
                }
            }
        }
        CompiledSuitPassive::Xiranflow {
            spell_dmg_per_stack,
        } if matches!(ctx.hit_elem, Elem::Pulse | Elem::Natural) => {
            if let SuitLocalState::Xiranflow { stacks } = state {
                let st = f64::from(stacks.count(ctx.event.now_ms));
                if st > 0.0 {
                    out.add_traced("suit_xiranflow_stacks", spell_dmg_per_stack * st);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn on_post_hit_crit(ctx: &GearPostHitCritCtx<'_>, state: &mut SuitLocalState) {
    if let CompiledSuitPassive::MiSecurity { dur_ms, .. } = *ctx.suit_passive
        && let SuitLocalState::MiSecurity { stacks } = state
    {
        stacks.add_weighted_batch(
            ctx.event.now_ms,
            ctx.event.now_ms + dur_ms,
            ctx.c_rate,
            ctx.hits.min(usize::from(u8::MAX)) as u8,
        );
    }
}
