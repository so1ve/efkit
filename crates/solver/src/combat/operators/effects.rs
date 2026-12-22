use crate::combat::api::Elem;
use crate::combat::catalog::SkillLabel;

use super::LocalCueEnum;
use super::types::{
    ArtsAnomalyKind, AttachmentConsumeOn, BuffConsumeOn, BuffStackMode, BuffStat, BuffTarget,
    ElemFilter, EnergySourceTag, HitSkillKind, PhysAnomalyKind, SkillMask, StatusEffectKind,
    TargetScope,
};

#[derive(Clone, Debug)]
pub struct HitOrder {
    pub elem: Elem,
    pub mult: f64,
    pub kind: HitSkillKind,
    pub label: SkillLabel,
    pub poise: f64,
    pub hit_segments: u8,
    pub is_anchor_payoff: bool,
    pub extra_crit_rate: f64,
    pub extra_crit_dmg: f64,
    pub extra_dmg_bonus: f64,
    pub elem_vuln_amp: Option<(Elem, f64)>,
    pub ignore_res: f64,
}

impl HitOrder {
    pub fn new(
        elem: Elem,
        mult: f64,
        kind: HitSkillKind,
        label: impl Into<SkillLabel>,
        poise: f64,
    ) -> Self {
        Self {
            elem,
            mult,
            kind,
            label: label.into(),
            poise,
            hit_segments: 1,
            is_anchor_payoff: false,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_dmg_bonus: 0.0,
            elem_vuln_amp: None,
            ignore_res: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BuffRequest {
    pub key: &'static str,
    pub label: &'static str,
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
        label: &'static str,
        target: BuffTarget,
        stat: BuffStat,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self {
            key,
            label,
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
        label: &'static str,
        target: BuffTarget,
        stat: BuffStat,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(key, label, target, stat, elem_filter, value, dur_combat_ms)
            .with_stack_mode(BuffStackMode::SharedAura)
    }

    #[inline]
    pub const fn self_atk(
        key: &'static str,
        label: &'static str,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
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
        label: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
            BuffTarget::SelfOnly,
            BuffStat::DmgBonus(SkillMask::ALL),
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn team_atk(
        key: &'static str,
        label: &'static str,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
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
        label: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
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
        label: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
            BuffTarget::AllAllies,
            BuffStat::Amp,
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn team_arts(
        key: &'static str,
        label: &'static str,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
            BuffTarget::AllAllies,
            BuffStat::ArtsIntensity,
            ElemFilter::All,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn other_allies_atk(
        key: &'static str,
        label: &'static str,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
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
        label: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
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
        label: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
            BuffTarget::Enemy,
            BuffStat::Vuln,
            elem_filter,
            value,
            dur_combat_ms,
        )
    }

    #[inline]
    pub const fn enemy_res_shred(
        key: &'static str,
        label: &'static str,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self::new(
            key,
            label,
            BuffTarget::Enemy,
            BuffStat::ResShred,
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

#[derive(Clone, Debug)]
pub enum WorldEffect {
    DealHit(HitOrder),
    ApplyArtsInfliction {
        elem: Elem,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsInfliction {
        filter: Option<Elem>,
        emit_consume_fact: bool,
        scope: TargetScope,
    },
    ConsumeArtsInflictionStacks {
        filter: Option<Elem>,
        max_stacks: u8,
        emit_consume_fact: bool,
    },
    TriggerForcedArtsAnomaly {
        kind: ArtsAnomalyKind,
        dur_ms: u64,
        enh_rate: f64,
        extra_levels: u8,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsAnomalies {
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
    RecoverSkillSp {
        sp_milli: i64,
    },
    GrantSelfEnergy {
        amount_milli: i64,
        flat: bool,
        source: EnergySourceTag,
    },
    ApplyBuff(BuffRequest),
    ApplyStatusEffect {
        kind: StatusEffectKind,
        dur_combat_ms: u64,
    },
    OpenDamageRecordingPool {
        rate: f64,
        dur_combat_ms: u64,
        label: &'static str,
    },
    CloseDamageRecordingPool {
        poise: f64,
        label: &'static str,
    },
    OpenField {
        key: &'static str,
        label: SkillLabel,
        visual_tag: &'static str,
        dur_combat_ms: u64,
        consume_on_plunge: bool,
    },
    CloseField {
        key: &'static str,
    },
    AttachToTarget {
        key: &'static str,
        label: &'static str,
        visual_tag: &'static str,
        consume_on: AttachmentConsumeOn,
        linked_buff: Option<BuffRequest>,
    },
    RemoveTargetAttachment {
        key: &'static str,
    },
    OpenComboOpportunity {
        reason: &'static str,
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
    SetTargetControl {
        immobilize_ms: u64,
        slow_ms: u64,
    },
    TriggerHealProc {
        is_combo: bool,
        target_controller_only: bool,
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
    CancelNamedCue {
        timer_slot: u8,
    },
}

pub struct EffectEmitter<'a> {
    pub out: &'a mut Vec<WorldEffect>,
}

impl<'a> EffectEmitter<'a> {
    pub fn new(out: &'a mut Vec<WorldEffect>) -> Self {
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
    out: &'a mut Vec<WorldEffect>,
    wrap: fn(C) -> LocalCueEnum,
}

impl<'a, C: Copy> ScopedEffectEmitter<'a, C> {
    #[inline]
    pub fn emit(&mut self, fx: WorldEffect) {
        self.out.push(fx);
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

    #[inline]
    pub fn cancel_named_cue(&mut self, timer_slot: u8) {
        self.out.push(WorldEffect::CancelNamedCue { timer_slot });
    }
}

#[derive(Clone, Debug)]
pub enum CombatFact {
    FinalStrikeImpact {
        controller_slot: u8,
        target_was_clean: bool,
    },
    PlungeImpact {
        consumed_field_key: Option<&'static str>,
    },
    FieldExpired {
        owner_slot: u8,
        key: &'static str,
    },
    ArtsInflictionApplied {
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
    TargetStaggered,
    AttachmentConsumed {
        key: &'static str,
        owner_slot: u8,
        consumer_slot: u8,
    },
    AllyComboExecuted {
        source_slot: u8,
    },
}
