use crate::api::{BuffTarget, ComboTriggerKind, Elem, ElemFilter};

use super::LocalCueEnum;
use super::types::{
    ArtsAnomalyKind, AttachmentConsumeOn, AttachmentKind, BuffConsumeOn, BuffStackMode, BuffStat,
    EnergySourceTag, HitSkillKind, PhysAnomalyKind, SkillMask, TargetScope,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BasicStageSource {
    BasicChain,
    AerialVolley,
    TriggeredFinalStrike { source_slot: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasicStageMeta {
    pub stage_index: u8,
    pub total_stages: u8,
    pub duration_ms: u32,
    pub source: BasicStageSource,
}

#[derive(Clone, Debug)]
pub struct HitOrder {
    pub elem: Elem,
    pub flat_damage: f64,
    pub mult: f64,
    pub kind: HitSkillKind,
    pub hit_key: &'static str,
    pub poise: f64,
    pub hit_segments: u8,
    pub is_anchor_payoff: bool,
    pub finishes_ultimate: bool,
    pub is_final_strike: bool,
    pub extra_crit_rate: f64,
    pub extra_crit_dmg: f64,
    pub extra_dmg_bonus: f64,
    pub link_mult: f64,
    pub weapon_stacks: u8,
    pub cast_bonus: Option<(&'static str, f64)>,
    pub elem_vuln_amp: Option<(Elem, f64)>,
    pub ignore_res: f64,
    pub scope: TargetScope,
    pub basic_stage_meta: Option<BasicStageMeta>,
}

impl HitOrder {
    pub fn new(
        elem: Elem,
        mult: f64,
        kind: HitSkillKind,
        hit_key: &'static str,
        poise: f64,
    ) -> Self {
        Self {
            elem,
            flat_damage: 0.0,
            mult,
            kind,
            hit_key,
            poise,
            hit_segments: 1,
            is_anchor_payoff: false,
            finishes_ultimate: false,
            is_final_strike: false,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_dmg_bonus: 0.0,
            link_mult: 1.0,
            weapon_stacks: 0,
            cast_bonus: None,
            elem_vuln_amp: None,
            ignore_res: 0.0,
            scope: TargetScope::PrimaryOnly,
            basic_stage_meta: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BuffRequest {
    pub key: &'static str,
    pub target: BuffTarget,
    pub stat: BuffStat,
    pub elem_filter: ElemFilter,
    pub value: f64,
    pub dur_combat_ms: u64,
    pub stack_mode: BuffStackMode,
    pub consume_on: BuffConsumeOn,
}

impl BuffRequest {
    #[inline]
    pub const fn new(
        key: &'static str,
        target: BuffTarget,
        stat: BuffStat,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self {
            key,
            target,
            stat,
            elem_filter,
            value,
            dur_combat_ms,
            stack_mode: BuffStackMode::OwnerRefresh,
            consume_on: BuffConsumeOn::Never,
        }
    }

    #[inline]
    pub const fn shared_gear(
        key: &'static str,
        target: BuffTarget,
        stat: BuffStat,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(key, target, stat, elem_filter, value, dur_combat_ms)
            .with_stack_mode(BuffStackMode::SharedAura)
    }

    #[inline]
    pub const fn self_atk(key: &'static str, value: f64, dur_combat_ms: u64) -> Self {
        Self::new(
            key,
            BuffTarget::SelfOnly,
            BuffStat::AtkPct,
            ElemFilter::All,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn self_dmg(
        key: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            BuffTarget::SelfOnly,
            BuffStat::DmgBonus(SkillMask::ALL),
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn team_atk(key: &'static str, value: f64, dur_combat_ms: u64) -> Self {
        Self::new(
            key,
            BuffTarget::AllAllies,
            BuffStat::AtkPct,
            ElemFilter::All,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn team_dmg(
        key: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            BuffTarget::AllAllies,
            BuffStat::DmgBonus(SkillMask::ALL),
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn team_amp(
        key: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            BuffTarget::AllAllies,
            BuffStat::Amp,
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn team_arts(key: &'static str, value: f64, dur_combat_ms: u64) -> Self {
        Self::new(
            key,
            BuffTarget::AllAllies,
            BuffStat::ArtsIntensity,
            ElemFilter::All,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn other_allies_atk(key: &'static str, value: f64, dur_combat_ms: u64) -> Self {
        Self::new(
            key,
            BuffTarget::OtherAllies,
            BuffStat::AtkPct,
            ElemFilter::All,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn other_allies_dmg(
        key: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            BuffTarget::OtherAllies,
            BuffStat::DmgBonus(SkillMask::ALL),
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn enemy_vuln(
        key: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            BuffTarget::Enemy,
            BuffStat::Vuln,
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn with_stack_mode(mut self, stack_mode: BuffStackMode) -> Self {
        self.stack_mode = stack_mode;
        self
    }

    #[inline]
    pub const fn with_consume_on(mut self, consume_on: BuffConsumeOn) -> Self {
        self.consume_on = consume_on;
        self
    }
}

pub const DEFAULT_LINK_DURATION_MS: u64 = 20_000;
pub const DEFAULT_LAUNCH_AIRBORNE_MS: u64 = 1_000;

#[derive(Clone, Copy, Debug)]
pub struct ReactionOverride {
    pub duration_ms: u64,
    pub enh_rate: f64,
}

#[derive(Clone, Debug)]
pub enum WorldEffect {
    DealHit(HitOrder),
    DealPhysicalReaction {
        kind: PhysAnomalyKind,
        hit: HitOrder,
    },
    #[allow(dead_code)] // Endfield 2.0 primitive
    TriggerControllerFinalStrike {
        mult_override: Option<f64>,
        poise_override: Option<f64>,
        sp_gain_override_milli: Option<i64>,
        preserve_chain_progress: bool,
    },
    SetGuard {
        until_ms: u64,
    },
    ApplyArtsInfliction {
        reaction_override: Option<ReactionOverride>,
        elem: Elem,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsInfliction {
        max_stacks: u8,
        filter: Option<Elem>,
        emit_consume_fact: bool,
        scope: TargetScope,
    },
    TriggerForcedArtsAnomaly {
        kind: ArtsAnomalyKind,
        duration: Option<u64>,
        enh_rate: f64,
        level: u8,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsAnomalies {
        scope: TargetScope,
        burning: bool,
        conduct: bool,
        frozen: bool,
        corrupt: bool,
    },
    ApplyPhysAnomaly {
        kind: PhysAnomalyKind,
        applied_cc: bool,
        from_battle: bool,
        crush_mult_scale: f64,
    },
    AddBreakStacksDirectly {
        count: u8,
    },
    RefundCastSp {
        sp_milli: i64,
    },
    ExpectedSkillSp {
        sp_milli: i64,
    },
    ReduceSelfComboCd {
        amount_ms: u64,
    },
    RemoveBuff {
        key: &'static str,
    },
    Heal {
        target: super::HealTarget,
        amount: f64,
        extra_ratio: f64,
        source: HitSkillKind,
    },
    #[allow(dead_code)] // Endfield 2.0 primitive
    ConsumeHp {
        target: super::HpConsumeTarget,
        amount: super::HpConsumeAmount,
        floor_ratio: f64,
        bypass_shield: bool,
    },
    Shield {
        amount: f64,
        duration_ms: u64,
        attack: f64,
        target: super::ShieldTarget,
    },
    Weaken {
        rate: f64,
        duration_ms: u64,
    },
    RecoverSkillSp {
        sp_milli: i64,
    },
    GrantSelfEnergy {
        amount_milli: i64,
        source: EnergySourceTag,
    },
    ApplyBuff(BuffRequest),
    OpenDamageRecordingPool {
        expiry_hit_key: &'static str,
        expiry_poise: f64,
        rate: f64,
        dur_combat_ms: u64,
        key: &'static str,
    },
    CloseDamageRecordingPool {
        poise: f64,
        hit_key: &'static str,
    },
    OpenField {
        key: &'static str,
        dur_combat_ms: u64,
        consume_on_plunge: bool,
        plunge_policy_key: Option<&'static str>,
    },
    CloseField {
        key: &'static str,
    },
    AttachToTarget {
        key: &'static str,
        kind: AttachmentKind,
        consume_on: AttachmentConsumeOn,
        dur_combat_ms: u64,
        status_taken: Option<(ElemFilter, f64)>,
        immobilizes: bool,
    },
    GainLink {
        duration_ms: u64,
    },
    PhysicalControl {
        kind: super::PhysicalControl,
        duration_ms: u64,
        forced: bool,
        from_battle: bool,
    },
    ConsumeTargetAttachment {
        key: &'static str,
    },
    CloseComboOpportunity,
    OpenComboOpportunity {
        trigger: ComboTriggerKind,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    },
    ReduceSlotComboCd {
        target_slot: u8,
        amount_ms: u64,
    },
    ScaleSelfComboCdRemaining {
        keep_ratio: f64,
    },
    SetSelfComboCdRate {
        rate_x100: u32,
        until_combat_ms: u64,
    },
    SetForcedController {
        until_combat_ms: u64,
    },
    LockSelfEnergyGain {
        until_combat_ms: u64,
    },
    ArmOneShotAllySpRefund {
        elem_mask: u8,
        min_cost_milli: i64,
        refund_milli: i64,
        dur_combat_ms: u64,
    },
    ClearTargetControl {
        slow: bool,
        immobilize: bool,
    },
    ExtendAirborne {
        until_ms: u64,
    },
    SetTargetControl {
        immobilize_ms: u64,
        slow_ms: u64,
    },
    ScheduleLocalCue {
        delay_combat_ms: u64,
        cue: LocalCueEnum,
        drains_tail: bool,
    },
    ScheduleNamedCue {
        timer_slot: u8,
        delay_combat_ms: u64,
        cue: LocalCueEnum,
        drains_tail: bool,
    },
    FinishNamedCue {
        timer_slot: u8,
        effects: Vec<WorldEffect>,
    },
    CancelNamedCue {
        timer_slot: u8,
    },
    PreserveCastContext {
        dur_combat_ms: u64,
    },
    WithPreservedCast {
        kind: HitSkillKind,
        consume: bool,
        effects: Vec<WorldEffect>,
    },
}

impl WorldEffect {
    /// Exhaustive classification for beam SP-wait budgeting: any newly added `WorldEffect`
    /// must be explicitly classified here rather than silently falling through a wildcard.
    pub fn is_setup_effect(&self) -> bool {
        match self {
            Self::ApplyBuff(b) => matches!(
                b.target,
                BuffTarget::AllAllies
                    | BuffTarget::OtherAllies
                    | BuffTarget::Slot(_)
                    | BuffTarget::Enemy
            ),
            Self::TriggerControllerFinalStrike { .. }
            | Self::ConsumeHp { .. }
            | Self::OpenField { .. }
            | Self::OpenDamageRecordingPool { .. }
            | Self::AttachToTarget { .. }
            | Self::ScheduleLocalCue { .. }
            | Self::ScheduleNamedCue { .. }
            | Self::OpenComboOpportunity { .. }
            | Self::PhysicalControl { .. }
            | Self::ApplyPhysAnomaly { .. }
            | Self::ApplyArtsInfliction { .. }
            | Self::TriggerForcedArtsAnomaly { .. }
            | Self::ConsumeArtsInfliction { .. }
            | Self::ConsumeArtsAnomalies { .. }
            | Self::AddBreakStacksDirectly { .. }
            | Self::DealPhysicalReaction { .. }
            | Self::ReduceSelfComboCd { .. }
            | Self::ReduceSlotComboCd { .. }
            | Self::GainLink { .. }
            | Self::ArmOneShotAllySpRefund { .. } => true,
            Self::FinishNamedCue { effects, .. } | Self::WithPreservedCast { effects, .. } => {
                effects.iter().any(Self::is_setup_effect)
            }
            Self::DealHit(_)
            | Self::SetGuard { .. }
            | Self::RefundCastSp { .. }
            | Self::ExpectedSkillSp { .. }
            | Self::RemoveBuff { .. }
            | Self::Heal { .. }
            | Self::Shield { .. }
            | Self::Weaken { .. }
            | Self::RecoverSkillSp { .. }
            | Self::GrantSelfEnergy { .. }
            | Self::CloseDamageRecordingPool { .. }
            | Self::CloseField { .. }
            | Self::ConsumeTargetAttachment { .. }
            | Self::CloseComboOpportunity
            | Self::ScaleSelfComboCdRemaining { .. }
            | Self::SetSelfComboCdRate { .. }
            | Self::SetForcedController { .. }
            | Self::LockSelfEnergyGain { .. }
            | Self::ClearTargetControl { .. }
            | Self::ExtendAirborne { .. }
            | Self::SetTargetControl { .. }
            | Self::CancelNamedCue { .. }
            | Self::PreserveCastContext { .. } => false,
        }
    }
}

pub type EffectList = smallvec::SmallVec<[WorldEffect; 4]>;

pub struct EffectEmitter<'a> {
    pub out: &'a mut EffectList,
}

impl<'a> EffectEmitter<'a> {
    pub fn new(out: &'a mut EffectList) -> Self {
        Self { out }
    }

    pub fn scoped<C: Copy>(&mut self, wrap: fn(C) -> LocalCueEnum) -> ScopedEffectEmitter<'_, C> {
        ScopedEffectEmitter {
            out: self.out,
            wrap,
        }
    }
}

pub struct ScopedEffectEmitter<'a, C: Copy> {
    out: &'a mut EffectList,
    wrap: fn(C) -> LocalCueEnum,
}

impl<'a, C: Copy> ScopedEffectEmitter<'a, C> {
    #[inline]
    pub fn emit(&mut self, fx: WorldEffect) {
        self.out.push(fx);
    }

    #[inline]
    pub fn hit(&mut self, order: HitOrder) {
        self.out.push(WorldEffect::DealHit(order));
    }

    #[inline]
    pub fn buff(&mut self, request: BuffRequest) {
        self.out.push(WorldEffect::ApplyBuff(request));
    }

    #[inline]
    pub fn combo_energy(&mut self, amount_milli: i64) {
        self.out.push(WorldEffect::GrantSelfEnergy {
            amount_milli,
            source: EnergySourceTag::Combo,
        });
    }

    #[inline]
    pub fn open_combo(
        &mut self,
        trigger: ComboTriggerKind,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    ) {
        self.out.push(WorldEffect::OpenComboOpportunity {
            trigger,
            dur_combat_ms,
            consumed_stacks,
            elem,
        });
    }

    #[inline]
    pub fn schedule_cue(&mut self, delay_combat_ms: u64, cue: C) {
        self.out.push(WorldEffect::ScheduleLocalCue {
            delay_combat_ms,
            cue: (self.wrap)(cue),
            drains_tail: true,
        });
    }

    #[inline]
    pub fn schedule_passive_expiry_cue(&mut self, delay_combat_ms: u64, cue: C) {
        self.out.push(WorldEffect::ScheduleLocalCue {
            delay_combat_ms,
            cue: (self.wrap)(cue),
            drains_tail: false,
        });
    }

    #[inline]
    pub fn schedule_named_cue(&mut self, timer_slot: u8, delay_combat_ms: u64, cue: C) {
        self.out.push(WorldEffect::ScheduleNamedCue {
            timer_slot,
            delay_combat_ms,
            cue: (self.wrap)(cue),
            drains_tail: true,
        });
    }

    #[inline]
    pub fn schedule_named_passive_cue(&mut self, timer_slot: u8, delay_combat_ms: u64, cue: C) {
        self.out.push(WorldEffect::ScheduleNamedCue {
            timer_slot,
            delay_combat_ms,
            cue: (self.wrap)(cue),
            drains_tail: false,
        });
    }

    /// Resolve an early detonation with the cast that scheduled the timer.
    pub fn finish_named_cue(
        &mut self,
        timer_slot: u8,
        emit: impl FnOnce(&mut ScopedEffectEmitter<'_, C>),
    ) {
        let mut effects = EffectList::new();
        emit(&mut ScopedEffectEmitter {
            out: &mut effects,
            wrap: self.wrap,
        });
        self.out.push(WorldEffect::FinishNamedCue {
            timer_slot,
            effects: effects.into_vec(),
        });
    }

    #[inline]
    pub fn cancel_named_cue(&mut self, timer_slot: u8) {
        self.out.push(WorldEffect::CancelNamedCue { timer_slot });
    }

    #[inline]
    pub fn preserve_cast(&mut self, dur_combat_ms: u64) {
        self.out
            .push(WorldEffect::PreserveCastContext { dur_combat_ms });
    }

    pub fn with_preserved_cast(
        &mut self,
        kind: HitSkillKind,
        consume: bool,
        emit: impl FnOnce(&mut ScopedEffectEmitter<'_, C>),
    ) {
        let mut effects = EffectList::new();
        emit(&mut ScopedEffectEmitter {
            out: &mut effects,
            wrap: self.wrap,
        });
        self.out.push(WorldEffect::WithPreservedCast {
            kind,
            consume,
            effects: effects.into_vec(),
        });
    }
}

pub type FactList = smallvec::SmallVec<[CombatFact; 8]>;

#[derive(Clone, Copy, Debug)]
pub enum CombatFact {
    AttackEvaded {
        slot: u8,
    },
    EnemyCharging,
    TargetDefeated,
    Healed {
        source_slot: u8,
        slot: u8,
        was_full: bool,
        #[allow(dead_code)] // Endfield 2.0 primitive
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
    EnhancedAttackImpact {
        slot: u8,
        stage: u8,
    },
    FinisherImpact,
    Shattered {
        source_slot: u8,
    },
    AttachmentApplied {
        kind: AttachmentKind,
    },
    AmplifiedSkillHit {
        source_slot: u8,
    },
    FinalStrikeImpact {
        controller_slot: u8,
        target_was_clean: bool,
        infliction: Option<Elem>,
        frozen: bool,
    },
    PlungeImpact {
        consumed_field_key: Option<&'static str>,
    },
    FieldExpired {
        owner_slot: u8,
        key: &'static str,
    },
    ArtsInflictionApplied {
        primary: bool,
        elem: Elem,
        new_stacks: u8,
    },
    SpellBurstTriggered {
        elem: Elem,
    },
    ArtsInflictionConsumed {
        elem: Elem,
        consumed_stacks: u8,
    },
    ArtsAnomalyApplied {
        primary: bool,
        source_slot: u8,
        kind: ArtsAnomalyKind,
        levels: u8,
    },
    ArtsAnomalyConsumed {
        kind: ArtsAnomalyKind,
    },
    PhysAnomalyApplied {
        source_slot: u8,
        kind: PhysAnomalyKind,
        new_break_stacks: u8,
        consumed_break_stacks: u8,
        applied_cc: bool,
    },
    TargetControlApplied,
    TargetLaunched,
    TargetStaggered,
    StaggerNodeReached,
    ControllerAttacked {
        blocked: bool,
        damaged: bool,
    },
    LinkGained {
        source_slot: u8,
        stacks: u8,
    },
    AttachmentConsumed {
        kind: AttachmentKind,
        owner_slot: u8,
        consumer_slot: u8,
    },
    AllyComboExecuted {
        source_slot: u8,
    },
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatFactKind {
    AttackEvaded = 0,
    EnemyCharging = 1,
    TargetDefeated = 2,
    Healed = 3,
    EnhancedAttackImpact = 4,
    FinisherImpact = 5,
    Shattered = 6,
    AttachmentApplied = 7,
    AmplifiedSkillHit = 8,
    FinalStrikeImpact = 9,
    PlungeImpact = 10,
    FieldExpired = 11,
    ArtsInflictionApplied = 12,
    SpellBurstTriggered = 13,
    ArtsInflictionConsumed = 14,
    ArtsAnomalyApplied = 15,
    ArtsAnomalyConsumed = 16,
    PhysAnomalyApplied = 17,
    TargetControlApplied = 18,
    TargetLaunched = 19,
    TargetStaggered = 20,
    StaggerNodeReached = 21,
    ControllerAttacked = 22,
    LinkGained = 23,
    AttachmentConsumed = 24,
    AllyComboExecuted = 25,
    SlotHpLost = 26,
}

impl CombatFact {
    #[inline]
    pub const fn kind(&self) -> CombatFactKind {
        match self {
            Self::AttackEvaded { .. } => CombatFactKind::AttackEvaded,
            Self::EnemyCharging => CombatFactKind::EnemyCharging,
            Self::TargetDefeated => CombatFactKind::TargetDefeated,
            Self::Healed { .. } => CombatFactKind::Healed,
            Self::SlotHpLost { .. } => CombatFactKind::SlotHpLost,
            Self::EnhancedAttackImpact { .. } => CombatFactKind::EnhancedAttackImpact,
            Self::FinisherImpact => CombatFactKind::FinisherImpact,
            Self::Shattered { .. } => CombatFactKind::Shattered,
            Self::AttachmentApplied { .. } => CombatFactKind::AttachmentApplied,
            Self::AmplifiedSkillHit { .. } => CombatFactKind::AmplifiedSkillHit,
            Self::FinalStrikeImpact { .. } => CombatFactKind::FinalStrikeImpact,
            Self::PlungeImpact { .. } => CombatFactKind::PlungeImpact,
            Self::FieldExpired { .. } => CombatFactKind::FieldExpired,
            Self::ArtsInflictionApplied { .. } => CombatFactKind::ArtsInflictionApplied,
            Self::SpellBurstTriggered { .. } => CombatFactKind::SpellBurstTriggered,
            Self::ArtsInflictionConsumed { .. } => CombatFactKind::ArtsInflictionConsumed,
            Self::ArtsAnomalyApplied { .. } => CombatFactKind::ArtsAnomalyApplied,
            Self::ArtsAnomalyConsumed { .. } => CombatFactKind::ArtsAnomalyConsumed,
            Self::PhysAnomalyApplied { .. } => CombatFactKind::PhysAnomalyApplied,
            Self::TargetControlApplied => CombatFactKind::TargetControlApplied,
            Self::TargetLaunched => CombatFactKind::TargetLaunched,
            Self::TargetStaggered => CombatFactKind::TargetStaggered,
            Self::StaggerNodeReached => CombatFactKind::StaggerNodeReached,
            Self::ControllerAttacked { .. } => CombatFactKind::ControllerAttacked,
            Self::LinkGained { .. } => CombatFactKind::LinkGained,
            Self::AttachmentConsumed { .. } => CombatFactKind::AttachmentConsumed,
            Self::AllyComboExecuted { .. } => CombatFactKind::AllyComboExecuted,
        }
    }

    #[inline]
    pub const fn bit(&self) -> u64 {
        1u64 << (self.kind() as u8)
    }
}
