use serde::{Deserialize, Serialize};

use super::{
    DerivedPolicyEntry, DerivedPolicyMeta, ElemResMap, GearScope, OperatorPanelReport,
    ProgramComparisonReport, RoleIntent, ScenarioMode, SlotRoleReport, TierSolutionReport,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct TargetInput {
    pub enemy_id: String,
    pub level: u8,
    pub def: f64,
    pub poise: f64,
    pub res: ElemResMap,
    pub target_count: u8,
}

impl Default for TargetInput {
    fn default() -> Self {
        Self {
            enemy_id: String::new(),
            level: 0,
            def: 0.0,
            poise: 0.0,
            res: ElemResMap::default(),
            target_count: 1,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotLoadoutInput {
    #[serde(default)]
    pub operator_id: String,
    #[serde(default)]
    pub operator_name: String,
    pub level: u8,
    pub elite: u8,
    pub potential: u8,
    pub skill_levels: [u8; 4],
    pub weapon_id: String,
    pub weapon_level: u8,
    pub weapon_ranks: [u8; 3],
    pub equip_ids: [String; 4],
    pub equip_forge: u8,
    #[serde(default)]
    pub role_intent: RoleIntent,
    #[serde(default)]
    pub weapon_locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub locked_suit_id: Option<String>,
    #[serde(default)]
    pub equip_locked: [bool; 4],
    #[serde(default)]
    pub extra_atk_pct: f64,
    #[serde(default)]
    pub extra_elem_dmg: f64,
    #[serde(default)]
    pub extra_crit_rate: f64,
    #[serde(default)]
    pub extra_crit_dmg: f64,
    #[serde(default)]
    pub extra_ult_charge: f64,
    #[serde(default)]
    pub extra_arts_intensity: f64,
}

impl SlotLoadoutInput {
    #[inline]
    pub fn operator_key(&self) -> &str {
        let id = self.operator_id.trim();
        if !id.is_empty() {
            id
        } else {
            self.operator_name.trim()
        }
    }

    #[inline]
    pub fn is_empty_slot(&self) -> bool {
        self.operator_key().is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ComputePanelsRequest {
    pub squad: Vec<SlotLoadoutInput>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PaletteMoveSpecReport {
    pub action: InstructionActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub form_id: Option<String>,
    pub label: String,
    #[serde(default)]
    pub needs_main_control: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorPaletteReport {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub moves: Vec<PaletteMoveSpecReport>,
    pub has_damage_pool: bool,
    pub has_plunge_field: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ComputePanelsResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub error: Option<String>,
    pub panels: Vec<Option<OperatorPanelReport>>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub resolved_roles: Vec<SlotRoleReport>,
    #[serde(default)]
    pub palette_by_slot: Vec<OperatorPaletteReport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum InstructionActionKind {
    #[default]
    Battle,
    Combo,
    Ultimate,
    UltimateP2,
    Plunge,
    Pickup,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HoldKind {
    #[default]
    MaxStacks,
    PoolSettle,
    CustomDuration,
    EndTakeover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CueConditionKind {
    #[default]
    OnReady,
    AfterFinalStrike,
    AtInflictStacks,
    AtBreakStacks,
    InsideField,
    AfterP2Open,
    Immediate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Opener,
    #[default]
    ChargeLoop,
    ChargeTail,
    BurstPayoff,
}

impl SectionKind {
    pub const fn zh_label(self) -> &'static str {
        match self {
            SectionKind::Opener => "起手铺垫",
            SectionKind::ChargeLoop => "充能循环",
            SectionKind::ChargeTail => "末轮微调",
            SectionKind::BurstPayoff => "爆发收尾",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProgramInstruction {
    pub slot: u8,
    #[serde(default)]
    pub operator_id: String,
    #[serde(default)]
    pub operator_name: String,
    pub action: InstructionActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub form_id: Option<String>,
    #[serde(default)]
    pub cue: CueConditionKind,
    #[serde(default)]
    pub cue_value: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub hold_kind: Option<HoldKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub hold_ms: Option<u32>,
    #[serde(default)]
    pub section: SectionKind,
    #[serde(default)]
    pub loop_round: u8,
}

impl ProgramInstruction {
    #[inline]
    pub fn matches_operator(&self, op_id: &str, op_name: &str) -> bool {
        let id = self.operator_id.trim();
        if !id.is_empty() {
            if id == op_id {
                return true;
            }
            if let Some(resolved) = crate::combat::operators::OperatorId::from_id_or_alias(id) {
                return resolved.as_char_id() == op_id;
            }
            return false;
        }
        let nm = self.operator_name.trim();
        if !nm.is_empty() {
            if nm == op_name || nm == op_id {
                return true;
            }
            if let Some(resolved) = crate::combat::operators::OperatorId::from_id_or_alias(nm) {
                return resolved.as_char_id() == op_id;
            }
        }
        false
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatSolveRequest {
    pub squad: Vec<SlotLoadoutInput>,
    pub target: TargetInput,
    pub scenario: ScenarioMode,
    #[serde(default)]
    pub timed_seconds: f64,
    pub gear_scope: GearScope,
    #[serde(default)]
    pub pinned_main_control: Option<String>,
    #[serde(default)]
    pub derived_policies: Vec<DerivedPolicyEntry>,
    /// If present, optimizes unlocked gear specifically for this pinned manual program!
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pinned_program: Option<Vec<ProgramInstruction>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatSolveResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub error: Option<String>,
    pub tiers: Vec<TierSolutionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pinned_solution: Option<TierSolutionReport>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub sims_evaluated: u32,
    pub search_complete: bool,
}

impl CombatSolveResponse {
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            tiers: Vec::new(),
            pinned_solution: None,
            derived_policies: Vec::new(),
            sims_evaluated: 0,
            search_complete: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatReplayRequest {
    pub squad: Vec<SlotLoadoutInput>,
    pub target: TargetInput,
    pub scenario: ScenarioMode,
    #[serde(default)]
    pub timed_seconds: f64,
    #[serde(default)]
    pub main_control_operator_id: String,
    #[serde(default)]
    pub main_control_operator: String,
    pub program: Vec<ProgramInstruction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub benchmark_program: Option<Vec<ProgramInstruction>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatReplayResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub report: Option<TierSolutionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub comparison: Option<ProgramComparisonReport>,
}

impl CombatReplayResponse {
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            report: None,
            comparison: None,
        }
    }
}
