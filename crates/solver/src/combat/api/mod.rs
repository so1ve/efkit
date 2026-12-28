mod hud;
mod report;
mod request;
mod tables;

pub use self::hud::*;
pub use self::report::*;
pub use self::request::*;
pub use self::tables::*;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum Elem {
    #[default]
    Physical = 0,
    Fire = 1,
    Pulse = 2,
    Cryst = 3,
    Natural = 4,
}

impl Elem {
    pub const ALL: [Elem; 5] = [
        Elem::Physical,
        Elem::Fire,
        Elem::Pulse,
        Elem::Cryst,
        Elem::Natural,
    ];

    #[inline]
    pub const fn idx(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn is_spell(self) -> bool {
        !matches!(self, Elem::Physical)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ElemFilter {
    Exact(Elem),
    Pair(Elem, Elem),
    AllSpell,
    All,
}

impl ElemFilter {
    #[inline]
    pub const fn matches(self, elem: Elem) -> bool {
        match self {
            ElemFilter::Pair(a, b) => a as u8 == elem as u8 || b as u8 == elem as u8,
            ElemFilter::Exact(e) => e as u8 == elem as u8,
            ElemFilter::AllSpell => elem.is_spell(),
            ElemFilter::All => true,
        }
    }

    pub const fn matches_any_spell(self) -> bool {
        match self {
            Self::Exact(e) => e.is_spell(),
            Self::Pair(a, b) => a.is_spell() || b.is_spell(),
            Self::AllSpell | Self::All => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum AttrKey {
    #[default]
    Str = 0,
    Agi = 1,
    Wisd = 2,
    Will = 3,
}

impl AttrKey {
    #[inline]
    pub const fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SkillSlotKey {
    Attack,
    Battle,
    Combo,
    Ultimate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RoleIntent {
    #[default]
    Auto,
    PrimaryCore,
    SubCore,
    PureSupport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ResolvedRole {
    #[default]
    PrimaryCore,
    SubCore,
    PureSupport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RoleBadgeKey {
    JetSubCore,
    ArcaneWisd,
    ArcaneWill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum GearScope {
    #[default]
    KeepWeapons,
    WeaponsAndEquips,
    LockedOnly,
}

/// Default combat-time window (seconds) for `ScenarioMode::HotBurst` when callers omit
/// or pass `0.0` for `timed_seconds`.
pub const DEFAULT_HOT_BURST_SECONDS: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ScenarioMode {
    #[default]
    Sustained,
    HotBurst,
    Timed,
}

impl ScenarioMode {
    #[inline]
    pub fn horizon_ms(self, timed_seconds: f64) -> Option<u64> {
        match self {
            Self::Timed => Some((timed_seconds.max(3.0) * 1000.0).round() as u64),
            Self::HotBurst => {
                let sec = if timed_seconds > 0.0 {
                    timed_seconds
                } else {
                    DEFAULT_HOT_BURST_SECONDS
                };
                Some((sec.max(3.0) * 1000.0).round() as u64)
            }
            Self::Sustained => None,
        }
    }

    #[inline]
    pub fn primary_metric(self, total_damage: f64, elapsed_ms: u64) -> f64 {
        match self {
            Self::Timed | Self::HotBurst => total_damage,
            Self::Sustained => {
                let sec = (elapsed_ms.max(500) as f64) / 1000.0;
                total_damage / sec
            }
        }
    }

    #[inline]
    pub fn report_primary_metric(self, report: &TierSolutionReport) -> f64 {
        self.primary_metric(report.total_damage, report.elapsed_ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TierKey {
    Easy,
    #[default]
    Standard,
    Limit,
}

impl TierKey {
    pub const fn charge_cushion(self) -> f64 {
        match self {
            Self::Easy => 0.09,
            Self::Standard => 0.04,
            Self::Limit => 0.0,
        }
    }

    pub const fn safety_margin_ms(self) -> u64 {
        match self {
            TierKey::Easy => 1000,
            TierKey::Standard => 400,
            TierKey::Limit => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DerivedMovePolicyMode {
    #[default]
    Auto,
    Prefer,
    OncePerRound,
    Forbid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DerivedPolicyMeta {
    pub key: String,
    pub operator_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DerivedPolicyEntry {
    pub key: String,
    pub mode: DerivedMovePolicyMode,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "PascalCase")]
pub struct ElemResMap {
    #[serde(default)]
    pub physical: f64,
    #[serde(default)]
    pub fire: f64,
    #[serde(default)]
    pub pulse: f64,
    #[serde(default)]
    pub cryst: f64,
    #[serde(default)]
    pub natural: f64,
}

impl ElemResMap {
    pub fn to_array(&self) -> [f64; 5] {
        [
            self.physical,
            self.fire,
            self.pulse,
            self.cryst,
            self.natural,
        ]
    }

    pub fn from_array(arr: [f64; 5]) -> Self {
        Self {
            physical: arr[0],
            fire: arr[1],
            pulse: arr[2],
            cryst: arr[3],
            natural: arr[4],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StanceId {
    #[default]
    Default,
    WisdDominant,
    WillDominant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum BuffScope {
    #[default]
    #[serde(rename = "self")]
    SelfOnly,
    #[serde(rename = "team")]
    Team,
    #[serde(rename = "enemy")]
    Enemy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum BuffTarget {
    Slot(u8),
    SelfOnly,
    AllAllies,
    OtherAllies,
    Enemy,
}

impl BuffTarget {
    #[inline]
    pub const fn scope(self) -> BuffScope {
        match self {
            Self::Slot(_) | Self::SelfOnly => BuffScope::SelfOnly,
            Self::AllAllies | Self::OtherAllies => BuffScope::Team,
            Self::Enemy => BuffScope::Enemy,
        }
    }

    #[inline]
    pub const fn applies_to_slot(self, owner_slot: u8, slot: u8) -> bool {
        match self {
            Self::Slot(recipient) => recipient == slot,
            Self::SelfOnly => owner_slot == slot,
            Self::AllAllies | Self::Enemy => true,
            Self::OtherAllies => owner_slot != slot,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum BuffCategory {
    #[default]
    Buff,
    Vuln,
    Amp,
    Shred,
    Pool,
    Field,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum BuffStatKind {
    #[default]
    AtkPct,
    DmgBonus,
    Amp,
    DmgReduction,
    DefensePct,
    HealOutput,
    Vuln,
    ResShred,
    CritRate,
    CritDmg,
    ArtsIntensity,
    AllAttrPct,
    ConductOmni,
    CrushScale,
    DamagePool,
    Field,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CombatErrorCode {
    InvalidInput,
    EmptySquad,
    UnknownOperator,
    EmptyFocusSlot,
    NoFeasibleSolution,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatError {
    pub code: CombatErrorCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub operator_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub detail: Option<String>,
}

impl CombatError {
    pub fn simple(code: CombatErrorCode) -> Self {
        Self {
            code,
            operator_id: None,
            detail: None,
        }
    }

    pub fn invalid_input(detail: impl Into<String>) -> Self {
        Self {
            code: CombatErrorCode::InvalidInput,
            operator_id: None,
            detail: Some(detail.into()),
        }
    }

    pub fn unknown_operator(operator_id: impl Into<String>) -> Self {
        Self {
            code: CombatErrorCode::UnknownOperator,
            operator_id: Some(operator_id.into()),
            detail: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ComboTriggerKind {
    FinalStrike,
    FinalStrikeCleanTarget,
    FinalStrikeFrozenTarget,
    FinalStrikePulseInflict,
    FinalStrikePulseInflictOrConduct,
    FinalStrikePhysVulnOrFracture,
    FinalStrikeDepleteCrystal,
    FinalStrikeThunderBody,
    AllyComboHit,
    TargetStaggered,
    TargetArmorBreak,
    TargetMaxArmorBreak,
    TargetThreeArmorBreak,
    ArmorBreakConsumed,
    TargetBreakAndArtsInflict,
    TargetFrozen,
    TargetBurningOrCorrupt,
    TargetControlledInZone,
    TargetCrystOrNaturalTwoStacks,
    TargetCrystThreeStacks,
    ArtsInflictApplied,
    NaturalOrTwoArtsInflict,
    ArtsInflictOrBreakOnFocus,
    ArtsInflictOnFocus,
    PhysAnomalyOnFocus,
    ArtsAnomalyApplied,
    ArtsInflictOrAnomalyOrCrystalConsumed,
    ConductAppliedOrConsumed,
    FireInflictConsumed,
    CrystOrFireInflictConsumed,
    CrystInflictOrSpellBurst,
    NaturalInflictOrSpellBurstWithWeapon,
    ArtsAnomalyOrConsumeWhileSinging,
    RevelationEightStacks,
    ReactiveEnemyCharge,
    ReactiveAllyHit,
    ReactiveEnemyAttack,
    ReactiveAllyLowHp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DummyTriggerKind {
    EnemyCharge,
    AllyHit,
    EnemyAttack,
    AllyLowHp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TargetStateReq {
    ArtsInflict,
    ArmorBreak,
    CrystInflict,
    CrystOrNaturalInflict,
    MaxStacks,
    Staggered,
    Frozen,
    BurningOrCorrupt,
    BreakAndArtsInflict,
    Controlled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MoveBlockReason {
    InsufficientSp {
        required: f64,
    },
    InsufficientEnergy {
        required: f64,
        deficit: f64,
    },
    ActorBusy {
        remain_ms: u32,
    },
    RequiresOnFieldController,
    SkillOnCooldown {
        skill: SkillSlotKey,
        remain_ms: u32,
    },
    StanceSwitchCooldown {
        remain_ms: u32,
    },
    MissingComboPrompt {
        trigger: ComboTriggerKind,
    },
    NeedsFinalStrikes {
        remaining: u8,
        skill: SkillSlotKey,
    },
    NeedsTargetState {
        state: TargetStateReq,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional))]
        min_stacks: Option<u8>,
    },
    NeedsField {
        key: String,
    },
    NeedsDamagePool,
    AlreadyInStance {
        key: String,
    },
    NeedsPriorState {
        key: String,
    },
    DummyUnsupportedTrigger {
        trigger: DummyTriggerKind,
    },
    CueWaitInflightDamage,
    CueWaitFinalStrike,
    HorizonExceeded,
    OperatorNotInSquad {
        operator_id: String,
    },
    DerivedUnavailable,
    PrerequisiteNotMet,
    WaitTimeout,
    HoldTimeout {
        hold_kind: HoldKind,
    },
}
