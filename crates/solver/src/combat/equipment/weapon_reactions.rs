use crate::combat::api::Elem;
use crate::combat::operators::{
    ArtsAnomalyKind, BuffRequest, BuffStat, BuffTarget, ElemFilter, HitOrder, HitSkillKind,
    SkillMask,
};

use super::hooks::{
    GearArtsAnomalyCtx, GearArtsBurstCtx, GearArtsConsumedCtx, GearBuffBuf, GearExtraHits,
};
use super::state::{FixedStacks, WeaponLocalState, clamp_ms};
use super::weapons::{CompiledWeaponPassive, WeaponProcKind};

pub(super) fn on_arts_infliction_applied(
    now_ms: u64,
    owner_slot: u8,
    active_cast: Option<HitSkillKind>,
    wp: &CompiledWeaponPassive,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    if wp.kind == WeaponProcKind::JunctionPoint && active_cast == Some(HitSkillKind::Combo) {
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
            stacks.add_stack(2, now_ms, now_ms + 20_000);
        }
    }
    if wp.kind == WeaponProcKind::Farsight {
        if wp.vals[0] > 0.0 {
            out.push(
                owner_slot,
                BuffRequest::shared_gear(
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
            out.push(
                owner_slot,
                BuffRequest::new(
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
}

pub(super) fn on_arts_burst(ctx: &GearArtsBurstCtx<'_>, out: &mut GearBuffBuf) {
    let wp = ctx.weapon_passive;
    let slot_u8 = ctx.owner_slot;
    match wp.kind {
        WeaponProcKind::UmbraOfFrigidEventide => {
            if wp.vals[0] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::new(
                        "wpn_umbra_of_frigid_eventide_arts",
                        "寒夜源石技艺",
                        BuffTarget::SelfOnly,
                        BuffStat::ArtsIntensity,
                        ElemFilter::All,
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(
                        "wpn_umbra_of_frigid_eventide_spell",
                        "寒夜法术增伤",
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::RaidComet if ctx.elem == Elem::Natural => {
            if wp.vals[1] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::shared_gear(
                        "wpn_raid_comet_spell",
                        "流星法伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        15_000,
                    ),
                );
            }
            if wp.vals[2] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::shared_gear(
                        "wpn_raid_comet_nat",
                        "流星自然增伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Natural),
                        wp.vals[2],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::SufferingsEnd if ctx.elem == Elem::Natural => {
            let val = wp.vals[0] + wp.vals[1];
            if val > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(
                        "wpn_sufferings_end_nat",
                        "苦难自然增伤",
                        ElemFilter::Exact(Elem::Natural),
                        val,
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::SweetDeal if wp.vals[1] > 0.0 => {
            let dur = (wp.vals[4].max(5.0) * 1000.0).round() as u64;
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
                    "wpn_sweet_deal_spell",
                    "甜心契约全队法伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::AllSpell,
                    wp.vals[1],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

pub(super) fn on_arts_anomaly_applied(
    ctx: &GearArtsAnomalyCtx<'_>,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    let wp = ctx.weapon_passive;
    let slot_u8 = ctx.owner_slot;
    match (ctx.kind, wp.kind) {
        (ArtsAnomalyKind::Burning, WeaponProcKind::WhiteNightNova) => {
            let bdur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            if wp.vals[0] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(
                        "wpn_white_night_nova_spell",
                        "白夜新星法伤",
                        ElemFilter::AllSpell,
                        wp.vals[0],
                        bdur,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::new(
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
        (ArtsAnomalyKind::Conduct, WeaponProcKind::WildWanderer) if wp.vals[0] > 0.0 => {
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
                    "wpn_wild_wanderer_phys",
                    "迷失荒野物伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::Exact(Elem::Physical),
                    wp.vals[0],
                    15_000,
                ),
            );
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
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
        (ArtsAnomalyKind::Conduct, WeaponProcKind::LunarCalling) if wp.vals[0] > 0.0 => {
            let bdur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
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
        (ArtsAnomalyKind::Frozen, WeaponProcKind::GrandVision) if wp.vals[0] > 0.0 => {
            let bdur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            if !matches!(state, WeaponLocalState::GrandVision { .. }) {
                *state = WeaponLocalState::GrandVision {
                    armed: false,
                    until_ms: 0,
                    armed_at_ms: 0,
                    active_cast_armed: false,
                };
            }
            if let WeaponLocalState::GrandVision {
                armed,
                until_ms,
                armed_at_ms,
                ..
            } = state
            {
                *armed = true;
                *until_ms = clamp_ms(ctx.now_ms + bdur);
                *armed_at_ms = clamp_ms(ctx.now_ms);
            }
        }
        (ArtsAnomalyKind::Frozen, WeaponProcKind::Finchaser30)
            if ctx.from_battle && wp.vals[0] > 0.0 =>
        {
            out.push(
                slot_u8,
                BuffRequest::shared_gear(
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
        _ => {}
    }
}

pub(super) fn on_arts_consumed(
    ctx: &GearArtsConsumedCtx<'_>,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    let wp = ctx.weapon_passive;
    let slot_u8 = ctx.owner_slot;
    match wp.kind {
        WeaponProcKind::BrigandsCalling
            if matches!(
                ctx.active_cast,
                Some(HitSkillKind::Battle | HitSkillKind::Ultimate)
            ) =>
        {
            if wp.vals[0] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::self_dmg(
                        "wpn_brigands_calling_cryst",
                        "落草寒冷增伤",
                        ElemFilter::Exact(Elem::Cryst),
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                out.push(
                    slot_u8,
                    BuffRequest::shared_gear(
                        "wpn_brigands_calling_vuln",
                        "落草法术易伤",
                        BuffTarget::Enemy,
                        BuffStat::Vuln,
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::LoneBarge => {
            let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            if !matches!(state, WeaponLocalState::LoneBarge { .. }) {
                *state = WeaponLocalState::LoneBarge {
                    stacks: FixedStacks::default(),
                };
            }
            if let WeaponLocalState::LoneBarge { stacks } = state {
                stacks.add_stack(3, ctx.now_ms, ctx.now_ms + dur);
            }
        }
        WeaponProcKind::DeliveryGuaranteed if wp.vals[0] + wp.vals[1] > 0.0 => out.push(
            slot_u8,
            BuffRequest::shared_gear(
                "wpn_delivery_guaranteed_team",
                "使命必达全队法伤",
                BuffTarget::AllAllies,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::AllSpell,
                wp.vals[0] + wp.vals[1],
                15_000,
            ),
        ),
        WeaponProcKind::Clannibal => {
            if !matches!(state, WeaponLocalState::Clannibal { .. }) {
                *state = WeaponLocalState::Clannibal { cd_until_ms: 0 };
            }
            if let WeaponLocalState::Clannibal { cd_until_ms } = state
                && clamp_ms(ctx.now_ms) >= *cd_until_ms
            {
                let cd = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
                let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
                *cd_until_ms = clamp_ms(ctx.now_ms + cd);
                if wp.vals[0] > 0.0 {
                    out.push(
                        slot_u8,
                        BuffRequest::shared_gear(
                            "wpn_clannibal_vuln",
                            "同类相食易伤",
                            BuffTarget::Enemy,
                            BuffStat::Vuln,
                            ElemFilter::AllSpell,
                            wp.vals[0],
                            dur,
                        ),
                    );
                }
            }
        }
        WeaponProcKind::LunarCalling
            if matches!(ctx.consumed_anomaly, Some((ArtsAnomalyKind::Conduct, _)))
                && wp.vals[1] > 0.0 =>
        {
            let bdur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            out.push(
                slot_u8,
                BuffRequest::self_dmg(
                    "wpn_lunar_calling_pulse",
                    "幻月电磁增伤",
                    ElemFilter::Exact(Elem::Pulse),
                    wp.vals[1],
                    bdur,
                ),
            );
        }
        _ => {}
    }
}

pub(super) fn on_phys_anomaly_start(
    now_ms: u64,
    wp: &CompiledWeaponPassive,
    state: &mut WeaponLocalState,
) {
    match wp.kind {
        WeaponProcKind::SunderingSteel => {
            if !matches!(state, WeaponLocalState::SunderingSteel { .. }) {
                *state = WeaponLocalState::SunderingSteel {
                    stacks: FixedStacks::default(),
                    icd_until_ms: 0,
                };
            }
            if let WeaponLocalState::SunderingSteel {
                stacks,
                icd_until_ms,
            } = state
                && clamp_ms(now_ms) >= *icd_until_ms
            {
                let icd = (wp.vals[3].max(0.05) * 1000.0).round() as u64;
                *icd_until_ms = clamp_ms(now_ms + icd);
                let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
                let max_st = (wp.vals[2].round() as usize).clamp(1, 5);
                stacks.add_stack(max_st, now_ms, now_ms + dur);
            }
        }
        WeaponProcKind::PhantomPain => {
            if !matches!(state, WeaponLocalState::PhantomPain { .. }) {
                *state = WeaponLocalState::PhantomPain {
                    stacks: FixedStacks::default(),
                };
            }
            if let WeaponLocalState::PhantomPain { stacks } = state {
                let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
                let max_st = (wp.vals[2].round() as usize).clamp(1, 5);
                stacks.add_stack(max_st, now_ms, now_ms + dur);
            }
        }
        _ => {}
    }
}

pub(super) fn on_phys_break_applied(
    owner_slot: u8,
    from_battle: bool,
    wp: &CompiledWeaponPassive,
    out: &mut GearBuffBuf,
) {
    if wp.kind == WeaponProcKind::StarOfTomorrow && wp.vals[0] > 0.0 {
        out.push(
            owner_slot,
            BuffRequest::shared_gear(
                "wpn_star_of_tomorrow_team",
                "明日全队增伤",
                BuffTarget::AllAllies,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::All,
                wp.vals[0],
                20_000,
            ),
        );
    }
    if from_battle && wp.kind == WeaponProcKind::MountainBearer && wp.vals[1] > 0.0 {
        let dur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
        out.push(
            owner_slot,
            BuffRequest::new(
                "wpn_mountain_bearer_break_attr",
                "扶山全属性",
                BuffTarget::SelfOnly,
                BuffStat::AllAttrPct,
                ElemFilter::All,
                wp.vals[1],
                dur,
            ),
        );
    }
}

pub(super) fn on_phys_break_consumed(
    owner_slot: u8,
    consumed: u8,
    wp: &CompiledWeaponPassive,
    out: &mut GearBuffBuf,
) {
    if wp.kind == WeaponProcKind::EminentRepute && (wp.vals[0] > 0.0 || wp.vals[1] > 0.0) {
        let self_val = wp.vals[0] + wp.vals[1] * (consumed as f64);
        let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
        if self_val > 0.0 {
            out.push(
                owner_slot,
                BuffRequest::self_atk("wpn_eminent_repute_self_atk", "显赫自身攻刃", self_val, dur),
            );
            out.push(
                owner_slot,
                BuffRequest::shared_gear(
                    "wpn_eminent_repute_others_atk",
                    "显赫队友攻刃",
                    BuffTarget::OtherAllies,
                    BuffStat::AtkPct,
                    ElemFilter::All,
                    self_val * 0.5,
                    dur,
                ),
            );
        }
    }
}

pub(super) fn on_phys_crush(
    owner_slot: u8,
    consumed: u8,
    wp: &CompiledWeaponPassive,
    out: &mut GearBuffBuf,
) {
    if wp.kind == WeaponProcKind::AmaranthineTassel && (wp.vals[2] > 0.0 || wp.vals[3] > 0.0) {
        let bonus = wp.vals[2] + wp.vals[3] * (consumed as f64);
        let dur = (wp.vals[4].max(5.0) * 1000.0).round() as u64;
        out.push(
            owner_slot,
            BuffRequest::self_dmg(
                "wpn_amaranthine_tassel_phys",
                "赤影物理增伤",
                ElemFilter::Exact(Elem::Physical),
                bonus,
                dur,
            ),
        );
    }
}

pub(super) fn on_phys_anomaly_extra_hits(wp: &CompiledWeaponPassive, out: &mut GearExtraHits) {
    if wp.kind == WeaponProcKind::Valiant && wp.vals[0] > 0.0 {
        out.push(HitOrder::new(
            Elem::Physical,
            wp.vals[0],
            HitSkillKind::Other,
            "骁勇追击",
            0.0,
        ));
    }
}
