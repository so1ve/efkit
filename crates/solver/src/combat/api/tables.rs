use serde::{Deserialize, Serialize};

use super::{ProgramInstruction, ScenarioMode, SlotLoadoutInput, TargetInput};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatTablesRequest {
    pub squad: Vec<SlotLoadoutInput>,
    pub target: TargetInput,
    pub scenario: ScenarioMode,
    #[serde(default)]
    pub timed_seconds: f64,
    #[serde(default)]
    pub main_control_operator_id: String,
    #[serde(default)]
    pub main_control_operator: String,
    pub focus_slot: u8,
    pub program: Vec<ProgramInstruction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChargeGearTierRowReport {
    pub tier_label: String,
    pub suit_name: String,
    pub equip_ids: [String; 4],
    pub equip_names: [String; 4],
    pub charge_pieces: u8,
    pub ult_charge_eff: f64,
    pub panel_atk: f64,
    pub personal_damage: f64,
    pub team_elapsed_dps: f64,
    pub rel_personal_pct: f64,
    pub rel_team_pct: f64,
    pub meets_requirement: bool,
    pub is_current: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WeaponPotentialTierReport {
    pub potential: u8,
    pub weapon_ranks: [u8; 3],
    pub panel_atk: f64,
    pub ult_charge_eff: f64,
    pub personal_damage: f64,
    pub team_elapsed_dps: f64,
    pub rel_personal_pct: f64,
    pub rel_team_pct: f64,
    pub meets_charge: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WeaponTableRowReport {
    pub weapon_id: String,
    pub weapon_name: String,
    pub rarity: u8,
    pub skill_summary: String,
    pub default_potential: u8,
    pub is_signature: bool,
    pub is_recommended: bool,
    pub is_current_weapon: bool,
    pub tiers: Vec<WeaponPotentialTierReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SuitTableRowReport {
    pub suit_id: String,
    pub suit_name: String,
    pub equip_ids: [String; 4],
    pub equip_summary: String,
    pub panel_atk: f64,
    pub ult_charge_eff: f64,
    pub personal_damage: f64,
    pub team_elapsed_dps: f64,
    pub rel_personal_pct: f64,
    pub rel_team_pct: f64,
    pub meets_charge: bool,
    pub is_current: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PotentialLadderRowReport {
    pub label: String,
    pub potential: u8,
    pub refine: u8,
    pub note: String,
    pub effective_ult_cost: f64,
    pub panel_atk: f64,
    pub personal_damage: f64,
    pub team_elapsed_dps: f64,
    pub rel_from_p0r1_personal_pct: f64,
    pub rel_from_p0r1_team_pct: f64,
    pub step_gain_pct: f64,
    pub is_current: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatTablesResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub error: Option<String>,
    pub focus_operator_id: String,
    pub focus_operator: String,
    pub required_charge_eff: f64,
    pub charge_rows: Vec<ChargeGearTierRowReport>,
    pub weapon_rows: Vec<WeaponTableRowReport>,
    pub suit_rows: Vec<SuitTableRowReport>,
    pub potential_rows: Vec<PotentialLadderRowReport>,
}

impl CombatTablesResponse {
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            focus_operator_id: String::new(),
            focus_operator: String::new(),
            required_charge_eff: 1.0,
            charge_rows: Vec::new(),
            weapon_rows: Vec::new(),
            suit_rows: Vec::new(),
            potential_rows: Vec::new(),
        }
    }
}
