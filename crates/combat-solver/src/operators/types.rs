use crate::api::{
    AttrKey, BuffStatKind, ComboTriggerKind, DummyTriggerKind, Elem, ElemFilter, HoldKind,
    InstructionActionKind, MoveBlockReason, OperatorPanelReport, RoleBadgeKey, SkillSlotKey,
    StanceId, TargetStateReq,
};
use crate::catalog::CatalogOperator;

use super::helpers::standard_attack_chain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionButton {
    Battle,
    Combo,
    Ultimate,
    Context,
}

impl ActionButton {
    pub(crate) fn action(self, form: FormId) -> InstructionActionKind {
        match self {
            ActionButton::Battle => InstructionActionKind::Battle,
            ActionButton::Combo => InstructionActionKind::Combo,
            ActionButton::Ultimate => InstructionActionKind::Ultimate,
            ActionButton::Context => match form {
                FormId::PICKUP => InstructionActionKind::Pickup,
                FormId::PLUNGE => InstructionActionKind::Plunge,
                FormId::SWITCH_CONTROLLER => InstructionActionKind::SwitchController,
                _ => unreachable!("invalid context form"),
            },
        }
    }
}

/// Static within a kit, including when another form replaces the default move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FormId(pub u8);

impl FormId {
    pub const BATTLE: Self = Self(0);
    pub const COMBO: Self = Self(1);
    pub const ULTIMATE: Self = Self(2);
    pub const PLUNGE: Self = Self(3);
    pub const PICKUP: Self = Self(4);
    pub const DERIVED_0: Self = Self(5);
    pub const DERIVED_1: Self = Self(6);
    // Synthetic scheduler entry, never emitted by a kit or included in its mask.
    pub(crate) const SWITCH_CONTROLLER: Self = Self(15);
    pub const MAX_PER_SLOT: u8 = 16;

    pub(crate) fn explicit(self) -> Option<Self> {
        (!matches!(self, Self::BATTLE | Self::COMBO | Self::ULTIMATE)).then_some(self)
    }

    pub(crate) const fn local_bit(self) -> u16 {
        1u16 << self.0
    }

    pub const fn mask_bit(self, slot: u8) -> u64 {
        (self.local_bit() as u64) << (slot as u32 * Self::MAX_PER_SLOT as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaitTarget {
    MaxStacks,
    PoolSettle,
    DurationMs(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SimCommand {
    Cast {
        slot: u8,
        button: ActionButton,
        form: FormId,
    },
    SwitchController {
        to_slot: u8,
    },
    Wait(WaitTarget),
}

impl InstructionActionKind {
    pub(crate) fn command(
        self,
        slot: u8,
        form: Option<FormId>,
        hold_kind: Option<HoldKind>,
        hold_ms: Option<u32>,
    ) -> SimCommand {
        let (button, base) = match self {
            Self::Battle => (ActionButton::Battle, FormId::BATTLE),
            Self::Combo => (ActionButton::Combo, FormId::COMBO),
            Self::Ultimate => (ActionButton::Ultimate, FormId::ULTIMATE),
            Self::Plunge => (ActionButton::Context, FormId::PLUNGE),
            Self::Pickup => (ActionButton::Context, FormId::PICKUP),
            Self::SwitchController => return SimCommand::SwitchController { to_slot: slot },
            Self::Hold => {
                return SimCommand::Wait(match hold_kind.unwrap_or(HoldKind::CustomDuration) {
                    HoldKind::MaxStacks => WaitTarget::MaxStacks,
                    HoldKind::PoolSettle => WaitTarget::PoolSettle,
                    HoldKind::CustomDuration => WaitTarget::DurationMs(hold_ms.unwrap_or(1000)),
                });
            }
        };
        SimCommand::Cast {
            slot,
            button,
            form: form.unwrap_or(base),
        }
    }
}

impl SimCommand {
    pub(crate) fn action(self) -> InstructionActionKind {
        match self {
            Self::Cast { button, form, .. } => button.action(form),
            Self::SwitchController { .. } => InstructionActionKind::SwitchController,
            Self::Wait(_) => InstructionActionKind::Hold,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HitSkillKind {
    Attack,
    Battle,
    Combo,
    Ultimate,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TargetScope {
    #[default]
    PrimaryOnly,
    SecondaryOnly,
    AllTargets,
    UpTo(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtsAnomalyKind {
    Burning,
    Conduct,
    Frozen,
    Corrupt,
    NaturalBurst,
}

#[derive(Clone, Copy, Debug)]
pub enum ShieldTarget {
    SelfOnly,
    SelfAndAlly,
    Team,
}

#[derive(Clone, Copy, Debug)]
pub enum HealTarget {
    Team,
    TeamWithLowHpBonus { threshold: f64, bonus: f64 },
    Controller,
    ControllerOrLowest,
    Slot(u8),
}

#[allow(dead_code)] // Endfield 2.0 primitive
#[derive(Clone, Copy, Debug)]
pub enum HpConsumeTarget {
    SelfOnly,
    Controller,
    Team,
    Slot(u8),
}

#[allow(dead_code)] // Endfield 2.0 primitive
#[derive(Clone, Copy, Debug)]
pub enum HpConsumeAmount {
    FractionOfCurrent(f64),
    FractionOfMax(f64),
    Flat(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysicalControl {
    Launch,
    Knockdown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysAnomalyKind {
    Break,
    Crush,
    Fracture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnergySourceTag {
    Battle,
    Combo,
    SpConvert,
    TalentScaled,
    TalentFlat,
    TacticalItem,
}

impl EnergySourceTag {
    #[inline]
    pub const fn is_flat(self) -> bool {
        matches!(self, Self::TalentFlat | Self::TacticalItem)
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct SkillMask: u8 {
        const ATTACK = 1 << 0;
        const BATTLE = 1 << 1;
        const COMBO = 1 << 2;
        const ULTIMATE = 1 << 3;
        const ALL = Self::ATTACK.bits()
            | Self::BATTLE.bits()
            | Self::COMBO.bits()
            | Self::ULTIMATE.bits();
    }
}

impl SkillMask {
    #[inline]
    pub const fn matches(self, kind: HitSkillKind) -> bool {
        if self.bits() == Self::ALL.bits() {
            return true;
        }
        let bit = match kind {
            HitSkillKind::Attack => Self::ATTACK.bits(),
            HitSkillKind::Battle => Self::BATTLE.bits(),
            HitSkillKind::Combo => Self::COMBO.bits(),
            HitSkillKind::Ultimate => Self::ULTIMATE.bits(),
            HitSkillKind::Other => 0,
        };
        (self.bits() & bit) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuffStat {
    AtkPct,
    DmgBonus(SkillMask),
    Amp,
    DmgReduction,
    Shelter,
    DefensePct,
    HealOutput,
    Vuln,
    CritRate,
    CritDmg,
    ArtsIntensity,
    AllAttrPct,
    ConductOmni,
    CrushScale,
    IgnoreRes,
    FinalStrike { poise: u8 },
    BurstTaken,
}

impl BuffStat {
    #[inline]
    pub const fn api_kind(self) -> BuffStatKind {
        match self {
            Self::AtkPct => BuffStatKind::AtkPct,
            Self::DmgBonus(_) => BuffStatKind::DmgBonus,
            Self::Amp => BuffStatKind::Amp,
            Self::DefensePct => BuffStatKind::DefensePct,
            Self::HealOutput => BuffStatKind::HealOutput,
            Self::DmgReduction | Self::Shelter => BuffStatKind::DmgReduction,
            Self::Vuln => BuffStatKind::Vuln,
            Self::CritRate => BuffStatKind::CritRate,
            Self::CritDmg => BuffStatKind::CritDmg,
            Self::ArtsIntensity => BuffStatKind::ArtsIntensity,
            Self::AllAttrPct => BuffStatKind::AllAttrPct,
            Self::ConductOmni => BuffStatKind::ConductOmni,
            Self::CrushScale => BuffStatKind::CrushScale,
            Self::IgnoreRes => BuffStatKind::ResShred,
            Self::FinalStrike { .. } => BuffStatKind::DmgBonus,
            Self::BurstTaken => BuffStatKind::Vuln,
        }
    }

    #[inline]
    pub const fn is_enemy_debuff(self) -> bool {
        match self {
            Self::Vuln | Self::IgnoreRes | Self::BurstTaken | Self::Amp => true,
            Self::AtkPct
            | Self::DmgBonus(_)
            | Self::DmgReduction
            | Self::Shelter
            | Self::DefensePct
            | Self::HealOutput
            | Self::CritRate
            | Self::CritDmg
            | Self::ArtsIntensity
            | Self::AllAttrPct
            | Self::ConductOmni
            | Self::CrushScale
            | Self::FinalStrike { .. } => false,
        }
    }

    #[inline]
    pub const fn is_offensive_ally_buff(self) -> bool {
        match self {
            Self::Amp
            | Self::DmgBonus(_)
            | Self::AtkPct
            | Self::CritRate
            | Self::CritDmg
            | Self::AllAttrPct
            | Self::ArtsIntensity
            | Self::ConductOmni
            | Self::CrushScale
            | Self::FinalStrike { .. } => true,
            Self::DmgReduction
            | Self::Shelter
            | Self::DefensePct
            | Self::HealOutput
            | Self::Vuln
            | Self::IgnoreRes
            | Self::BurstTaken => false,
        }
    }

    #[inline]
    pub const fn is_short_window_trigger(self) -> bool {
        match self {
            Self::Amp | Self::Vuln | Self::IgnoreRes | Self::BurstTaken => true,
            Self::AtkPct
            | Self::DmgBonus(_)
            | Self::DmgReduction
            | Self::Shelter
            | Self::DefensePct
            | Self::HealOutput
            | Self::CritRate
            | Self::CritDmg
            | Self::ArtsIntensity
            | Self::AllAttrPct
            | Self::ConductOmni
            | Self::CrushScale
            | Self::FinalStrike { .. } => false,
        }
    }

    #[inline]
    pub const fn charge_loop_enemy_weight(self) -> f64 {
        match self {
            Self::IgnoreRes => 1.1,
            Self::Vuln => 1.0,
            Self::BurstTaken => 0.9,
            Self::AtkPct
            | Self::DmgBonus(_)
            | Self::Amp
            | Self::DmgReduction
            | Self::Shelter
            | Self::DefensePct
            | Self::HealOutput
            | Self::CritRate
            | Self::CritDmg
            | Self::ArtsIntensity
            | Self::AllAttrPct
            | Self::ConductOmni
            | Self::CrushScale
            | Self::FinalStrike { .. } => 0.0,
        }
    }

    #[inline]
    pub const fn charge_loop_team_weight(self) -> f64 {
        match self {
            Self::Amp => 1.0,
            Self::AtkPct | Self::DmgBonus(_) | Self::FinalStrike { .. } => 0.65,
            Self::CritRate
            | Self::CritDmg
            | Self::AllAttrPct
            | Self::ArtsIntensity
            | Self::ConductOmni
            | Self::CrushScale => 0.50,
            Self::DmgReduction
            | Self::Shelter
            | Self::DefensePct
            | Self::HealOutput
            | Self::Vuln
            | Self::IgnoreRes
            | Self::BurstTaken => 0.0,
        }
    }

    #[inline]
    pub const fn charge_loop_slot_scale(self) -> f64 {
        match self {
            Self::Amp => 1.0,
            Self::AtkPct
            | Self::DmgBonus(_)
            | Self::CritRate
            | Self::CritDmg
            | Self::FinalStrike { .. } => 0.65,
            Self::ConductOmni | Self::CrushScale | Self::AllAttrPct | Self::ArtsIntensity => 0.50,
            Self::DmgReduction
            | Self::Shelter
            | Self::DefensePct
            | Self::HealOutput
            | Self::Vuln
            | Self::IgnoreRes
            | Self::BurstTaken => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BuffConsumeOn {
    #[default]
    Never,
    NextCast(HitSkillKind),
    NextCrush,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BuffStackMode {
    #[default]
    OwnerRefresh,
    /// Recompute a live modifier without another application or gear proc.
    Recalculate,
    Independent {
        max_stacks: u8,
    },
    OwnerStack {
        max_stacks: u8,
    },
    SharedAura,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AttachmentKind {
    #[default]
    Generic,
    OriginiumCrystal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentConsumeOn {
    PhysAnomaly,
}

#[derive(Clone, Copy, Debug)]
pub struct TargetAttachment {
    pub key: &'static str,
    pub kind: AttachmentKind,
    pub owner_slot: u8,
    pub consume_on: AttachmentConsumeOn,
    pub expires_combat_ms: u64,
    pub status_taken: Option<(ElemFilter, f64)>,
    pub immobilizes: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HitModifiers {
    pub extra_crit_dmg: f64,
    pub extra_dmg_bonus: f64,
    pub dmg_trace_key: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StanceCondition {
    WisdGteWill,
    WillGtWisd,
}

impl StanceCondition {
    #[inline]
    pub const fn matches(self, wisd: i32, will: i32) -> bool {
        match self {
            Self::WisdGteWill => wisd >= will,
            Self::WillGtWisd => will > wisd,
        }
    }

    #[inline]
    pub const fn probe_wisd_will(self) -> (i32, i32) {
        match self {
            Self::WisdGteWill => (1000, 0),
            Self::WillGtWisd => (0, 1000),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StanceSpec {
    pub id: StanceId,
    pub badge: RoleBadgeKey,
    pub condition: StanceCondition,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KitBuildProfile {
    pub support_scaling_attrs: &'static [AttrKey],
    pub can_flex_to_core: bool,
    pub scales_with_hp: bool,
    pub scales_with_heal: bool,
    pub slot0_combo_cd_reduce_ms: u64,
    pub ult_enhanced_stance_ms: u32,
    pub ult_stance_has_auto_finisher: bool,
    pub ult_final_strike_window_ms: u32,
    pub damage_pool_elem_fn: Option<fn(Elem) -> Elem>,
}

impl KitBuildProfile {
    #[inline]
    pub fn damage_pool_elem(self, slot0_elem: Elem) -> Option<Elem> {
        self.damage_pool_elem_fn.map(|f| f(slot0_elem))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AuraSourceView<'a> {
    pub catalog_op: &'a CatalogOperator,
    pub elite: u8,
    pub potential: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct TeamPanelAura {
    pub professions_mask: u16,
    pub ult_charge_eff_add: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct SelfPanelView<'a> {
    pub catalog_op: &'a CatalogOperator,
    pub elite: u8,
    pub potential: u8,
    pub wisd_val: i32,
    pub will_val: i32,
}

#[derive(Clone, Debug, Default)]
pub struct PanelAccum {
    pub immunity: [f64; 2],
    pub damage_taken_pct: [f64; 5],
    pub defense: f64,
    pub permanent_atk_pct: f64,
    pub broken_dmg_bonus: f64,
    pub crit_rate: f64,
    pub arts_intensity: f64,
}

#[derive(Clone, Copy)]
pub struct CompileView {
    pub op: &'static CatalogOperator,
    pub elite: u8,
    pub potential: u8,
    pub skill_levels: [u8; 4],
    pub wisd: i32,
    pub will: i32,
}

impl CompileView {
    pub fn bb(&self, key: SkillSlotKey, sub_idx: usize) -> rustc_hash::FxHashMap<String, f64> {
        let lv = match key {
            SkillSlotKey::Attack => self.skill_levels[0],
            SkillSlotKey::Battle => self.skill_levels[1],
            SkillSlotKey::Combo => self.skill_levels[2],
            SkillSlotKey::Ultimate => self.skill_levels[3],
        };
        self.op.skill_bb(key, sub_idx, lv, self.potential)
    }

    pub fn standard_attack_chain(&self, elem: Elem) -> AttackChainSpec {
        standard_attack_chain(self.op, self.skill_levels[0], elem)
    }

    pub fn talent_val(&self, group_idx: usize, key: &str, default: f64) -> f64 {
        self.op
            .talent_bb(group_idx, self.elite)
            .and_then(|t| t.get(key))
            .copied()
            .unwrap_or(default)
    }

    pub fn modified_talent(&self, group: usize, slot: SkillSlotKey, key: &str) -> f64 {
        let Some(&base) = self
            .op
            .talent_bb(group, self.elite)
            .and_then(|bb| bb.get(key))
        else {
            return 0.0;
        };
        self.op
            .potentials
            .iter()
            .filter(|p| p.level <= self.potential)
            .flat_map(|p| &p.bb_mods)
            .filter(|m| m.slot == slot && m.key == key)
            .fold(base, |value, m| m.op.apply(value, m.value))
    }

    pub fn combo_base_cd_ms(&self) -> u64 {
        let base = self.op.skill_cd(SkillSlotKey::Combo, self.skill_levels[2]);
        let mut delta = 0.0;
        for p in &self.op.potentials {
            if p.level <= self.potential
                && let Some(d) = p.combo_cd_delta
            {
                delta += d;
            }
        }
        ((base + delta).max(1.5) * 1000.0).round() as u64
    }

    pub fn ult_cd_ms(&self) -> u64 {
        let base = self.op.skills.ultimate.cd.max(5.0);
        (base * 1000.0).round() as u64
    }
}

#[derive(Default)]
pub struct IncomingModifiers {
    pub immunity: f64,
    pub full_hp_guard: Option<(f64, u64)>,
    pub healing_received: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct StartView {
    pub hot_start: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TeamStaticView {
    pub slot0_elem: Elem,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackStageSpec {
    pub duration_combat_ms: u32,
    pub hit_offset_combat_ms: u32,
    pub elem: Elem,
    pub mult: f64,
    pub poise: f64,
    pub sp_gain_milli: i64,
    pub is_final_strike: bool,
    pub extra_dmg_bonus: f64,
    pub hit_segments: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackChainSpec {
    pub stages: [AttackStageSpec; 6],
    pub stage_count: u8,
    pub is_enhanced_form: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ComboPromptSummary {
    pub consumed_stacks: u8,
    pub remain_combat_ms: u64,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct StateTags: u64 {
        const LOCK_SWITCH = 1 << 0;
        const LOCK_GROUND_MOVE = 1 << 1;
        const LOCK_PLUNGE = 1 << 2;
        const GUARDING = 1 << 3;
        const ENHANCED_BASIC = 1 << 4;
        const CHANNELING = 1 << 5;
        const AERIAL_VOLLEY = 1 << 6;
        const PRESERVE_CHAIN = 1 << 7;
        const ALLOW_OFF_FIELD = 1 << 8;
        const CONTINUE_SWING = 1 << 9;
        const GROUND_FOOTWORK = 1 << 10;
        const TAKES_CONTROL = 1 << 11;
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ScenarioRequirements: u8 {
        const ENEMY_ATTACKS = 1 << 0;
        const ALLOW_TARGET_KILL = 1 << 1;
        const TARGET_BELOW_HALF = 1 << 2;
        const MULTI_TARGET = 1 << 3;
        const DEFENSIVE_OR_HEALER = 1 << 4;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnlockEvent {
    TimeMs(u32),
    SpMilli(i32),
    FinalStrikes(u8),
    InflightDrain,
    EnemyTelegraph,
    EnemyAttack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockDisposition {
    Ready,
    Waitable(UnlockEvent),
    External,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveBlock {
    InsufficientSp {
        required_milli: i64,
    },
    InsufficientEnergy {
        required_milli: i64,
        deficit_milli: i64,
    },
    SkillCooldown {
        skill: SkillSlotKey,
        remain_combat_ms: u64,
    },
    StanceSwitchCooldown {
        remain_combat_ms: u64,
    },
    MissingComboPrompt {
        unlock_by_final_strikes: u8,
        trigger: ComboTriggerKind,
    },
    NeedsFinalStrikes {
        remaining: u8,
        skill: SkillSlotKey,
    },
    NeedsTargetState {
        state: TargetStateReq,
        min_stacks: Option<u8>,
    },
    NeedsField {
        key: &'static str,
    },
    NeedsDamagePool,
    AlreadyInStance {
        key: &'static str,
    },
    NeedsPriorState {
        key: &'static str,
    },
    DummyUnsupportedTrigger {
        trigger: DummyTriggerKind,
    },
    ActorBusy {
        remain_combat_ms: u64,
    },
    RequiresOnFieldController,
}

impl MoveBlock {
    pub fn disposition(&self) -> BlockDisposition {
        use BlockDisposition::{External, Waitable};
        use UnlockEvent::*;
        match *self {
            Self::InsufficientSp { required_milli } => Waitable(SpMilli(
                i32::try_from(required_milli).expect("valid SP cost"),
            )),
            Self::SkillCooldown {
                remain_combat_ms, ..
            }
            | Self::StanceSwitchCooldown { remain_combat_ms }
            | Self::ActorBusy { remain_combat_ms } => {
                Waitable(TimeMs(u32::try_from(remain_combat_ms).unwrap_or(u32::MAX)))
            }
            Self::NeedsFinalStrikes { remaining, .. }
            | Self::MissingComboPrompt {
                unlock_by_final_strikes: remaining @ 1..,
                ..
            } => Waitable(FinalStrikes(remaining)),
            Self::MissingComboPrompt {
                trigger: ComboTriggerKind::ReactiveEnemyCharge,
                ..
            } => Waitable(EnemyTelegraph),
            Self::MissingComboPrompt {
                trigger:
                    ComboTriggerKind::ReactiveAllyHit
                    | ComboTriggerKind::ReactiveEnemyAttack
                    | ComboTriggerKind::ReactiveAllyLowHp,
                ..
            } => Waitable(EnemyAttack),
            Self::InsufficientEnergy { .. } | Self::NeedsDamagePool => Waitable(InflightDrain),
            Self::MissingComboPrompt { .. }
            | Self::NeedsTargetState { .. }
            | Self::NeedsField { .. }
            | Self::AlreadyInStance { .. }
            | Self::NeedsPriorState { .. }
            | Self::DummyUnsupportedTrigger { .. }
            | Self::RequiresOnFieldController => External,
        }
    }

    #[inline]
    pub const fn is_prerequisite(self) -> bool {
        matches!(self, Self::NeedsDamagePool | Self::NeedsPriorState { .. })
    }

    pub fn to_reason(self) -> MoveBlockReason {
        match self {
            Self::InsufficientSp { required_milli } => MoveBlockReason::InsufficientSp {
                required: (required_milli as f64) / 1000.0,
            },
            Self::InsufficientEnergy {
                required_milli,
                deficit_milli,
            } => MoveBlockReason::InsufficientEnergy {
                required: (required_milli as f64) / 1000.0,
                deficit: ((deficit_milli as f64 / 1000.0 * 10.0).ceil() / 10.0).max(0.1),
            },
            Self::SkillCooldown {
                skill,
                remain_combat_ms,
            } => MoveBlockReason::SkillOnCooldown {
                skill,
                remain_ms: remain_combat_ms.min(u32::MAX as u64) as u32,
            },
            Self::StanceSwitchCooldown { remain_combat_ms } => {
                MoveBlockReason::StanceSwitchCooldown {
                    remain_ms: remain_combat_ms.min(u32::MAX as u64) as u32,
                }
            }
            Self::MissingComboPrompt { trigger, .. } => {
                MoveBlockReason::MissingComboPrompt { trigger }
            }
            Self::NeedsFinalStrikes { remaining, skill } => {
                MoveBlockReason::NeedsFinalStrikes { remaining, skill }
            }
            Self::NeedsTargetState { state, min_stacks } => {
                MoveBlockReason::NeedsTargetState { state, min_stacks }
            }
            Self::NeedsField { key } => MoveBlockReason::NeedsField {
                key: key.to_string(),
            },
            Self::NeedsDamagePool => MoveBlockReason::NeedsDamagePool,
            Self::AlreadyInStance { key } => MoveBlockReason::AlreadyInStance {
                key: key.to_string(),
            },
            Self::NeedsPriorState { key } => MoveBlockReason::NeedsPriorState {
                key: key.to_string(),
            },
            Self::DummyUnsupportedTrigger { trigger } => {
                MoveBlockReason::DummyUnsupportedTrigger { trigger }
            }
            Self::ActorBusy { remain_combat_ms } => MoveBlockReason::ActorBusy {
                remain_ms: remain_combat_ms.min(u32::MAX as u64) as u32,
            },
            Self::RequiresOnFieldController => MoveBlockReason::RequiresOnFieldController,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TargetAuraView {
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub burning: bool,
    pub corrupt: bool,
}

#[derive(Clone, Copy)]
pub struct WorldView<'a> {
    pub my_slot: u8,
    pub controller_slot: u8,
    pub slot0_elem: Elem,
    pub combat_ms: u64,
    pub sp_milli: i64,
    pub my_energy_milli: i64,
    pub my_ult_cost_milli: i64,
    pub my_combo_cd_remain_ms: u64,
    pub my_ult_cd_remain_ms: u64,
    pub my_actor_busy_remain_ms: u64,
    pub runtime_str: i32,
    pub runtime_agi: i32,
    pub defense: i32,
    pub max_hp: i32,
    pub shielded: bool,
    pub controller_hp_ratio: f64,
    #[allow(dead_code)] // Endfield 2.0 primitive
    pub hp_ratios: [f64; 4],
    pub target_charging: bool,
    pub target_vuln_elem_mask: u8,
    pub target_airborne: bool,
    pub runtime_wisd: i32,
    pub runtime_will: i32,
    pub runtime_crit_rate: f64,
    pub runtime_arts_intensity: f64,
    pub target_count: u8,
    pub conditions: crate::api::TargetConditions,
    pub link_stacks: u8,
    pub cast_link_stacks: u8,
    pub target_inflict_elem: Option<Elem>,
    pub target_inflict_stacks: u8,
    pub conduct_remaining_ms: u64,
    pub target_break_stacks: u8,
    pub target_staggered: bool,
    pub target_burning: bool,
    pub target_conduct_level: u8,
    pub target_frozen: bool,
    pub target_corrupt: bool,
    pub secondary_auras: [TargetAuraView; 3],
    pub target_fracture: bool,
    pub target_slowed: bool,
    pub target_attachments: &'a [TargetAttachment],
    pub active_field_keys: [&'static str; 4],
    pub target_damage_pool_remain_ms: u64,
    pub active_combo_prompt: Option<ComboPromptSummary>,
}

impl WorldView<'static> {
    /// Construct an idealized static probe `WorldView` for metadata / move-contract inspection.
    #[inline]
    pub fn probe(
        my_slot: u8,
        controller_slot: u8,
        slot0_elem: Elem,
        report: &OperatorPanelReport,
        ult_cost_milli: i64,
        arts_intensity_f64: f64,
    ) -> Self {
        Self {
            my_slot,
            controller_slot,
            slot0_elem,
            combat_ms: 0,
            sp_milli: 200_000,
            my_energy_milli: ult_cost_milli,
            my_ult_cost_milli: ult_cost_milli,
            my_combo_cd_remain_ms: 0,
            my_ult_cd_remain_ms: 0,
            my_actor_busy_remain_ms: 0,
            runtime_str: report.str_val,
            runtime_agi: report.agi_val,
            defense: report.def,
            max_hp: report.hp,
            shielded: false,
            controller_hp_ratio: 1.0,
            hp_ratios: [1.0; 4],
            target_charging: false,
            target_vuln_elem_mask: 0,
            target_airborne: false,
            runtime_wisd: report.wisd_val,
            runtime_will: report.will_val,
            runtime_crit_rate: report.crit_rate,
            runtime_arts_intensity: arts_intensity_f64,
            target_count: 1,
            conditions: Default::default(),
            link_stacks: 0,
            cast_link_stacks: 0,
            target_inflict_elem: None,
            target_inflict_stacks: 0,
            conduct_remaining_ms: 0,
            target_break_stacks: 0,
            target_staggered: false,
            target_burning: false,
            target_conduct_level: 0,
            target_frozen: false,
            target_corrupt: false,
            secondary_auras: [TargetAuraView::default(); 3],
            target_fracture: false,
            target_slowed: false,
            target_attachments: &[],
            active_field_keys: [""; 4],
            target_damage_pool_remain_ms: 0,
            active_combo_prompt: None,
        }
    }
}

impl<'a> WorldView<'a> {
    #[inline]
    pub const fn target_has_vuln(&self, elem: Elem) -> bool {
        self.target_vuln_elem_mask & (1 << elem.idx()) != 0
    }

    #[inline]
    pub const fn is_controlled(&self) -> bool {
        self.my_slot == self.controller_slot
    }

    #[inline]
    pub const fn extra_target_count(&self) -> u8 {
        self.target_count.saturating_sub(1)
    }

    #[inline]
    pub fn secondaries(&self) -> &[TargetAuraView] {
        let n = usize::from(self.extra_target_count()).min(3);
        &self.secondary_auras[..n]
    }

    /// Total arts infliction stacks matching `elem` across primary and secondary targets.
    #[inline]
    pub fn total_inflict_stacks_matching(&self, elem: Elem) -> u8 {
        let mut total = match self.target_inflict_elem {
            Some(e) if e as u8 == elem as u8 => self.target_inflict_stacks,
            _ => 0,
        };
        for sec in self.secondaries() {
            if sec.inflict_elem.is_some_and(|e| e as u8 == elem as u8) {
                total = total.saturating_add(sec.inflict_stacks);
            }
        }
        total
    }

    /// Maximum arts infliction stacks matching `elem` on any single primary or secondary target.
    #[inline]
    pub fn max_target_inflict_stacks(&self, elem: Elem) -> u8 {
        let mut best = match self.target_inflict_elem {
            Some(e) if e as u8 == elem as u8 => self.target_inflict_stacks,
            _ => 0,
        };
        for sec in self.secondaries() {
            if sec.inflict_elem.is_some_and(|e| e as u8 == elem as u8) {
                best = best.max(sec.inflict_stacks);
            }
        }
        best
    }

    #[inline]
    pub fn any_target_inflict_at_least(&self, elem: Elem, min_stacks: u8) -> bool {
        self.max_target_inflict_stacks(elem) >= min_stacks
    }

    #[inline]
    pub fn has_target_attachment(&self, key: &str) -> bool {
        self.target_attachments.iter().any(|a| a.key == key)
    }

    #[inline]
    pub fn has_field(&self, key: &str) -> bool {
        !key.is_empty() && self.active_field_keys.contains(&key)
    }

    #[inline]
    pub const fn ult_block(&self) -> Option<MoveBlock> {
        if self.my_ult_cd_remain_ms > 0 {
            Some(MoveBlock::SkillCooldown {
                skill: SkillSlotKey::Ultimate,
                remain_combat_ms: self.my_ult_cd_remain_ms,
            })
        } else if self.my_energy_milli < self.my_ult_cost_milli {
            Some(MoveBlock::InsufficientEnergy {
                required_milli: self.my_ult_cost_milli,
                deficit_milli: self.my_ult_cost_milli - self.my_energy_milli,
            })
        } else {
            None
        }
    }

    #[inline]
    pub const fn sp_block(&self, cost_milli: i64) -> Option<MoveBlock> {
        if self.sp_milli < cost_milli {
            Some(MoveBlock::InsufficientSp {
                required_milli: cost_milli,
            })
        } else {
            None
        }
    }

    #[inline]
    pub const fn combo_cd_block(&self) -> Option<MoveBlock> {
        if self.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::SkillCooldown {
                skill: SkillSlotKey::Combo,
                remain_combat_ms: self.my_combo_cd_remain_ms,
            })
        } else {
            None
        }
    }

    #[inline]
    pub const fn combo_prompt_block(
        &self,
        trigger: ComboTriggerKind,
        unlock_by_final_strikes: u8,
    ) -> Option<MoveBlock> {
        if self.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::SkillCooldown {
                skill: SkillSlotKey::Combo,
                remain_combat_ms: self.my_combo_cd_remain_ms,
            })
        } else if self.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes,
                trigger,
            })
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DerivedPolicyFormMeta {
    pub key: &'static str,
    pub starts_chain: bool,
}

impl DerivedPolicyFormMeta {
    pub const fn start(key: &'static str) -> Self {
        Self {
            key,
            starts_chain: true,
        }
    }

    pub const fn continuation(key: &'static str) -> Self {
        Self {
            key,
            starts_chain: false,
        }
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct FinalStrikeCapability: u8 {
        const DEALS_POISE = 1 << 0;
        const CONSUMES_FIRE_INFLICTION = 1 << 1;
        const APPLIES_CRYST_INFLICTION = 1 << 2;
    }
}

impl FinalStrikeCapability {
    pub fn can_satisfy_combo_trigger(
        self,
        trigger: ComboTriggerKind,
        view: &WorldView<'_>,
    ) -> bool {
        match trigger {
            ComboTriggerKind::FinalStrike => true,
            ComboTriggerKind::FinalStrikeCleanTarget => {
                view.target_inflict_stacks == 0
                    && view.target_break_stacks == 0
                    && !view.target_burning
                    && view.target_conduct_level == 0
                    && !view.target_frozen
                    && !view.target_corrupt
                    && !view.target_fracture
            }
            ComboTriggerKind::FinalStrikeFrozenTarget => view.target_frozen,
            ComboTriggerKind::FinalStrikePulseInflict => {
                view.target_inflict_elem == Some(Elem::Pulse) && view.target_inflict_stacks > 0
            }
            ComboTriggerKind::FinalStrikePulseInflictOrConduct => {
                (view.target_inflict_elem == Some(Elem::Pulse) && view.target_inflict_stacks > 0)
                    || view.target_conduct_level > 0
            }
            ComboTriggerKind::FinalStrikePhysVulnOrFracture => {
                view.target_fracture || view.target_has_vuln(Elem::Physical)
            }
            ComboTriggerKind::FireInflictConsumed
            | ComboTriggerKind::CrystOrFireInflictConsumed => {
                self.contains(Self::CONSUMES_FIRE_INFLICTION)
                    && view.total_inflict_stacks_matching(Elem::Fire) > 0
            }
            ComboTriggerKind::ArtsInflictOrAnomalyOrCrystalConsumed => {
                (self.contains(Self::CONSUMES_FIRE_INFLICTION)
                    && view.total_inflict_stacks_matching(Elem::Fire) > 0)
                    || (self.contains(Self::APPLIES_CRYST_INFLICTION)
                        && view.target_inflict_elem.is_some_and(|e| e != Elem::Cryst)
                        && view.target_inflict_stacks > 0)
            }
            ComboTriggerKind::ArtsInflictApplied
            | ComboTriggerKind::ArtsInflictOnFocus
            | ComboTriggerKind::ArtsInflictOrBreakOnFocus
            | ComboTriggerKind::CrystInflictOrSpellBurst => {
                self.contains(Self::APPLIES_CRYST_INFLICTION)
            }
            ComboTriggerKind::TargetCrystOrNaturalTwoStacks
            | ComboTriggerKind::NaturalOrTwoArtsInflict => {
                self.contains(Self::APPLIES_CRYST_INFLICTION)
                    && view.target_inflict_elem == Some(Elem::Cryst)
                    && view.target_inflict_stacks >= 1
            }
            ComboTriggerKind::TargetCrystThreeStacks => {
                self.contains(Self::APPLIES_CRYST_INFLICTION)
                    && view.target_inflict_elem == Some(Elem::Cryst)
                    && view.target_inflict_stacks >= 2
            }
            ComboTriggerKind::ArtsAnomalyApplied | ComboTriggerKind::TargetFrozen => {
                self.contains(Self::APPLIES_CRYST_INFLICTION)
                    && view.target_inflict_elem.is_some_and(|e| e != Elem::Cryst)
                    && view.target_inflict_stacks > 0
            }
            ComboTriggerKind::TargetStaggered => self.contains(Self::DEALS_POISE),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StanceMetadata {
    pub stance_key: &'static str,
    pub duration_combat_ms: u32,
    pub takes_forced_control: bool,
    pub has_auto_finisher: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct PaletteExtraMove {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub variant_key: &'static str,
    pub cue_hint_key: &'static str,
}
