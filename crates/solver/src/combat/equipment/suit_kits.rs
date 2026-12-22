use crate::combat::api::Elem;
use crate::combat::operators::{
    ArtsAnomalyKind, BuffConsumeOn, BuffRequest, BuffStackMode, BuffStat, BuffTarget, ElemFilter,
    HitOrder, HitSkillKind, SkillMask, StatusEffectKind,
};

use super::hooks::{
    GearArtsAnomalyCtx, GearArtsBurstCtx, GearArtsConsumedCtx, GearBuffAppliedCtx, GearBuffBuf,
    GearCastStartCtx, GearExtraHits, GearHealCtx, GearHitCtx, GearHitDmgMods, GearPostHitCritCtx,
    GearPreBuffStats,
};
use super::state::{FixedStacks, SuitLocalState, WeightedStacks10, clamp_ms};
use super::suits::{
    CompiledSuitPassive, SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG, SUIT_BUFF_FRONTIERS_TEAM_DMG,
    SUIT_BUFF_LYNX_DMG_RED, SuitProcKind,
};

fn try_trigger_eternal_xiranite(
    owner_slot: u8,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
    out: &mut GearBuffBuf,
) {
    if sp.kind != SuitProcKind::EternalXiranite {
        return;
    }
    if !matches!(state, SuitLocalState::EternalXiranite { .. }) {
        *state = SuitLocalState::EternalXiranite {
            cast_triggered: false,
        };
    }
    if let SuitLocalState::EternalXiranite { cast_triggered } = state {
        if *cast_triggered {
            return;
        }
        *cast_triggered = true;
    }
    out.push(
        owner_slot,
        BuffRequest::shared_gear(
            SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG,
            "长息队友增伤",
            BuffTarget::OtherAllies,
            BuffStat::DmgBonus(SkillMask::ALL),
            ElemFilter::All,
            sp.val1,
            sp.dur_ms,
        ),
    );
}

pub(super) fn on_skill_cast_start(
    ctx: &GearCastStartCtx<'_>,
    state: &mut SuitLocalState,
    out: &mut GearBuffBuf,
) {
    if let SuitLocalState::EternalXiranite { cast_triggered } = state {
        *cast_triggered = false;
    }

    // Team-wide suit on-cast trigger: 50式应龙
    if ctx.cast_kind == HitSkillKind::Battle {
        for &(member_slot, member_suit) in ctx.squad_suits {
            if member_suit.kind == SuitProcKind::Type50Yinglung {
                out.push(
                    member_slot,
                    BuffRequest::new(
                        "suit_type50_yinglung_next_combo",
                        "应龙连携增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::COMBO),
                        ElemFilter::All,
                        member_suit.val1,
                        20_000,
                    )
                    .with_stack_mode(BuffStackMode::OwnerStack { max_stacks: 3 })
                    .with_consume_on(BuffConsumeOn::NextComboHit),
                );
            }
        }
    }

    let sp = ctx.suit_passive;
    match sp.kind {
        SuitProcKind::Bonekrusha
            if matches!(ctx.cast_kind, HitSkillKind::Battle | HitSkillKind::Combo) =>
        {
            let (stat, consume_on) = if ctx.cast_kind == HitSkillKind::Battle {
                (
                    BuffStat::DmgBonus(SkillMask::COMBO),
                    BuffConsumeOn::NextComboHit,
                )
            } else {
                (BuffStat::DmgBonus(SkillMask::BATTLE), BuffConsumeOn::Never)
            };
            out.push(
                ctx.caster_slot,
                BuffRequest::new(
                    "suit_bonekrusha_cross_skill",
                    "碾骨技能增伤",
                    BuffTarget::SelfOnly,
                    stat,
                    ElemFilter::All,
                    sp.val1,
                    15_000,
                )
                .with_consume_on(consume_on),
            );
        }
        SuitProcKind::Qingbo if ctx.cast_kind == HitSkillKind::Combo => {
            if !matches!(state, SuitLocalState::Qingbo { .. }) {
                *state = SuitLocalState::Qingbo {
                    stacks: FixedStacks::default(),
                };
            }
            if let SuitLocalState::Qingbo { stacks } = state {
                stacks.add_stack(2, ctx.now_ms, ctx.now_ms + 15_000);
            }
        }
        _ => {}
    }
}

pub(super) fn on_status_effect(
    owner_slot: u8,
    kind: StatusEffectKind,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
    out: &mut GearBuffBuf,
) {
    if matches!(kind, StatusEffectKind::Shelter | StatusEffectKind::Weaken) {
        try_trigger_eternal_xiranite(owner_slot, sp, state, out);
    }
}

pub(super) fn on_buff_applied(
    ctx: &GearBuffAppliedCtx<'_>,
    state: &mut SuitLocalState,
    out: &mut GearBuffBuf,
) {
    if matches!(
        (ctx.req.target, ctx.req.stat),
        (
            BuffTarget::AllAllies | BuffTarget::OtherAllies,
            BuffStat::Amp
        ) | (BuffTarget::Enemy, BuffStat::Vuln)
    ) {
        try_trigger_eternal_xiranite(ctx.owner_slot, ctx.suit_passive, state, out);
    }
}

pub(super) fn on_skill_sp_recovered(
    owner_slot: u8,
    sp: &CompiledSuitPassive,
    out: &mut GearBuffBuf,
) {
    if sp.kind == SuitProcKind::Frontiers {
        out.push(
            owner_slot,
            BuffRequest::shared_gear(
                SUIT_BUFF_FRONTIERS_TEAM_DMG,
                "拓荒全队增伤",
                BuffTarget::AllAllies,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::All,
                sp.val1,
                sp.dur_ms,
            ),
        );
    }
}

pub(super) fn on_heal_proc(ctx: &GearHealCtx<'_>, out: &mut GearBuffBuf) {
    let sp = ctx.suit_passive;
    if sp.kind == SuitProcKind::Lynx && sp.val1 > 0.0 {
        let cr = ctx.healer_crit_rate;
        let red = (1.0 - cr) * sp.val1 + cr * sp.val2;
        out.push(
            ctx.healer_slot,
            BuffRequest::shared_gear(
                SUIT_BUFF_LYNX_DMG_RED,
                "生物辅助全队减伤",
                BuffTarget::AllAllies,
                BuffStat::DmgReduction,
                ElemFilter::All,
                red,
                sp.dur_ms,
            ),
        );
    }
}

pub(super) fn on_arts_burst(
    ctx: &GearArtsBurstCtx<'_>,
    state: &mut SuitLocalState,
    out: &mut GearBuffBuf,
) {
    let sp = ctx.suit_passive;
    if sp.kind == SuitProcKind::TideSurge && ctx.same_elem_new_stacks >= 2 {
        out.push(
            ctx.owner_slot,
            BuffRequest::self_dmg(
                "suit_tide_surge_spell",
                "潮涌法术增伤",
                ElemFilter::AllSpell,
                sp.val2,
                15_000,
            ),
        );
    }
    if sp.kind == SuitProcKind::DeepRampart && matches!(ctx.elem, Elem::Natural | Elem::Cryst) {
        if !matches!(state, SuitLocalState::DeepRampart { .. }) {
            *state = SuitLocalState::DeepRampart {
                stacks: FixedStacks::default(),
                icd_until_ms: 0,
            };
        }
        if let SuitLocalState::DeepRampart {
            stacks,
            icd_until_ms,
        } = state
            && clamp_ms(ctx.now_ms) >= *icd_until_ms
        {
            *icd_until_ms = clamp_ms(ctx.now_ms + 100);
            stacks.add_stack(3, ctx.now_ms, ctx.now_ms + 20_000);
        }
    }
}

pub(super) fn on_arts_anomaly_applied(ctx: &GearArtsAnomalyCtx<'_>, out: &mut GearBuffBuf) {
    let sp = ctx.suit_passive;
    match (ctx.kind, sp.kind) {
        (ArtsAnomalyKind::Burning, SuitProcKind::HotWork) => out.push(
            ctx.owner_slot,
            BuffRequest::self_dmg(
                "suit_hot_work_fire",
                "动火用灼热增伤",
                ElemFilter::Exact(Elem::Fire),
                sp.val1,
                10_000,
            ),
        ),
        (ArtsAnomalyKind::Corrupt, SuitProcKind::HotWork) => out.push(
            ctx.owner_slot,
            BuffRequest::self_dmg(
                "suit_hot_work_nat",
                "动火用自然增伤",
                ElemFilter::Exact(Elem::Natural),
                sp.val2,
                10_000,
            ),
        ),
        (ArtsAnomalyKind::Conduct, SuitProcKind::PulserLabs) => out.push(
            ctx.owner_slot,
            BuffRequest::self_dmg(
                "suit_pulser_labs_pulse",
                "脉冲式电磁增伤",
                ElemFilter::Exact(Elem::Pulse),
                sp.val1,
                10_000,
            ),
        ),
        (ArtsAnomalyKind::Frozen, SuitProcKind::PulserLabs) => out.push(
            ctx.owner_slot,
            BuffRequest::self_dmg(
                "suit_pulser_labs_cryst",
                "脉冲式寒冷增伤",
                ElemFilter::Exact(Elem::Cryst),
                sp.val2,
                10_000,
            ),
        ),
        _ => {}
    }
}

pub(super) fn on_arts_consumed(ctx: &GearArtsConsumedCtx<'_>, state: &mut SuitLocalState) {
    if ctx.suit_passive.kind != SuitProcKind::Xiranflow {
        return;
    }
    let Some((kind, lv)) = ctx.consumed_anomaly else {
        return;
    };
    if !matches!(kind, ArtsAnomalyKind::Conduct | ArtsAnomalyKind::Corrupt) {
        return;
    }
    if !matches!(state, SuitLocalState::Xiranflow { .. }) {
        *state = SuitLocalState::Xiranflow {
            stacks: FixedStacks::default(),
        };
    }
    if let SuitLocalState::Xiranflow { stacks } = state {
        for _ in 0..lv {
            stacks.add_stack(3, ctx.now_ms, ctx.now_ms + 25_000);
        }
    }
}

pub(super) fn on_phys_break_applied(
    now_ms: u64,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
) {
    if sp.kind != SuitProcKind::Aethertech {
        return;
    }
    if !matches!(state, SuitLocalState::Aethertech { .. }) {
        *state = SuitLocalState::Aethertech {
            stacks: FixedStacks::default(),
            extra_until_ms: 0,
        };
    }
    if let SuitLocalState::Aethertech { stacks, .. } = state {
        stacks.add_stack(4, now_ms, now_ms + 15_000);
    }
}

pub(super) fn on_phys_break_consumed(
    owner_slot: u8,
    consumed: u8,
    has_stagger_or_phys_vuln: bool,
    sp: &CompiledSuitPassive,
    out: &mut GearBuffBuf,
) {
    if sp.kind == SuitProcKind::GrizzledEdge {
        let mult = if has_stagger_or_phys_vuln {
            sp.val2
        } else {
            1.0
        };
        out.push(
            owner_slot,
            BuffRequest::self_dmg(
                "suit_grizzled_edge_phys",
                "旧锋物理增伤",
                ElemFilter::Exact(Elem::Physical),
                sp.val1 * (consumed as f64) * mult,
                20_000,
            ),
        );
    }
}

pub(super) fn on_phys_anomaly_extra_hits(
    now_ms: u64,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
    out: &mut GearExtraHits,
) {
    if sp.kind != SuitProcKind::Swordmancer {
        return;
    }
    if !matches!(state, SuitLocalState::Swordmancer { .. }) {
        *state = SuitLocalState::Swordmancer { cd_until_ms: 0 };
    }
    if let SuitLocalState::Swordmancer { cd_until_ms } = state
        && clamp_ms(now_ms) >= *cd_until_ms
    {
        *cd_until_ms = clamp_ms(now_ms + 8_000);
        out.push(HitOrder::new(
            Elem::Physical,
            sp.val1,
            HitSkillKind::Other,
            "重装震击",
            sp.val2,
        ));
    }
}

pub(super) fn on_target_staggered(
    now_ms: u64,
    sp: &CompiledSuitPassive,
    state: &mut SuitLocalState,
) {
    if sp.kind != SuitProcKind::Aethertech {
        return;
    }
    if !matches!(state, SuitLocalState::Aethertech { .. }) {
        *state = SuitLocalState::Aethertech {
            stacks: FixedStacks::default(),
            extra_until_ms: 0,
        };
    }
    if let SuitLocalState::Aethertech {
        stacks,
        extra_until_ms,
    } = state
    {
        stacks.add_stack(4, now_ms, now_ms + 15_000);
        *extra_until_ms = (*extra_until_ms).max(clamp_ms(now_ms + 10_000));
    }
}

#[inline]
pub(super) fn runtime_crit_rate_bonus(
    sp: &CompiledSuitPassive,
    state: &SuitLocalState,
    now_ms: u64,
) -> f64 {
    if sp.kind == SuitProcKind::MiSecurity
        && let SuitLocalState::MiSecurity { stacks } = state
    {
        let w = stacks.weighted_stacks(now_ms, 5);
        if w > 4.0 {
            return sp.val2 * (w - 4.0).clamp(0.0, 1.0);
        }
    }
    0.0
}

#[inline]
pub(super) fn runtime_arts_intensity_bonus(
    sp: &CompiledSuitPassive,
    state: &SuitLocalState,
    now_ms: u64,
) -> f64 {
    if sp.kind == SuitProcKind::DeepRampart
        && let SuitLocalState::DeepRampart { stacks, .. } = state
    {
        return (stacks.count(now_ms) as f64) * sp.val1;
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
    if sp.kind == SuitProcKind::MiSecurity
        && let SuitLocalState::MiSecurity { stacks } = state
    {
        let w = stacks.weighted_stacks(now_ms, 5);
        out.atk_pct += sp.val1 * w;
        if w > 4.0 {
            out.crit_rate += sp.val2 * (w - 4.0).clamp(0.0, 1.0);
        }
    }
}

pub(super) fn post_buff_hit_dmg_mods(
    ctx: &GearHitCtx<'_>,
    state: &SuitLocalState,
    out: &mut GearHitDmgMods,
) {
    let sp = ctx.suit_passive;
    match sp.kind {
        SuitProcKind::Qingbo
            if !ctx.is_reaction
                && matches!(
                    ctx.hit_kind,
                    HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
                ) =>
        {
            if let SuitLocalState::Qingbo { stacks } = state {
                let st = stacks.count(ctx.now_ms) as f64;
                if st > 0.0 {
                    out.add_traced("轻波叠层", sp.val1 * st);
                }
            }
        }
        SuitProcKind::Aethertech if ctx.hit_elem == Elem::Physical => {
            if let SuitLocalState::Aethertech {
                stacks,
                extra_until_ms,
            } = state
            {
                let st = stacks.count(ctx.now_ms) as f64;
                let mut add = sp.val1 * st;
                if *extra_until_ms > clamp_ms(ctx.now_ms) {
                    add += sp.val2;
                }
                if add > 0.0 {
                    out.add_traced("轻超域", add);
                }
            }
        }
        SuitProcKind::Xiranflow if matches!(ctx.hit_elem, Elem::Pulse | Elem::Natural) => {
            if let SuitLocalState::Xiranflow { stacks } = state {
                let st = stacks.count(ctx.now_ms) as f64;
                if st > 0.0 {
                    out.add_traced("壤流叠层", sp.val1 * st);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn on_post_hit_crit(ctx: &GearPostHitCritCtx<'_>, state: &mut SuitLocalState) {
    if ctx.suit_passive.kind != SuitProcKind::MiSecurity {
        return;
    }
    if !matches!(state, SuitLocalState::MiSecurity { .. }) {
        *state = SuitLocalState::MiSecurity {
            stacks: WeightedStacks10::default(),
        };
    }
    if let SuitLocalState::MiSecurity { stacks } = state {
        let mut rem = (ctx.hits as f64) * ctx.c_rate;
        while rem > 1e-6 {
            let w = rem.min(1.0);
            stacks.add_weighted_stack(5, ctx.now_ms, ctx.now_ms + 5_000, w);
            rem -= w;
        }
    }
}
