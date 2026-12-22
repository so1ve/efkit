use crate::combat::api::Elem;
use crate::combat::operators::{
    ArtsAnomalyKind, BuffRequest, HitOrder, HitSkillKind, StatusEffectKind,
};

use super::state::{SuitLocalState, WeaponLocalState};
use super::suit_kits;
use super::suits::CompiledSuitPassive;
use super::weapon_hit;
use super::weapon_kits;
use super::weapon_reactions;
use super::weapons::CompiledWeaponPassive;

#[derive(Default)]
pub struct GearBuffBuf {
    len: usize,
    items: [Option<(u8, BuffRequest)>; 8],
}

impl GearBuffBuf {
    #[inline]
    pub(super) fn push(&mut self, owner_slot: u8, req: BuffRequest) {
        debug_assert!(self.len < self.items.len());
        if self.len < self.items.len() {
            self.items[self.len] = Some((owner_slot, req));
            self.len += 1;
        }
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (u8, &BuffRequest)> {
        self.items[..self.len]
            .iter()
            .filter_map(|opt| opt.as_ref().map(|(slot, req)| (*slot, req)))
    }
}

#[derive(Default)]
pub struct GearExtraHits {
    len: usize,
    items: [Option<HitOrder>; 2],
}

impl GearExtraHits {
    #[inline]
    pub(super) fn push(&mut self, hit: HitOrder) {
        debug_assert!(self.len < self.items.len());
        if self.len < self.items.len() {
            self.items[self.len] = Some(hit);
            self.len += 1;
        }
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &HitOrder> {
        self.items[..self.len].iter().flatten()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GearPreBuffStats {
    pub atk_pct: f64,
    pub crit_rate: f64,
}

#[derive(Default)]
pub struct GearHitDmgMods {
    pub dmg_bonus: f64,
    trace_len: usize,
    trace_labels: [(&'static str, f64); 4],
}

impl GearHitDmgMods {
    #[inline]
    pub(super) fn add_traced(&mut self, label: &'static str, add: f64) {
        self.dmg_bonus += add;
        if self.trace_len < self.trace_labels.len() {
            self.trace_labels[self.trace_len] = (label, add);
            self.trace_len += 1;
        }
    }

    #[inline]
    pub fn trace_entries(&self) -> &[(&'static str, f64)] {
        &self.trace_labels[..self.trace_len]
    }
}

pub struct TeamWeaponView<'a> {
    pub len: usize,
    pub slots: [Option<(&'a CompiledWeaponPassive, &'a WeaponLocalState)>; 4],
}

pub struct GearCastStartCtx<'a> {
    pub now_ms: u64,
    pub caster_slot: u8,
    pub cast_kind: HitSkillKind,
    pub caster_wisd_will: (i32, i32),
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
    pub squad_suits: &'a [(u8, CompiledSuitPassive)],
}

pub struct GearBuffAppliedCtx<'a> {
    pub now_ms: u64,
    pub owner_slot: u8,
    pub active_cast: Option<HitSkillKind>,
    pub req: &'a BuffRequest,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearHealCtx<'a> {
    pub now_ms: u64,
    pub healer_slot: u8,
    pub healer_crit_rate: f64,
    pub is_combo: bool,
    pub target_controller_only: bool,
    pub controller_slot: u8,
    pub squad_len: usize,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearArtsBurstCtx<'a> {
    pub now_ms: u64,
    pub owner_slot: u8,
    pub elem: Elem,
    pub same_elem_new_stacks: u8,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearArtsAnomalyCtx<'a> {
    pub now_ms: u64,
    pub owner_slot: u8,
    pub kind: ArtsAnomalyKind,
    pub from_battle: bool,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearArtsConsumedCtx<'a> {
    pub now_ms: u64,
    pub owner_slot: u8,
    pub active_cast: Option<HitSkillKind>,
    pub consumed_anomaly: Option<(ArtsAnomalyKind, u8)>,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearPreBuffCtx<'a> {
    pub attacker_slot: usize,
    pub now_ms: u64,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub weapon_state: &'a WeaponLocalState,
    pub suit_passive: &'a CompiledSuitPassive,
    pub suit_state: &'a SuitLocalState,
    pub team_weapons: &'a TeamWeaponView<'a>,
}

pub struct GearHitCtx<'a> {
    pub now_ms: u64,
    pub hit_elem: Elem,
    pub hit_kind: HitSkillKind,
    pub is_reaction: bool,
    pub target_break_stacks: u8,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub struct GearPostHitCritCtx<'a> {
    pub now_ms: u64,
    pub hit_kind: HitSkillKind,
    pub hits: usize,
    pub c_rate: f64,
    pub weapon_passive: &'a CompiledWeaponPassive,
    pub suit_passive: &'a CompiledSuitPassive,
}

pub fn on_skill_cast_start(
    ctx: &GearCastStartCtx<'_>,
    weapon_state: &mut WeaponLocalState,
    suit_state: &mut SuitLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_skill_cast_start(ctx, suit_state, &mut out);
    weapon_kits::on_skill_cast_start(ctx, weapon_state, &mut out);
    out
}

pub fn on_status_effect(
    owner_slot: u8,
    kind: StatusEffectKind,
    suit_passive: &CompiledSuitPassive,
    suit_state: &mut SuitLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_status_effect(owner_slot, kind, suit_passive, suit_state, &mut out);
    out
}

pub fn on_buff_applied(
    ctx: &GearBuffAppliedCtx<'_>,
    weapon_state: &mut WeaponLocalState,
    suit_state: &mut SuitLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_buff_applied(ctx, suit_state, &mut out);
    weapon_kits::on_buff_applied(ctx, weapon_state, &mut out);
    out
}

pub fn on_skill_sp_recovered(
    owner_slot: u8,
    weapon_passive: &CompiledWeaponPassive,
    suit_passive: &CompiledSuitPassive,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_skill_sp_recovered(owner_slot, suit_passive, &mut out);
    weapon_kits::on_skill_sp_recovered(owner_slot, weapon_passive, &mut out);
    out
}

pub fn on_heal_proc(ctx: &GearHealCtx<'_>, weapon_state: &mut WeaponLocalState) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_heal_proc(ctx, &mut out);
    weapon_kits::on_heal_proc(ctx, weapon_state, &mut out);
    out
}

pub fn on_arts_infliction_applied(
    now_ms: u64,
    owner_slot: u8,
    active_cast: Option<HitSkillKind>,
    weapon_passive: &CompiledWeaponPassive,
    weapon_state: &mut WeaponLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    weapon_reactions::on_arts_infliction_applied(
        now_ms,
        owner_slot,
        active_cast,
        weapon_passive,
        weapon_state,
        &mut out,
    );
    out
}

pub fn on_arts_burst(ctx: &GearArtsBurstCtx<'_>, suit_state: &mut SuitLocalState) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_arts_burst(ctx, suit_state, &mut out);
    weapon_reactions::on_arts_burst(ctx, &mut out);
    out
}

pub fn on_arts_anomaly_applied(
    ctx: &GearArtsAnomalyCtx<'_>,
    weapon_state: &mut WeaponLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_arts_anomaly_applied(ctx, &mut out);
    weapon_reactions::on_arts_anomaly_applied(ctx, weapon_state, &mut out);
    out
}

pub fn on_arts_consumed(
    ctx: &GearArtsConsumedCtx<'_>,
    weapon_state: &mut WeaponLocalState,
    suit_state: &mut SuitLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    weapon_reactions::on_arts_consumed(ctx, weapon_state, &mut out);
    suit_kits::on_arts_consumed(ctx, suit_state);
    out
}

pub fn on_phys_anomaly_start(
    now_ms: u64,
    weapon_passive: &CompiledWeaponPassive,
    weapon_state: &mut WeaponLocalState,
) {
    weapon_reactions::on_phys_anomaly_start(now_ms, weapon_passive, weapon_state);
}

pub fn on_phys_break_applied(
    now_ms: u64,
    owner_slot: u8,
    from_battle: bool,
    weapon_passive: &CompiledWeaponPassive,
    suit_passive: &CompiledSuitPassive,
    suit_state: &mut SuitLocalState,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    suit_kits::on_phys_break_applied(now_ms, suit_passive, suit_state);
    weapon_reactions::on_phys_break_applied(owner_slot, from_battle, weapon_passive, &mut out);
    out
}

pub fn on_phys_break_consumed(
    owner_slot: u8,
    consumed: u8,
    has_stagger_or_phys_vuln: bool,
    weapon_passive: &CompiledWeaponPassive,
    suit_passive: &CompiledSuitPassive,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    weapon_reactions::on_phys_break_consumed(owner_slot, consumed, weapon_passive, &mut out);
    suit_kits::on_phys_break_consumed(
        owner_slot,
        consumed,
        has_stagger_or_phys_vuln,
        suit_passive,
        &mut out,
    );
    out
}

pub fn on_phys_crush(
    owner_slot: u8,
    consumed: u8,
    weapon_passive: &CompiledWeaponPassive,
) -> GearBuffBuf {
    let mut out = GearBuffBuf::default();
    weapon_reactions::on_phys_crush(owner_slot, consumed, weapon_passive, &mut out);
    out
}

pub fn on_phys_anomaly_extra_hits(
    now_ms: u64,
    weapon_passive: &CompiledWeaponPassive,
    suit_passive: &CompiledSuitPassive,
    suit_state: &mut SuitLocalState,
) -> GearExtraHits {
    let mut out = GearExtraHits::default();
    weapon_reactions::on_phys_anomaly_extra_hits(weapon_passive, &mut out);
    suit_kits::on_phys_anomaly_extra_hits(now_ms, suit_passive, suit_state, &mut out);
    out
}

pub fn on_target_staggered(
    now_ms: u64,
    suit_passive: &CompiledSuitPassive,
    suit_state: &mut SuitLocalState,
) {
    suit_kits::on_target_staggered(now_ms, suit_passive, suit_state);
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
    suit_kits::pre_buff_hit_stats(ctx.now_ms, ctx.suit_passive, ctx.suit_state, &mut stats);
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
