use arrayvec::ArrayVec;

use crate::api::{Elem, TargetConditions};
use crate::operators::{ArtsAnomalyKind, BuffRequest, BuffStat, HitOrder, HitSkillKind};

use super::state::{SuitLocalState, WeaponLocalState};
use super::suit_kits;
use super::suits::CompiledSuitPassive;
use super::weapon_hit;
pub use super::weapon_kits::{
    SupportEffect, SupportEvent, WeaponContext, WeaponEvent, on_enter_combat, on_weapon_event,
};
use super::weapons::CompiledWeaponPassive;

pub type GearBuffBuf = ArrayVec<(u8, BuffRequest), 8>;
pub type GearExtraHits = ArrayVec<HitOrder, 2>;

#[derive(Default)]
pub struct GearPreBuffStats {
    pub damage: GearHitDmgMods,
    pub atk_pct: f64,
    pub crit_rate: f64,
}

#[derive(Default)]
pub struct GearHitDmgMods {
    pub dmg_bonus: f64,
    trace_labels: ArrayVec<(&'static str, f64), 4>,
}

impl GearHitDmgMods {
    #[inline]
    pub(super) fn add_traced(&mut self, label: &'static str, add: f64) {
        self.dmg_bonus += add;
        let _ = self.trace_labels.try_push((label, add));
    }

    #[inline]
    pub fn trace_entries(&self) -> &[(&'static str, f64)] {
        &self.trace_labels
    }
}

pub struct TeamWeaponView<'a> {
    pub len: usize,
    pub slots: [Option<(&'a CompiledWeaponPassive, &'a WeaponLocalState)>; 4],
}

#[derive(Clone, Copy, Default)]
pub struct GearEvent {
    pub now_ms: u64,
    pub conditions: TargetConditions,
}

#[derive(Clone, Copy)]
pub enum SuitEvent<'a> {
    CastStart {
        kind: HitSkillKind,
        squad_suits: &'a [(u8, CompiledSuitPassive)],
    },
    WeakenApplied,
    BuffApplied(BuffStat),
    SkillSpRecovered,
    Healed {
        recipient: u8,
        overhealed: bool,
        #[allow(dead_code)] // Endfield 2.0 primitive
        overflow_hp: f64,
    },
    #[allow(dead_code)] // Endfield 2.0 primitive
    SlotHpLost {
        slot: u8,
        amount: f64,
        hp_ratio: f64,
        from_enemy: bool,
    },
    ArtsBurst {
        elem: Elem,
        same_elem_new_stacks: u8,
    },
    ArtsAnomalyApplied(ArtsAnomalyKind),
    ArtsConsumed {
        kind: ArtsAnomalyKind,
        levels: u8,
    },
    PhysBreakApplied {
        new_stacks: u8,
    },
    PhysBreakConsumed {
        consumed: u8,
        enhanced: bool,
    },
}

pub struct GearPreBuffCtx<'a> {
    pub event: GearEvent,
    pub attacker_slot: usize,
    pub attacker_hp_ratio: f64,
    pub hit_elem: Elem,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub weapon_state: &'a WeaponLocalState,
    pub suit_passive: &'a CompiledSuitPassive,
    pub suit_state: &'a SuitLocalState,
    pub team_weapons: &'a TeamWeaponView<'a>,
}

pub struct GearHitCtx<'a> {
    pub event: GearEvent,
    #[allow(dead_code)] // Endfield 2.0 primitive
    pub attacker_hp_ratio: f64,
    pub hit_elem: Elem,
    pub hit_kind: HitSkillKind,
    pub is_reaction: bool,
    pub target_break_stacks: u8,
    pub cold: bool,
    pub weapon_stacks: u8,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearPostHitCritCtx<'a> {
    pub event: GearEvent,
    pub hit_kind: HitSkillKind,
    pub hits: usize,
    pub c_rate: f64,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub fn on_suit_event(
    owner_slot: u8,
    event: GearEvent,
    suit_event: SuitEvent<'_>,
    suit_passive: &CompiledSuitPassive,
    suit_state: &mut SuitLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::new();
    suit_kits::on_suit_event(
        owner_slot,
        event,
        suit_event,
        suit_passive,
        suit_state,
        &mut out,
    );
    out
}

pub fn on_phys_anomaly_extra_hits(
    now_ms: u64,
    weapon_passive: &CompiledWeaponPassive,
    suit_passive: &CompiledSuitPassive,
    suit_state: &mut SuitLocalState,
) -> GearExtraHits {
    let mut out = GearExtraHits::new();
    if let CompiledWeaponPassive::Valiant { scale } = *weapon_passive {
        out.push(HitOrder::new(
            Elem::Physical,
            scale,
            HitSkillKind::Other,
            "wpn_valiant_followup",
            0.0,
        ));
    }
    suit_kits::on_phys_anomaly_extra_hits(now_ms, suit_passive, suit_state, &mut out);
    out
}

#[inline]
pub fn suit_runtime_crit_rate_bonus(
    suit_passive: &CompiledSuitPassive,
    suit_state: &SuitLocalState,
    now_ms: u64,
) -> f64 {
    suit_kits::runtime_crit_rate_bonus(suit_passive, suit_state, now_ms)
}

#[inline]
pub fn suit_runtime_arts_intensity_bonus(
    suit_passive: &CompiledSuitPassive,
    suit_state: &SuitLocalState,
    now_ms: u64,
) -> f64 {
    suit_kits::runtime_arts_intensity_bonus(suit_passive, suit_state, now_ms)
}

#[inline]
pub fn clear_expired_weapon_state(weapon_state: &mut WeaponLocalState, now_ms: u64) {
    weapon_hit::clear_expired_state(weapon_state, now_ms);
}

pub fn gear_pre_buff_hit_stats(ctx: &GearPreBuffCtx<'_>) -> GearPreBuffStats {
    let mut stats = GearPreBuffStats::default();
    weapon_hit::pre_buff_hit_stats(ctx, &mut stats);
    suit_kits::pre_buff_hit_stats(ctx, &mut stats);
    stats
}

pub fn gear_post_buff_hit_dmg_mods(
    ctx: &GearHitCtx<'_>,
    weapon_state: &mut WeaponLocalState,
    suit_state: &SuitLocalState,
) -> GearHitDmgMods {
    let mut out = GearHitDmgMods::default();
    suit_kits::post_buff_hit_dmg_mods(ctx, suit_state, &mut out);
    weapon_hit::post_buff_hit_dmg_mods(ctx, weapon_state, &mut out);
    out
}

#[inline]
pub fn weapon_hit_segment_dmg_bonus(
    weapon_passive: &CompiledWeaponPassive,
    weapon_state: &WeaponLocalState,
    hit_elem: Elem,
    now_ms: u64,
) -> f64 {
    weapon_hit::hit_segment_dmg_bonus(weapon_passive, weapon_state, hit_elem, now_ms)
}

#[inline]
pub fn weapon_hit_segment_post(
    weapon_passive: &CompiledWeaponPassive,
    weapon_state: &mut WeaponLocalState,
    c_rate: f64,
    now_ms: u64,
) {
    weapon_hit::hit_segment_post(weapon_passive, weapon_state, c_rate, now_ms);
}

pub fn on_post_hit_crit(
    ctx: &GearPostHitCritCtx<'_>,
    weapon_state: &mut WeaponLocalState,
    suit_state: &mut SuitLocalState,
) {
    suit_kits::on_post_hit_crit(ctx, suit_state);
    weapon_hit::on_post_hit_crit(ctx, weapon_state);
}
