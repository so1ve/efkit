use super::hooks::{
    GearHitCtx, GearHitDmgMods, GearPostHitCritCtx, GearPreBuffCtx, GearPreBuffStats,
};
use super::state::{WeaponLocalState, clamp_ms};
use super::weapons::CompiledWeaponPassive as Weapon;
use crate::combat::api::Elem;
use crate::combat::operators::HitSkillKind;

pub(super) fn clear_expired_state(state: &mut WeaponLocalState, now_ms: u64) {
    if let WeaponLocalState::LupineScarlet {
        stacks,
        crit_milli,
        fury_until_ms,
    } = state
        && *fury_until_ms > 0
        && *fury_until_ms <= clamp_ms(now_ms)
    {
        *stacks = 0;
        *crit_milli = 0;
        *fury_until_ms = 0;
    }
}

impl Weapon {
    pub fn take_cast_stacks(
        self,
        state: &mut WeaponLocalState,
        kind: HitSkillKind,
        now: u64,
    ) -> u8 {
        use HitSkillKind::{Battle, Combo, Ultimate};
        if matches!(
            (self, kind),
            (Self::GrandVision { .. }, Battle | Ultimate)
                | (Self::JadeVessel { .. }, Combo)
                | (Self::CohesiveTraction { .. }, Battle)
                | (
                    Self::Aspirant { .. } | Self::GloriousMemory { .. },
                    Ultimate
                )
        ) && let WeaponLocalState::Stacks { stacks, .. } = state
        {
            return std::mem::take(stacks).count(now);
        }
        0
    }

    pub fn final_strike_poise(self) -> f64 {
        match self {
            Self::SunderedPrince { poise, .. } => poise,
            _ => 0.0,
        }
    }
}

// Each owner keeps its own expiries. Rank live contributions for this recipient
// so a weaker source can resume when a stronger one expires.
fn team_stacks(
    wp: Weapon,
    state: &WeaponLocalState,
    owner: usize,
    recipient: usize,
    now: u64,
) -> Option<(f64, u8, u8)> {
    let own = owner == recipient;
    let (value, cap) = match wp {
        Weapon::JunctionPoint { attack, other } => (if own { attack } else { other }, 2),
        Weapon::NeverRest { damage, other } => (if own { damage } else { other }, 5),
        Weapon::ThermiteCutter { attack } => (attack, 2),
        Weapon::SweetDeal { attack, .. } => (attack, 3),
        Weapon::EdgeOfLightness { damage } => (damage, 3),
        Weapon::NightDebut { attack } => {
            let WeaponLocalState::NightDebut { recipients } = state else {
                unreachable!()
            };
            return Some((attack, recipients[recipient].count(now), 4));
        }
        _ => return None,
    };
    Some((value, state.count(now), cap))
}

pub(super) fn pre_buff_hit_stats(ctx: &GearPreBuffCtx<'_>, out: &mut GearPreBuffStats) {
    let now = ctx.event.now_ms;
    match *ctx.weapon_passive {
        Weapon::HighHpAtk { attack, threshold } if ctx.attacker_hp_ratio > threshold + 1e-9 => {
            out.atk_pct += attack;
        }
        Weapon::SunderingSteel { attack }
        | Weapon::Living { attack }
        | Weapon::Seeker { attack }
        | Weapon::TwelveQuestions { attack } => {
            out.atk_pct += attack * f64::from(ctx.weapon_state.count(now));
        }
        _ => {}
    }
    let slots = &ctx.team_weapons.slots[..ctx.team_weapons.len];
    for (owner, &(wp, state)) in slots.iter().flatten().enumerate() {
        let Some((value, count, mut cap)) = team_stacks(*wp, state, owner, ctx.attacker_slot, now)
        else {
            continue;
        };
        if count == 0 {
            continue;
        }
        for (i, &(other, state)) in slots.iter().flatten().enumerate() {
            if i != owner
                && std::mem::discriminant(wp) == std::mem::discriminant(other)
                && let Some((other_value, layers, _)) =
                    team_stacks(*other, state, i, ctx.attacker_slot, now)
                && (other_value > value || (other_value == value && i < owner))
            {
                cap = cap.saturating_sub(layers);
            }
        }
        let total = value * f64::from(count.min(cap));
        if total == 0.0 {
            continue;
        }
        match wp {
            Weapon::NeverRest { .. } => {
                if ctx.hit_elem == Elem::Physical {
                    out.damage.add_traced(
                        if owner == ctx.attacker_slot {
                            "wpn_never_rest_self"
                        } else {
                            "wpn_never_rest_others"
                        },
                        total,
                    );
                }
            }
            Weapon::EdgeOfLightness { .. } => {
                if matches!(ctx.hit_elem, Elem::Fire | Elem::Pulse) {
                    out.damage.add_traced("wpn_edge_of_lightness", total);
                }
            }
            _ => out.atk_pct += total,
        }
    }
}

pub(super) fn post_buff_hit_dmg_mods(
    ctx: &GearHitCtx<'_>,
    state: &WeaponLocalState,
    out: &mut GearHitDmgMods,
) {
    use Elem::{Cryst, Fire, Natural, Physical, Pulse};
    use HitSkillKind::{Battle, Ultimate};
    use Weapon::*;
    let elem = ctx.hit_elem;
    let battle = !ctx.is_reaction && ctx.hit_kind == Battle;
    let now = ctx.event.now_ms;
    let count = f64::from(state.count(now));
    let cast = f64::from(ctx.weapon_stacks);
    let (key, value) = match *ctx.weapon_passive {
        ArtzyTyrannical { damage } if elem == Cryst => {
            let WeaponLocalState::ArtzyTyrannical { stacks, .. } = state else {
                unreachable!()
            };
            (
                "wpn_artzy_tyrannical",
                damage * stacks.weighted_stacks(now, 3),
            )
        }
        MountainBearer { damage, .. } if ctx.target_break_stacks > 0 => {
            ("wpn_mountain_bearer_break", damage)
        }
        Razorhorn { damage, .. } if ctx.cold => ("wpn_razorhorn", damage),
        RapidAscent { damage }
            if elem == Physical
                && !ctx.is_reaction
                && matches!(ctx.hit_kind, Battle | Ultimate) =>
        {
            ("wpn_rapid_ascent", damage)
        }
        Exemplar { damage } if elem == Physical => ("wpn_exemplar", damage * count),
        PhantomPain { damage } if elem == Physical => ("wpn_phantom_pain", damage * count),
        LoneBarge { damage, .. } if battle && elem == Pulse => ("wpn_lone_barge", damage * count),
        HomeLonging { damage } if battle && matches!(elem, Cryst | Natural) => {
            ("wpn_home_longing", damage * count)
        }
        FrigidEventide { damage, .. } if elem.is_spell() => {
            ("wpn_umbra_of_frigid_eventide_spell", damage * count)
        }
        SufferingsEnd { damage, full } if elem == Natural => (
            "wpn_sufferings_end_nat",
            damage * count + if count == 4.0 { full } else { 0.0 },
        ),
        Flickers { damage } if elem == Pulse => ("wpn_flickers", damage * count),
        UmbralTorch { damage } if matches!(elem, Fire | Natural) => {
            ("wpn_umbral_torch", damage * count)
        }
        GrandVision { damage } if elem == Physical => ("wpn_grand_vision", damage * cast),
        JadeVessel { damage, .. } => ("wpn_jade_vessel_combo", damage * cast),
        CohesiveTraction { damage } if elem == Pulse => ("wpn_cohesive_traction", damage * cast),
        Aspirant { damage } if elem == Physical => ("wpn_aspirant", damage * cast),
        GloriousMemory { damage } => ("wpn_glorious_memory", damage * cast),
        _ => return,
    };
    if value > 0.0 {
        out.add_traced(key, value);
    }
}

pub(super) fn hit_segment_dmg_bonus(
    wp: &Weapon,
    state: &WeaponLocalState,
    hit_elem: Elem,
    now_ms: u64,
) -> f64 {
    if let Weapon::LupineScarlet { damage, full } = *wp
        && matches!(hit_elem, Elem::Physical | Elem::Fire)
        && let WeaponLocalState::LupineScarlet {
            stacks,
            fury_until_ms,
            ..
        } = state
    {
        return damage * f64::from(*stacks)
            + if *fury_until_ms > clamp_ms(now_ms) {
                full
            } else {
                0.0
            };
    }
    0.0
}

pub(super) fn hit_segment_post(
    wp: &Weapon,
    state: &mut WeaponLocalState,
    c_rate: f64,
    now_ms: u64,
) {
    if matches!(wp, Weapon::LupineScarlet { .. })
        && let WeaponLocalState::LupineScarlet {
            stacks,
            crit_milli,
            fury_until_ms,
        } = state
        && *fury_until_ms == 0
    {
        *crit_milli += (c_rate * 1000.0).round() as u32;
        if *crit_milli >= 1000 {
            *crit_milli -= 1000;
            *stacks += 1;
            if *stacks == 16 {
                *fury_until_ms = clamp_ms(now_ms + 20_000);
            }
        }
    }
}

pub(super) fn on_post_hit_crit(ctx: &GearPostHitCritCtx<'_>, state: &mut WeaponLocalState) {
    if matches!(ctx.hit_kind, HitSkillKind::Battle | HitSkillKind::Combo)
        && let WeaponLocalState::ArtzyTyrannical {
            stacks,
            icd_until_ms,
        } = state
        && clamp_ms(ctx.event.now_ms) >= *icd_until_ms
    {
        *icd_until_ms = clamp_ms(ctx.event.now_ms + 100);
        let proc_prob = 1.0 - (1.0 - ctx.c_rate).powi(ctx.hits as i32);
        stacks.add_weighted_batch(ctx.event.now_ms, ctx.event.now_ms + 30_000, proc_prob, 1);
    }
}
