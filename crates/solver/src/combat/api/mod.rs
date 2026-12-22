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

    pub const fn zh_label(self) -> &'static str {
        match self {
            Elem::Physical => "物理",
            Elem::Fire => "灼热",
            Elem::Pulse => "电磁",
            Elem::Cryst => "寒冷",
            Elem::Natural => "自然",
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

impl ResolvedRole {
    pub const fn zh_label(self) -> &'static str {
        match self {
            ResolvedRole::PrimaryCore => "主C",
            ResolvedRole::SubCore => "副C",
            ResolvedRole::PureSupport => "辅助",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSource {
    #[default]
    Roster,
    Benchmark01,
    Benchmark56,
    Custom,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ScenarioMode {
    #[default]
    Sustained,
    HotBurst,
    Timed,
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
    pub const fn zh_label(self) -> &'static str {
        match self {
            TierKey::Easy => "省心循环",
            TierKey::Standard => "进阶标准",
            TierKey::Limit => "极限上限",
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
    pub operator_name: String,
    pub title: String,
    pub detail: String,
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
