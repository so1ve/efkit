use crate::api::{Elem, ScenarioMode, TargetConditions, TargetInput};
use crate::catalog::{CATALOG, CatalogEnemy};
use crate::engine::clock::DualClock;
use crate::engine::interpreter::{
    controller_final_strike_can_trigger as ir_fs_can_trigger, eval_incoming_modifiers,
    resolve_active_stance_until_ms, resolve_attack_chain, resolve_state_tags,
    run_slot_initializers,
};
use crate::engine::types::{IncomingModifiers, TargetAttachment};
use crate::rules::{
    ArtsAnomalyKind, BattleEvent, BuffStat, EnergySourceTag, EventHeader, EventKind, EventPhase,
    HitSkillKind, HpConsumeAmount, SlotRegisterFile, StateTags, clamp_ms_u32,
};
use smallvec::{Array, SmallVec};

use super::buffs::{
    ActiveFieldInstance, BuffEntry, CastContext, ComboOpportunityInstance, ComboPrecedence,
    DamagePoolInstance, OneShotSpRefundCoupon, SavedCastContext,
};
use super::static_squad::SquadSlotStatic;
use super::{COLD_START_SP_MILLI, MAX_SP_MILLI, NATURAL_SP_PER_COMBAT_MS};

fn copy_items<A: Array>(dest: &mut SmallVec<A>, source: &[A::Item])
where
    A::Item: Copy,
{
    dest.clear();
    dest.extend_from_slice(source);
}

fn clone_optional_box<T: Copy>(dest: &mut Option<Box<T>>, source: &Option<Box<T>>) {
    if let (Some(dest), Some(source)) = (dest.as_deref_mut(), source.as_deref()) {
        *dest = *source;
    } else {
        *dest = source.clone();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SpendIntervalAcc {
    pub start_milli: i32,
    pub base_battle_milli: i32,
    pub base_combo_milli: i32,
    pub base_sp_convert_milli: i32,
    pub base_talent_milli: i32,
    pub flat_milli: i32,
    pub tactical_item_milli: i32,
    pub tactical_item_uses: u8,
}

impl SpendIntervalAcc {
    #[inline]
    pub fn total_base_milli(&self) -> i64 {
        i64::from(self.base_battle_milli)
            + i64::from(self.base_combo_milli)
            + i64::from(self.base_sp_convert_milli)
            + i64::from(self.base_talent_milli)
    }

    #[inline]
    pub fn required_eff(&self, cost_milli: i64) -> Option<f64> {
        let needed = cost_milli - i64::from(self.start_milli) - i64::from(self.flat_milli);
        if needed <= 0 {
            Some(1.0)
        } else {
            let base = self.total_base_milli();
            (base > 0).then(|| (needed as f64 / base as f64).max(1.0))
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CompletedSpendInterval {
    pub blocked: bool,
    pub cast_number: u8,
    pub acc: SpendIntervalAcc,
    pub ult_cost_milli: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotAccumStats {
    pub direct_damage: f64,
    pub reaction_damage: f64,
    pub true_damage: f64,
    pub attack_chains: u32,
    pub plunge_casts: u32,
    pub battle_casts: u32,
    pub combo_casts: u32,
    pub ult_casts: u32,
    pub anomaly_procs: u32,
    pub tactical_item_uses: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TacticalItemRuntime {
    pub charges_left: u8,
    pub in_flight: bool,
    pub cooldown_until_ms: u32,
    pub recover_at_ms: u32,
}

#[derive(Debug)]
pub struct SlotWorldState {
    pub regs: SlotRegisterFile,
    pub energy_milli: i64,
    pub ult_cost_milli: i64,
    pub energy_lock_until_ms: u64,
    pub combo_cd_work_remain_x100: u64,
    pub combo_cd_rate_x100: u32,
    pub combo_cd_rate_until_ms: u64,
    pub ult_cd_until_ms: u64,
    pub actor_busy_until_ms: u64,
    pub spend_acc: SpendIntervalAcc,
    pub ult_intervals: SmallVec<[CompletedSpendInterval; 4]>,
    pub combo_hit_pending: bool,
    pub active_cast_kind: Option<HitSkillKind>,
    pub stats: SlotAccumStats,
}

impl Clone for SlotWorldState {
    fn clone(&self) -> Self {
        Self {
            regs: self.regs,
            energy_milli: self.energy_milli,
            ult_cost_milli: self.ult_cost_milli,
            energy_lock_until_ms: self.energy_lock_until_ms,
            combo_cd_work_remain_x100: self.combo_cd_work_remain_x100,
            combo_cd_rate_x100: self.combo_cd_rate_x100,
            combo_cd_rate_until_ms: self.combo_cd_rate_until_ms,
            ult_cd_until_ms: self.ult_cd_until_ms,
            actor_busy_until_ms: self.actor_busy_until_ms,
            spend_acc: self.spend_acc,
            ult_intervals: SmallVec::from_slice(&self.ult_intervals),
            combo_hit_pending: self.combo_hit_pending,
            active_cast_kind: self.active_cast_kind,
            stats: self.stats,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.regs = source.regs;
        self.energy_milli = source.energy_milli;
        self.ult_cost_milli = source.ult_cost_milli;
        self.energy_lock_until_ms = source.energy_lock_until_ms;
        self.combo_cd_work_remain_x100 = source.combo_cd_work_remain_x100;
        self.combo_cd_rate_x100 = source.combo_cd_rate_x100;
        self.combo_cd_rate_until_ms = source.combo_cd_rate_until_ms;
        self.ult_cd_until_ms = source.ult_cd_until_ms;
        self.actor_busy_until_ms = source.actor_busy_until_ms;
        self.spend_acc = source.spend_acc;
        copy_items(&mut self.ult_intervals, &source.ult_intervals);
        self.combo_hit_pending = source.combo_hit_pending;
        self.active_cast_kind = source.active_cast_kind;
        self.stats = source.stats;
    }
}

impl SlotWorldState {
    fn empty() -> Self {
        Self {
            regs: SlotRegisterFile::default(),
            energy_milli: 0,
            ult_cost_milli: 0,
            energy_lock_until_ms: 0,
            combo_cd_work_remain_x100: 0,
            combo_cd_rate_x100: 100,
            combo_cd_rate_until_ms: 0,
            ult_cd_until_ms: 0,
            actor_busy_until_ms: 0,
            spend_acc: SpendIntervalAcc::default(),
            ult_intervals: SmallVec::new(),
            combo_hit_pending: false,
            active_cast_kind: None,
            stats: SlotAccumStats::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflictOutcome {
    AppliedFirst,
    Stacked {
        new_stacks: u8,
    },
    CrossElement {
        prev_elem: Elem,
        consumed_stacks: u8,
        anomaly_kind: ArtsAnomalyKind,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TargetAuraState {
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub inflict_until_ms: u64,
    pub burning_level: u8,
    pub frozen_level: u8,
    pub conduct_level: u8,
    pub corrupt_level: u8,
    pub burning_until_ms: u64,
    pub conduct_until_ms: u64,
    pub frozen_until_ms: u64,
    pub corrupt_until_ms: u64,
}

impl TargetAuraState {
    #[inline]
    pub const fn active_inflict_elem(&self) -> Option<Elem> {
        if self.inflict_stacks > 0 {
            self.inflict_elem
        } else {
            None
        }
    }

    #[inline]
    pub const fn is_burning(&self, now: u64) -> bool {
        self.burning_until_ms > now
    }

    #[inline]
    pub const fn is_conduct(&self, now: u64) -> bool {
        self.conduct_until_ms > now
    }

    #[inline]
    pub const fn is_frozen(&self, now: u64) -> bool {
        self.frozen_until_ms > now
    }

    #[inline]
    pub const fn is_corrupt(&self, now: u64) -> bool {
        self.corrupt_until_ms > now
    }

    #[inline]
    pub const fn active_anomaly_count(&self, now: u64) -> u8 {
        (self.is_conduct(now) as u8)
            + (self.is_corrupt(now) as u8)
            + (self.is_burning(now) as u8)
            + (self.is_frozen(now) as u8)
    }

    #[inline]
    pub fn clear_inflict(&mut self) {
        self.inflict_until_ms = 0;
        self.inflict_elem = None;
        self.inflict_stacks = 0;
    }

    #[inline]
    pub fn apply_anomaly(
        &mut self,
        kind: ArtsAnomalyKind,
        now: u64,
        level: u8,
        duration: Option<u64>,
    ) -> u8 {
        let level = level.clamp(1, 4);
        match kind {
            ArtsAnomalyKind::Burning => {
                self.burning_level = level;
                self.burning_until_ms = now + duration.unwrap_or(10_000);
            }
            ArtsAnomalyKind::Conduct => {
                self.conduct_level = level;
                self.conduct_until_ms = now + duration.unwrap_or(6_000 * (u64::from(level) + 1));
            }
            ArtsAnomalyKind::Frozen => {
                self.frozen_level = level;
                self.frozen_until_ms = now + duration.unwrap_or(5_000 + 1_000 * u64::from(level));
            }
            ArtsAnomalyKind::Corrupt => {
                self.corrupt_level = level;
                self.corrupt_until_ms = now + duration.unwrap_or(15_000);
            }
            ArtsAnomalyKind::NaturalBurst => unreachable!(),
        }
        level
    }

    pub fn apply_inflict(&mut self, elem: Elem, now: u64) -> InflictOutcome {
        self.inflict_until_ms = now + 20_000;
        if self.inflict_stacks == 0 || self.inflict_elem.is_none() {
            self.inflict_elem = Some(elem);
            self.inflict_stacks = 1;
            return InflictOutcome::AppliedFirst;
        }
        if self.inflict_elem == Some(elem) {
            let new_stacks = (self.inflict_stacks + 1).min(4);
            self.inflict_stacks = new_stacks;
            return InflictOutcome::Stacked { new_stacks };
        }
        let prev_elem = self.inflict_elem.unwrap_or(elem);
        let consumed_stacks = self.inflict_stacks;
        self.clear_inflict();
        let anomaly_kind = match elem {
            Elem::Fire => ArtsAnomalyKind::Burning,
            Elem::Pulse => ArtsAnomalyKind::Conduct,
            Elem::Cryst => ArtsAnomalyKind::Frozen,
            _ => ArtsAnomalyKind::Corrupt,
        };
        InflictOutcome::CrossElement {
            prev_elem,
            consumed_stacks,
            anomaly_kind,
        }
    }

    #[inline]
    pub fn consume_inflict(&mut self, filter: Option<Elem>, max_stacks: u8) -> Option<(Elem, u8)> {
        if self.inflict_stacks == 0 {
            return None;
        }
        let cur_elem = self.inflict_elem?;
        if !filter.is_none_or(|f| f == cur_elem) {
            return None;
        }
        let consumed = if max_stacks == 0 || max_stacks >= self.inflict_stacks {
            let c = self.inflict_stacks;
            self.clear_inflict();
            c
        } else {
            self.inflict_stacks -= max_stacks;
            max_stacks
        };
        Some((cur_elem, consumed))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Burning {
    pub source_slot: u8,
    pub next_tick_ms: std::num::NonZeroU64,
    pub enh_rate: f64,
}

#[derive(Debug)]
pub struct TargetWorldState {
    pub conditions: TargetConditions,
    pub enemy: Option<&'static CatalogEnemy>,
    pub finisher_ready: bool,
    pub target_count: u8,
    pub def: f64,
    pub base_res: [f64; 5],
    pub poise_current: f64,
    pub poise_max: f64,
    pub stagger_until_ms: u64,
    pub primary: TargetAuraState,
    pub secondary: Option<Box<[TargetAuraState; 3]>>,
    pub break_stacks: u8,
    pub burning: Option<Burning>,
    pub conduct_vuln: f64,
    pub corrupt_started_ms: u64,
    pub corrupt_initial: f64,
    pub corrupt_cap: f64,
    pub fracture_until_ms: u64,
    pub fracture_vuln: f64,
    pub charging: bool,
    pub interrupted: bool,
    pub weaken_rate: f64,
    pub weaken_until_ms: u64,
    pub airborne_until_ms: u64,
    pub immobilized_until_ms: u64,
    pub slowed_until_ms: [u32; 4],
    pub attachments: SmallVec<[TargetAttachment; 3]>,
    pub damage_pools: SmallVec<[DamagePoolInstance; 2]>,
}

impl Clone for TargetWorldState {
    fn clone(&self) -> Self {
        Self {
            conditions: self.conditions,
            enemy: self.enemy,
            finisher_ready: self.finisher_ready,
            target_count: self.target_count,
            def: self.def,
            base_res: self.base_res,
            poise_current: self.poise_current,
            poise_max: self.poise_max,
            stagger_until_ms: self.stagger_until_ms,
            primary: self.primary,
            secondary: self.secondary.clone(),
            break_stacks: self.break_stacks,
            burning: self.burning,
            conduct_vuln: self.conduct_vuln,
            corrupt_started_ms: self.corrupt_started_ms,
            corrupt_initial: self.corrupt_initial,
            corrupt_cap: self.corrupt_cap,
            fracture_until_ms: self.fracture_until_ms,
            fracture_vuln: self.fracture_vuln,
            charging: self.charging,
            interrupted: self.interrupted,
            weaken_rate: self.weaken_rate,
            weaken_until_ms: self.weaken_until_ms,
            airborne_until_ms: self.airborne_until_ms,
            immobilized_until_ms: self.immobilized_until_ms,
            slowed_until_ms: self.slowed_until_ms,
            attachments: SmallVec::from_slice(&self.attachments),
            damage_pools: SmallVec::from_slice(&self.damage_pools),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.conditions = source.conditions;
        self.enemy = source.enemy;
        self.finisher_ready = source.finisher_ready;
        self.target_count = source.target_count;
        self.def = source.def;
        self.base_res = source.base_res;
        self.poise_current = source.poise_current;
        self.poise_max = source.poise_max;
        self.stagger_until_ms = source.stagger_until_ms;
        self.primary = source.primary;
        clone_optional_box(&mut self.secondary, &source.secondary);
        self.break_stacks = source.break_stacks;
        self.burning = source.burning;
        self.conduct_vuln = source.conduct_vuln;
        self.corrupt_started_ms = source.corrupt_started_ms;
        self.corrupt_initial = source.corrupt_initial;
        self.corrupt_cap = source.corrupt_cap;
        self.fracture_until_ms = source.fracture_until_ms;
        self.fracture_vuln = source.fracture_vuln;
        self.charging = source.charging;
        self.interrupted = source.interrupted;
        self.weaken_rate = source.weaken_rate;
        self.weaken_until_ms = source.weaken_until_ms;
        self.airborne_until_ms = source.airborne_until_ms;
        self.immobilized_until_ms = source.immobilized_until_ms;
        self.slowed_until_ms = source.slowed_until_ms;
        copy_items(&mut self.attachments, &source.attachments);
        copy_items(&mut self.damage_pools, &source.damage_pools);
    }
}

impl TargetWorldState {
    #[inline]
    pub fn secondary_count(&self) -> usize {
        usize::from(self.target_count.saturating_sub(1)).min(3)
    }

    #[inline]
    pub fn secondaries(&self) -> &[TargetAuraState] {
        match self.secondary.as_deref() {
            Some(arr) => &arr[..self.secondary_count()],
            None => &[],
        }
    }

    #[inline]
    pub fn secondaries_mut(&mut self) -> &mut [TargetAuraState] {
        let n = self.secondary_count();
        match self.secondary.as_deref_mut() {
            Some(arr) => &mut arr[..n],
            None => &mut [],
        }
    }

    pub fn can_attack(&self, now: u64) -> bool {
        self.stagger_until_ms <= now
            && !self.primary.is_frozen(now)
            && self.airborne_until_ms <= now
            && self.immobilized_until_ms <= now
            && !self
                .attachments
                .iter()
                .any(|a| a.immobilizes && a.expires_combat_ms > now)
    }

    pub fn corrupt_shred(&self, now: u64) -> f64 {
        if !self.primary.is_corrupt(now) {
            return 0.0;
        }
        let seconds = (now - self.corrupt_started_ms) as f64 / 1000.0;
        (self.corrupt_initial + self.corrupt_cap * 0.07 * seconds).min(self.corrupt_cap)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Health {
    pub missing_hp: f64,
    pub shield: f64,
    pub shield_until_ms: u64,
    pub shield_atk: f64,
    evade_progress: f64,
    full_hp_guard_ready_ms: u64,
}

#[derive(Debug)]
pub struct WorldState {
    health: Option<Box<[Health; 4]>>,
    pub refunded_sp_milli: i64,
    pub link_stacks: u8,
    pub link_expiries: [u32; 4],
    pub clock: DualClock,
    pub sp_milli: i64,
    pub sp_consumed_total_milli: i64,
    pub expected_extra_sp_milli: i64,
    pub sp_recovered_total_milli: i64,
    pub sp_overflow_total_milli: i64,
    pub initial_controller_slot: u8,
    pub base_controller_slot: u8,
    pub controller_switch_ready_ms: u32,
    pub forced_controller: Option<(u8, u64)>,
    pub slot_formation: [u8; 4],
    pub slot0_elem: Elem,
    slots: [SlotWorldState; 4],
    slot_count: u8,
    pub has_competing_shared_aura: bool,
    pub next_combo_trigger_seq: u16,
    tactical_items: Option<[TacticalItemRuntime; 4]>,
    pub combo_prompts: [Option<ComboOpportunityInstance>; 4],
    pub combo_precedence: ComboPrecedence,
    pub buffs: Vec<BuffEntry>,
    pub active_fields: SmallVec<[ActiveFieldInstance; 2]>,
    pub saved_casts: SmallVec<[SavedCastContext; 2]>,
    pub sp_coupons: SmallVec<[OneShotSpRefundCoupon; 2]>,
    pub non_stacking_group_ready_ms: SmallVec<[(&'static str, u8, u32); 4]>,
    pub target: TargetWorldState,
    pub total_damage: f64,
    pub virtual_max_charge_eff: Option<[f64; 4]>,
}

impl Clone for WorldState {
    fn clone(&self) -> Self {
        let [a, b, c, d] = &self.slots;
        Self {
            health: self.health.clone(),
            refunded_sp_milli: self.refunded_sp_milli,
            link_stacks: self.link_stacks,
            link_expiries: self.link_expiries,
            clock: self.clock,
            sp_milli: self.sp_milli,
            sp_consumed_total_milli: self.sp_consumed_total_milli,
            expected_extra_sp_milli: self.expected_extra_sp_milli,
            sp_recovered_total_milli: self.sp_recovered_total_milli,
            sp_overflow_total_milli: self.sp_overflow_total_milli,
            initial_controller_slot: self.initial_controller_slot,
            base_controller_slot: self.base_controller_slot,
            controller_switch_ready_ms: self.controller_switch_ready_ms,
            forced_controller: self.forced_controller,
            slot_formation: self.slot_formation,
            slot0_elem: self.slot0_elem,
            slots: [a.clone(), b.clone(), c.clone(), d.clone()],
            slot_count: self.slot_count,
            has_competing_shared_aura: self.has_competing_shared_aura,
            next_combo_trigger_seq: self.next_combo_trigger_seq,
            tactical_items: self.tactical_items,
            combo_prompts: self.combo_prompts,
            combo_precedence: self.combo_precedence,
            buffs: self.buffs.clone(),
            active_fields: SmallVec::from_slice(&self.active_fields),
            saved_casts: SmallVec::from_slice(&self.saved_casts),
            sp_coupons: SmallVec::from_slice(&self.sp_coupons),
            non_stacking_group_ready_ms: SmallVec::from_slice(&self.non_stacking_group_ready_ms),
            target: self.target.clone(),
            total_damage: self.total_damage,
            virtual_max_charge_eff: self.virtual_max_charge_eff,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        clone_optional_box(&mut self.health, &source.health);
        self.refunded_sp_milli = source.refunded_sp_milli;
        self.link_stacks = source.link_stacks;
        self.link_expiries = source.link_expiries;
        self.clock = source.clock;
        self.sp_milli = source.sp_milli;
        self.sp_consumed_total_milli = source.sp_consumed_total_milli;
        self.expected_extra_sp_milli = source.expected_extra_sp_milli;
        self.sp_recovered_total_milli = source.sp_recovered_total_milli;
        self.sp_overflow_total_milli = source.sp_overflow_total_milli;
        self.initial_controller_slot = source.initial_controller_slot;
        self.base_controller_slot = source.base_controller_slot;
        self.controller_switch_ready_ms = source.controller_switch_ready_ms;
        self.forced_controller = source.forced_controller;
        self.slot_formation = source.slot_formation;
        self.slot0_elem = source.slot0_elem;
        for (slot, source) in self.slots.iter_mut().zip(&source.slots) {
            slot.clone_from(source);
        }
        self.slot_count = source.slot_count;
        self.has_competing_shared_aura = source.has_competing_shared_aura;
        self.next_combo_trigger_seq = source.next_combo_trigger_seq;
        self.tactical_items = source.tactical_items;
        self.combo_prompts = source.combo_prompts;
        self.combo_precedence = source.combo_precedence;
        self.buffs.clone_from(&source.buffs);
        copy_items(&mut self.active_fields, &source.active_fields);
        copy_items(&mut self.saved_casts, &source.saved_casts);
        copy_items(&mut self.sp_coupons, &source.sp_coupons);
        copy_items(
            &mut self.non_stacking_group_ready_ms,
            &source.non_stacking_group_ready_ms,
        );
        self.target.clone_from(&source.target);
        self.total_damage = source.total_damage;
        self.virtual_max_charge_eff = source.virtual_max_charge_eff;
    }
}

impl WorldState {
    pub fn check_and_mark_non_stacking_group(
        &mut self,
        group: &'static str,
        recipient: u8,
    ) -> bool {
        let now = clamp_ms_u32(self.clock.combat_ms);
        if let Some(entry) = self
            .non_stacking_group_ready_ms
            .iter_mut()
            .find(|(g, r, _)| *g == group && *r == recipient)
        {
            if entry.2 > now {
                return false;
            }
            entry.2 = now.saturating_add(100);
            return true;
        }
        self.non_stacking_group_ready_ms
            .push((group, recipient, now.saturating_add(100)));
        true
    }

    pub fn tactical_items(&self) -> Option<&[TacticalItemRuntime; 4]> {
        self.tactical_items.as_ref()
    }

    pub fn tactical_items_mut(&mut self) -> Option<&mut [TacticalItemRuntime; 4]> {
        self.tactical_items.as_mut()
    }

    #[inline]
    pub fn has_health_state(&self) -> bool {
        self.health.is_some()
    }

    pub fn health(&self, idx: usize) -> Health {
        self.health
            .as_ref()
            .map_or_else(Health::default, |slots| slots[idx])
    }

    pub fn health_mut(&mut self, idx: usize) -> &mut Health {
        &mut self.health.get_or_insert_default()[idx]
    }

    #[inline]
    pub fn hp_ratio(&self, idx: usize, squad: &[SquadSlotStatic]) -> f64 {
        let Some(slots) = self.health.as_ref() else {
            return 1.0;
        };
        let max_hp = squad
            .get(idx)
            .map_or(1.0, |m| f64::from(m.panel.report.hp.max(1)));
        (1.0 - slots[idx].missing_hp / max_hp).clamp(0.0, 1.0)
    }

    pub fn consume_slot_hp(
        &mut self,
        slot_idx: usize,
        max_hp: f64,
        amount_kind: HpConsumeAmount,
        amount_val: f64,
        floor_ratio: f64,
        bypass_shield: bool,
    ) -> (f64, f64) {
        let max_hp = max_hp.max(1.0);
        let floor_hp = max_hp * floor_ratio.clamp(0.0, 1.0);
        let now = self.clock.combat_ms;
        let cur_missing = self.health(slot_idx).missing_hp.clamp(0.0, max_hp);
        let cur_hp = (max_hp - cur_missing).max(0.0);
        let raw_cost = match amount_kind {
            HpConsumeAmount::CurrentHpRatio => cur_hp * amount_val.max(0.0),
            HpConsumeAmount::MaxHpRatio => max_hp * amount_val.max(0.0),
            HpConsumeAmount::Flat => amount_val.max(0.0),
        };
        if raw_cost <= 0.0 {
            return (0.0, (cur_hp / max_hp).clamp(0.0, 1.0));
        }
        let mut remaining = raw_cost;
        if !bypass_shield && self.health.is_some() {
            let sw = self.health_mut(slot_idx);
            if sw.shield_until_ms > now && sw.shield > 0.0 {
                let absorbed = sw.shield.min(remaining);
                sw.shield -= absorbed;
                remaining -= absorbed;
            }
        }
        let max_droppable = (cur_hp - floor_hp).max(0.0);
        let lost = remaining.min(max_droppable);
        if lost > 0.0 {
            let sw = self.health_mut(slot_idx);
            sw.missing_hp = (sw.missing_hp + lost).clamp(0.0, max_hp);
        }
        let new_hp = (cur_hp - lost).max(0.0);
        (lost, (new_hp / max_hp).clamp(0.0, 1.0))
    }

    pub fn incoming_modifiers(
        &self,
        squad: &[SquadSlotStatic],
        recipient: usize,
    ) -> IncomingModifiers {
        eval_incoming_modifiers(self, squad, recipient)
    }

    pub fn take_enemy_hit(
        &mut self,
        squad: &[SquadSlotStatic],
        events: &mut SmallVec<[BattleEvent; 8]>,
    ) -> bool {
        let slot = self.current_controller_slot();
        let now = self.clock.combat_ms;
        let conditions = self.target.conditions;
        let element = conditions.enemy_hit_element.unwrap_or(Elem::Physical);
        let panel = &squad[slot as usize].panel;
        let reduction = self
            .buffs
            .iter()
            .filter(|b| {
                b.expires_combat_ms > now
                    && matches!(b.stat, BuffStat::DmgReduction | BuffStat::Shelter)
                    && b.target.applies_to_slot(b.owner_slot, slot)
            })
            .map(|b| b.value)
            .fold(0.0, f64::max);
        let weaken = if self.target.weaken_until_ms > now {
            self.target.weaken_rate
        } else {
            0.0
        };
        let incoming = self.incoming_modifiers(squad, slot as usize);
        let defense = f64::from(panel.report.def);
        let defense_bonus = self.stat_bonus(slot as usize, BuffStat::DefensePct);
        let sw = self.health_mut(slot as usize);
        sw.evade_progress += incoming.immunity + panel.immunity[usize::from(element.is_spell())];
        if sw.evade_progress >= 1.0 - 1e-9 {
            sw.evade_progress -= 1.0;
            events.push(BattleEvent::simple(
                EventHeader {
                    actor: Some(slot),
                    instigator: Some(slot),
                    controller: slot,
                    phase: EventPhase::DeferredReaction,
                    program_index: None,
                },
                EventKind::AttackEvaded,
            ));
            return false;
        }
        let raw = conditions
            .enemy_hit_damage
            .unwrap_or_else(|| ((f64::from(panel.report.hp) * 0.15).round() as u32).max(1));
        if raw == 0 {
            return sw.shield_until_ms <= now || sw.shield <= 0.0;
        }
        let mut amount = f64::from(raw) * (100.0 + defense)
            / (100.0 + defense * (1.0 + defense_bonus))
            * (1.0 - panel.report.dmg_taken_reduction)
            * (1.0 - reduction)
            * (1.0 - weaken)
            * (1.0 + panel.damage_taken_pct[element.idx()]);
        if let Some((rate, cd)) = incoming.full_hp_guard
            && sw.missing_hp == 0.0
            && sw.full_hp_guard_ready_ms <= now
            && amount > 0.0
        {
            amount *= 1.0 - rate;
            sw.full_hp_guard_ready_ms = now + cd;
        }
        if sw.shield_until_ms > now {
            let absorbed = sw.shield.min(amount);
            amount -= absorbed;
            sw.shield -= absorbed;
        }
        sw.missing_hp = (sw.missing_hp + amount).min(f64::from(panel.report.hp));
        amount > 0.0
    }

    pub fn new(
        squad: &[SquadSlotStatic],
        target_in: &TargetInput,
        scenario: ScenarioMode,
        base_controller_slot: u8,
    ) -> Self {
        let hot_start = scenario == ScenarioMode::HotBurst;
        let sp_milli = COLD_START_SP_MILLI;
        let slot0_elem = SquadSlotStatic::slot0_elem(squad);

        let slot_count = squad.len().min(4) as u8;
        let mut slot_formation = [0u8, 1, 2, 3];
        for (i, s) in squad.iter().take(4).enumerate() {
            slot_formation[i] = s.slot;
        }

        let slots: [SlotWorldState; 4] = std::array::from_fn(|i| {
            let Some(s) = squad.get(i) else {
                return SlotWorldState::empty();
            };
            let start_energy = if hot_start { s.panel.ult_cost_milli } else { 0 };
            SlotWorldState {
                regs: SlotRegisterFile::default(),
                energy_milli: start_energy,
                ult_cost_milli: s.panel.ult_cost_milli,
                energy_lock_until_ms: 0,
                combo_cd_work_remain_x100: 0,
                combo_cd_rate_x100: 100,
                combo_cd_rate_until_ms: 0,
                ult_cd_until_ms: 0,
                actor_busy_until_ms: 0,
                spend_acc: SpendIntervalAcc {
                    start_milli: start_energy.clamp(0, i64::from(i32::MAX)) as i32,
                    ..SpendIntervalAcc::default()
                },
                ult_intervals: SmallVec::new(),
                combo_hit_pending: false,
                active_cast_kind: None,
                stats: SlotAccumStats::default(),
            }
        });

        let poise_max = if target_in.poise > 0.0 {
            target_in.poise
        } else {
            100.0
        };
        let target_count = target_in.target_count.clamp(1, 4);

        let combo_precedence = {
            let mut ranked: SmallVec<[(u8, usize); 4]> = squad
                .iter()
                .take(4)
                .enumerate()
                .filter_map(|(dense_idx, s)| s.pinned_combo_rank.map(|rank| (rank, dense_idx)))
                .collect();
            if ranked.len() >= 2 {
                ranked.sort_unstable_by_key(|&(rank, _)| rank);
                let order: SmallVec<[usize; 4]> = ranked.into_iter().map(|(_, d)| d).collect();
                ComboPrecedence::from_dense_order(&order)
            } else {
                ComboPrecedence::default()
            }
        };

        let mut world = Self {
            clock: DualClock::default(),
            refunded_sp_milli: 0,
            link_stacks: 0,
            link_expiries: [0; 4],
            sp_milli,
            sp_consumed_total_milli: 0,
            health: None,
            expected_extra_sp_milli: 0,
            sp_recovered_total_milli: 0,
            sp_overflow_total_milli: 0,
            initial_controller_slot: base_controller_slot,
            base_controller_slot,
            controller_switch_ready_ms: 0,
            forced_controller: None,
            slot_formation,
            slot0_elem,
            slots,
            slot_count,
            has_competing_shared_aura: false,
            next_combo_trigger_seq: 1,
            tactical_items: squad
                .iter()
                .any(|s| s.panel.tactical_item.is_some())
                .then(|| {
                    std::array::from_fn(|i| TacticalItemRuntime {
                        charges_left: squad
                            .get(i)
                            .and_then(|s| s.panel.tactical_item)
                            .map_or(0, |item| item.max_charges),
                        ..TacticalItemRuntime::default()
                    })
                }),
            combo_prompts: [None; 4],
            combo_precedence,
            buffs: Vec::new(),
            active_fields: SmallVec::new(),
            saved_casts: SmallVec::new(),
            sp_coupons: SmallVec::new(),
            non_stacking_group_ready_ms: SmallVec::new(),
            target: TargetWorldState {
                conditions: target_in.conditions,
                enemy: CATALOG.enemy_by_id(&target_in.enemy_id),
                finisher_ready: false,
                target_count,
                def: target_in.def.max(0.0),
                base_res: target_in.res.to_array(),
                poise_current: 0.0,
                poise_max,
                stagger_until_ms: 0,
                primary: TargetAuraState::default(),
                secondary: (target_count > 1).then(Box::default),
                break_stacks: 0,
                burning: None,
                conduct_vuln: 0.0,
                corrupt_started_ms: 0,
                corrupt_initial: 0.0,
                corrupt_cap: 0.0,
                fracture_until_ms: 0,
                fracture_vuln: 0.0,
                charging: false,
                interrupted: false,
                weaken_rate: 0.0,
                weaken_until_ms: 0,
                airborne_until_ms: 0,
                immobilized_until_ms: 0,
                slowed_until_ms: [0; 4],
                attachments: SmallVec::new(),
                damage_pools: SmallVec::new(),
            },
            total_damage: 0.0,
            virtual_max_charge_eff: None,
        };
        for i in 0..squad.len().min(4) {
            if let Some((trigger_key, dur_combat_ms, consumed_stacks, elem)) =
                run_slot_initializers(&mut world, squad, i, hot_start)
            {
                world.open_prompt_for_slot_with_prog(
                    i as u8,
                    Some(i as u8),
                    None,
                    trigger_key,
                    Some(crate::rules::EventKind::EnterCombat),
                    dur_combat_ms,
                    consumed_stacks,
                    elem,
                );
            }
        }
        world
    }

    #[inline]
    pub(crate) fn active_slots(&self) -> &[SlotWorldState] {
        &self.slots[..self.slot_count as usize]
    }

    #[inline]
    pub(crate) fn active_slots_mut(&mut self) -> &mut [SlotWorldState] {
        &mut self.slots[..self.slot_count as usize]
    }

    #[inline]
    pub(crate) fn slot(&self, idx: usize) -> Option<&SlotWorldState> {
        self.active_slots().get(idx)
    }

    #[inline]
    pub(crate) fn slot_mut(&mut self, idx: usize) -> Option<&mut SlotWorldState> {
        self.active_slots_mut().get_mut(idx)
    }

    #[inline]
    pub fn formation_slot(&self, dense_slot: u8) -> u8 {
        self.slot_formation
            .get(dense_slot as usize)
            .copied()
            .unwrap_or(dense_slot)
    }

    #[inline]
    pub fn current_controller_slot(&self) -> u8 {
        if let Some((fc, until)) = self.forced_controller
            && self.clock.combat_ms < until
        {
            return fc;
        }
        self.base_controller_slot
    }

    #[inline]
    pub fn control_until_ms(&self) -> Option<u64> {
        self.forced_controller
            .map(|(_, until)| until)
            .filter(|&until| until > self.clock.combat_ms)
    }

    pub fn control_tags(&self) -> StateTags {
        if self.control_until_ms().is_some() {
            StateTags::LOCK_SWITCH
        } else {
            StateTags::empty()
        }
    }

    pub fn slot_state_tags(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> StateTags {
        resolve_state_tags(
            &squad[slot_idx].program,
            &self.active_slots()[slot_idx].regs,
            self,
            squad,
            slot_idx,
        )
    }

    #[inline]
    pub fn controller_switch_cd_remain_ms(&self) -> u64 {
        u64::from(self.controller_switch_ready_ms).saturating_sub(self.clock.combat_ms)
    }

    pub fn controller_final_strike_can_trigger(
        &self,
        squad: &[SquadSlotStatic],
        target_slot: usize,
    ) -> bool {
        ir_fs_can_trigger(self, squad, target_slot)
    }

    pub fn active_stance_until_ms(
        &self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
    ) -> Option<u64> {
        let s = squad.get(slot_idx)?;
        resolve_active_stance_until_ms(
            &s.program,
            &self.active_slots()[slot_idx].regs,
            self,
            squad,
            slot_idx,
        )
    }

    pub fn off_controller_enhanced_stance_slot(&self, squad: &[SquadSlotStatic]) -> Option<u8> {
        let ctrl = self.current_controller_slot() as usize;
        for i in 0..squad.len() {
            if i != ctrl
                && self
                    .slot_state_tags(i, squad)
                    .contains(StateTags::ENHANCED_BASIC)
            {
                return Some(i as u8);
            }
        }
        None
    }

    pub fn refund_sp(&mut self, amount: i64) {
        let credited = amount.min(MAX_SP_MILLI - self.sp_milli);
        self.refunded_sp_milli += credited;
        self.sp_milli += credited;
        self.sp_overflow_total_milli += amount - credited;
        self.sp_consumed_total_milli = (self.sp_consumed_total_milli - amount).max(0);
    }

    pub fn spend_sp(&mut self, cost: i64) -> i64 {
        let refund = cost.min(self.refunded_sp_milli);
        self.refunded_sp_milli -= refund;
        self.sp_milli -= cost;
        self.sp_consumed_total_milli += cost;
        cost - refund
    }

    pub fn apply_cinematic_stop(&mut self, stop_ms: u32) -> Option<(u64, u64)> {
        let span = self.clock.apply_cinematic_stop(stop_ms)?;
        let now = self.clock.combat_ms;
        for slot in self.active_slots_mut() {
            let rate = if now < slot.combo_cd_rate_until_ms {
                slot.combo_cd_rate_x100
            } else {
                100
            };
            slot.combo_cd_work_remain_x100 = slot
                .combo_cd_work_remain_x100
                .saturating_sub(u64::from(stop_ms) * u64::from(rate));
        }
        Some(span)
    }

    #[inline]
    pub fn recover_sp(&mut self, amount_milli: i64) {
        let next_sp = self.sp_milli + amount_milli;
        if next_sp > MAX_SP_MILLI {
            self.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
            self.sp_milli = MAX_SP_MILLI;
        } else {
            self.sp_milli = next_sp;
        }
        self.sp_recovered_total_milli += amount_milli;
    }

    pub fn advance_combat_time(&mut self, delta_ms: u64) {
        if delta_ms == 0 {
            return;
        }
        let prev_ms = self.clock.combat_ms;
        self.clock.advance_combat(delta_ms);
        let now_ms = self.clock.combat_ms;

        self.recover_sp((delta_ms as i64) * NATURAL_SP_PER_COMBAT_MS);

        for sw in self.active_slots_mut() {
            if sw.combo_cd_work_remain_x100 == 0 {
                continue;
            }
            if sw.combo_cd_rate_x100 != 100 && sw.combo_cd_rate_until_ms > prev_ms {
                let boosted_ms = sw.combo_cd_rate_until_ms.min(now_ms) - prev_ms;
                let normal_ms = delta_ms.saturating_sub(boosted_ms);
                let work = boosted_ms * (sw.combo_cd_rate_x100 as u64) + normal_ms * 100;
                sw.combo_cd_work_remain_x100 = sw.combo_cd_work_remain_x100.saturating_sub(work);
            } else {
                sw.combo_cd_work_remain_x100 =
                    sw.combo_cd_work_remain_x100.saturating_sub(delta_ms * 100);
            }
            if now_ms >= sw.combo_cd_rate_until_ms {
                sw.combo_cd_rate_x100 = 100;
            }
        }

        for prompt in &mut self.combo_prompts {
            if let Some(p) = prompt
                && p.expires_ms() <= now_ms
            {
                *prompt = None;
            }
        }
        while self.link_stacks > 0
            && u64::from(self.link_expiries[self.link_stacks as usize - 1]) <= now_ms
        {
            self.link_stacks -= 1;
        }
        self.target
            .attachments
            .retain(|a| a.expires_combat_ms > now_ms);
        self.saved_casts.retain(|c| c.expires_combat_ms > now_ms);
        let secondary_count = self.target.secondary_count();
        for aura in std::iter::once(&mut self.target.primary).chain(
            self.target
                .secondary
                .as_deref_mut()
                .into_iter()
                .flat_map(move |arr| arr[..secondary_count].iter_mut()),
        ) {
            if aura.inflict_stacks > 0 && aura.inflict_until_ms <= now_ms {
                aura.clear_inflict();
            }
        }
        self.sp_coupons.retain(|c| c.expires_combat_ms > now_ms);
        if self.target.stagger_until_ms > 0 && now_ms >= self.target.stagger_until_ms {
            self.target.finisher_ready = false;
            self.target.stagger_until_ms = 0;
            self.target.poise_current = 0.0;
        }
    }

    pub fn combo_cd_remain_ms(&self, slot_idx: usize) -> u64 {
        let Some(sw) = self.slot(slot_idx) else {
            return 0;
        };
        if sw.combo_cd_work_remain_x100 == 0 {
            return 0;
        }
        let boosted = sw
            .combo_cd_rate_until_ms
            .saturating_sub(self.clock.combat_ms);
        let rate = u64::from(sw.combo_cd_rate_x100);
        let work = sw.combo_cd_work_remain_x100;
        if work <= boosted.saturating_mul(rate) {
            work.div_ceil(rate)
        } else {
            boosted + (work - boosted * rate).div_ceil(100)
        }
    }

    pub fn save_cast_context(&mut self, slot: u8, cast: CastContext, expires_combat_ms: u64) {
        if let Some(existing) = self
            .saved_casts
            .iter_mut()
            .find(|entry| entry.slot == slot && entry.cast.kind == cast.kind)
        {
            existing.cast = cast;
            existing.expires_combat_ms = expires_combat_ms;
        } else {
            self.saved_casts.push(SavedCastContext {
                slot,
                cast,
                expires_combat_ms,
            });
        }
    }

    pub fn lookup_saved_cast(
        &mut self,
        slot: u8,
        kind: HitSkillKind,
        consume: bool,
    ) -> Option<CastContext> {
        let now = self.clock.combat_ms;
        let pos = self
            .saved_casts
            .iter()
            .position(|entry| entry.slot == slot && entry.cast.kind == kind)?;
        let entry = if consume {
            self.saved_casts.swap_remove(pos)
        } else {
            self.saved_casts[pos]
        };
        (entry.expires_combat_ms > now).then_some(entry.cast)
    }

    pub fn grant_energy(
        &mut self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
        amount_milli: i64,
        source: EnergySourceTag,
    ) {
        if amount_milli <= 0 {
            return;
        }
        let now = self.clock.combat_ms;
        let Some(sw) = self.slot_mut(slot_idx) else {
            return;
        };
        if now < sw.energy_lock_until_ms {
            return;
        }
        let eff = if source.is_flat() {
            1.0
        } else {
            squad[slot_idx].panel.report.ult_charge_eff
        };
        let actual_gain = ((amount_milli as f64) * eff).round() as i64;
        sw.energy_milli = (sw.energy_milli + actual_gain).min(sw.ult_cost_milli);

        let delta_i32 = amount_milli.clamp(0, i64::from(i32::MAX)) as i32;
        match source {
            EnergySourceTag::Battle => {
                sw.spend_acc.base_battle_milli =
                    sw.spend_acc.base_battle_milli.saturating_add(delta_i32);
            }
            EnergySourceTag::Combo => {
                sw.spend_acc.base_combo_milli =
                    sw.spend_acc.base_combo_milli.saturating_add(delta_i32);
            }
            EnergySourceTag::SpConvert => {
                sw.spend_acc.base_sp_convert_milli =
                    sw.spend_acc.base_sp_convert_milli.saturating_add(delta_i32);
            }
            EnergySourceTag::TalentScaled => {
                sw.spend_acc.base_talent_milli =
                    sw.spend_acc.base_talent_milli.saturating_add(delta_i32);
            }
            EnergySourceTag::TalentFlat => {
                sw.spend_acc.flat_milli = sw.spend_acc.flat_milli.saturating_add(delta_i32);
            }
            EnergySourceTag::TacticalItem => {
                sw.spend_acc.flat_milli = sw.spend_acc.flat_milli.saturating_add(delta_i32);
                sw.spend_acc.tactical_item_milli =
                    sw.spend_acc.tactical_item_milli.saturating_add(delta_i32);
                sw.spend_acc.tactical_item_uses = sw.spend_acc.tactical_item_uses.saturating_add(1);
            }
        }
    }

    pub fn spend_ult_energy(&mut self, slot_idx: usize) {
        let Some(sw) = self.slot_mut(slot_idx) else {
            return;
        };
        let completed = sw.ult_intervals.partition_point(|iv| !iv.blocked);
        let cast_num = (completed as u8).saturating_add(1);
        sw.ult_intervals.insert(
            completed,
            CompletedSpendInterval {
                blocked: false,
                cast_number: cast_num,
                acc: sw.spend_acc,
                ult_cost_milli: u32::try_from(sw.ult_cost_milli).expect("catalog ultimate cost"),
            },
        );
        sw.energy_milli = 0;
        sw.spend_acc = SpendIntervalAcc {
            start_milli: 0,
            ..SpendIntervalAcc::default()
        };
    }

    #[inline]
    pub fn effective_energy_milli(&self, slot_idx: usize) -> i64 {
        let Some(sw) = self.slot(slot_idx) else {
            return 0;
        };
        let Some(max_effs) = self.virtual_max_charge_eff else {
            return sw.energy_milli;
        };
        let cap_eff = max_effs.get(slot_idx).copied().unwrap_or(1.0).max(1.0);
        let virt = i64::from(sw.spend_acc.start_milli)
            + i64::from(sw.spend_acc.flat_milli)
            + ((sw.spend_acc.total_base_milli() as f64) * cap_eff).round() as i64;
        virt.clamp(0, sw.ult_cost_milli)
    }

    #[inline]
    pub fn slot_peak_required_eff(&self, slot_idx: usize) -> f64 {
        let Some(sw) = self.slot(slot_idx) else {
            return 1.0;
        };
        let mut peak = 1.0_f64;
        for iv in &sw.ult_intervals {
            let req = iv
                .acc
                .required_eff(i64::from(iv.ult_cost_milli))
                .unwrap_or(9.99);
            if req > peak {
                peak = req;
            }
        }
        peak
    }

    pub fn record_blocked_ult_attempt(&mut self, slot_idx: usize) {
        let Some(sw) = self.slot_mut(slot_idx) else {
            return;
        };
        let cast_num = (sw.ult_intervals.len() as u8).saturating_add(1);
        sw.ult_intervals.push(CompletedSpendInterval {
            blocked: true,
            cast_number: cast_num,
            acc: sw.spend_acc,
            ult_cost_milli: u32::try_from(sw.ult_cost_milli).expect("catalog ultimate cost"),
        });
    }

    pub fn enhanced_form_until_ms(
        &self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
    ) -> Option<u64> {
        let sw = &self.active_slots()[slot_idx];
        if sw.energy_lock_until_ms <= self.clock.combat_ms {
            return None;
        }
        resolve_attack_chain(&squad[slot_idx].program, &sw.regs, self, squad, slot_idx)
            .is_enhanced_form
            .then_some(sw.energy_lock_until_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::types::{MoveEntry, SimMove};
    use std::mem::size_of;

    #[test]
    fn target_aura_state_transitions() {
        let mut aura = TargetAuraState::default();
        assert_eq!(
            aura.apply_inflict(Elem::Fire, 0),
            InflictOutcome::AppliedFirst
        );
        assert_eq!(aura.active_inflict_elem(), Some(Elem::Fire));
        assert_eq!(aura.inflict_stacks, 1);

        assert_eq!(
            aura.apply_inflict(Elem::Fire, 0),
            InflictOutcome::Stacked { new_stacks: 2 }
        );
        assert_eq!(
            aura.apply_inflict(Elem::Cryst, 0),
            InflictOutcome::CrossElement {
                prev_elem: Elem::Fire,
                consumed_stacks: 2,
                anomaly_kind: ArtsAnomalyKind::Frozen,
            }
        );
        assert_eq!(aura.inflict_stacks, 0);
        assert_eq!(aura.active_inflict_elem(), None);

        aura.apply_anomaly(ArtsAnomalyKind::Frozen, 1_000, 1, None);
        assert!(aura.is_frozen(6_999));
        assert!(!aura.is_frozen(7_000));
        assert_eq!(aura.active_anomaly_count(2_000), 1);

        aura.apply_inflict(Elem::Pulse, 0);
        aura.apply_inflict(Elem::Pulse, 0);
        assert_eq!(aura.consume_inflict(Some(Elem::Fire), 0), None);
        assert_eq!(
            aura.consume_inflict(Some(Elem::Pulse), 1),
            Some((Elem::Pulse, 1))
        );
        assert_eq!(aura.inflict_stacks, 1);
        assert_eq!(aura.consume_inflict(None, 0), Some((Elem::Pulse, 1)));
        assert_eq!(aura.active_inflict_elem(), None);
    }

    #[test]
    fn world_and_slot_state_sizes_stay_compact() {
        assert!(size_of::<SimMove>() <= 120);
        assert!(size_of::<MoveEntry>() <= 320);
        assert!(size_of::<SlotRegisterFile>() <= 512);
    }
}
