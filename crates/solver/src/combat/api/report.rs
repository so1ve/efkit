use serde::{Deserialize, Serialize};

use super::{
    AttrKey, Elem, ElemResMap, InstructionActionKind, MultiLaneReport, ProgramInstruction,
    ResolvedRole, RoleIntent, SectionKind, StanceId, TierKey,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GearStatContributionReport {
    pub key: String,
    pub order: u16,
    pub label: String,
    pub is_percent: bool,
    pub equip_val: f64,
    pub suit_val: f64,
    pub weapon_val: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorPanelReport {
    pub operator_id: String,
    pub operator_name: String,
    pub element: Elem,
    pub main_attr: AttrKey,
    pub sub_attr: AttrKey,
    pub base_op_atk: i32,
    pub base_weapon_atk: i32,
    pub base_atk_total: i32,
    pub base_hp: i32,
    pub hp: i32,
    pub equip_def: i32,
    pub def: i32,
    pub base_attrs: [i32; 4],
    pub str_val: i32,
    pub agi_val: i32,
    pub wisd_val: i32,
    pub will_val: i32,
    pub main_stat_val: i32,
    pub sub_stat_val: i32,
    pub ability_atk_scalar: f64,
    pub permanent_atk_pct: f64,
    pub flat_atk: f64,
    pub panel_atk: f64,
    pub crit_rate: f64,
    pub crit_dmg: f64,
    pub ult_charge_eff: f64,
    pub effective_ult_cost: f64,
    pub potential_combo_cd_delta: f64,
    pub arts_intensity: i32,
    pub combo_cd_reduction: f64,
    pub poise_bonus: f64,
    pub broken_dmg_bonus: f64,
    pub heal_output_bonus: f64,
    pub heal_taken_bonus: f64,
    pub dmg_taken_reduction: f64,
    pub phys_res: f64,
    pub spell_res: f64,
    pub normal_attack_dmg_bonus: f64,
    pub battle_skill_dmg_bonus: f64,
    pub combo_skill_dmg_bonus: f64,
    pub ult_skill_dmg_bonus: f64,
    pub all_skill_dmg_bonus: f64,
    pub all_dmg_bonus: f64,
    pub spell_dmg_bonus: f64,
    pub elem_dmg_bonus: ElemResMap,
    pub active_suit_id: Option<String>,
    pub active_suit_name: Option<String>,
    pub active_stance: Option<String>,
    #[serde(default)]
    pub stance_id: StanceId,
    pub weapon_skill_id: String,
    #[serde(default)]
    pub slot0_cd_reduce_sec: f64,
    #[serde(default)]
    pub gear_stat_contributions: Vec<GearStatContributionReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotRoleReport {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub intent: RoleIntent,
    pub resolved: ResolvedRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub badge: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotGearChoice {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub weapon_id: String,
    pub equip_ids: [String; 4],
    pub changed_weapon: bool,
    pub changed_equips: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChargeStatusKind {
    Surplus,
    Tight,
    Deficit,
    #[default]
    NoTarget,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct SlotChargeReport {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub status: ChargeStatusKind,
    pub label: String,
    pub actual_eff: f64,
    pub required_eff: f64,
    pub margin_pct_points: f64,
    pub ult_cost: f64,
    pub ult_casts: u8,
    pub limiting_cast_label: String,
    pub base_from_battle: f64,
    pub base_from_combo: f64,
    pub base_from_sp_convert: f64,
    pub flat_energy: f64,
    pub accepts_sp_convert: bool,
}

impl Default for SlotChargeReport {
    fn default() -> Self {
        Self {
            slot: 0,
            operator_id: String::new(),
            operator_name: String::new(),
            status: ChargeStatusKind::NoTarget,
            label: String::new(),
            actual_eff: 0.0,
            required_eff: 0.0,
            margin_pct_points: 0.0,
            ult_cost: 0.0,
            ult_casts: 0,
            limiting_cast_label: String::new(),
            base_from_battle: 0.0,
            base_from_combo: 0.0,
            base_from_sp_convert: 0.0,
            flat_energy: 0.0,
            accepts_sp_convert: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DamageBreakdownReport {
    pub hit_label: String,
    pub element: Elem,
    pub is_reaction: bool,
    pub is_fixed_true_dmg: bool,
    pub panel_atk: f64,
    pub runtime_atk: f64,
    pub atk_formula_note: String,
    pub skill_multiplier: f64,
    pub level_coeff: f64,
    pub arts_intensity_mult: f64,
    pub crit_mult: f64,
    pub dmg_bonus_mult: f64,
    pub dmg_bonus_sources: Vec<String>,
    pub amp_mult: f64,
    pub amp_sources: Vec<String>,
    pub vuln_mult: f64,
    pub vuln_sources: Vec<String>,
    pub stagger_mult: f64,
    pub def_mult: f64,
    pub res_mult: f64,
    pub base_res: f64,
    pub effective_res: f64,
    pub res_sources: Vec<String>,
    pub expected_damage: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CueInstructionReport {
    /// 0-based index into `program`
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub program_index: usize,
    /// 1-based player button number (`None` for semantic hold nodes)
    pub press_number: Option<u32>,
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub action: InstructionActionKind,
    pub form_id: String,
    pub action_label: String,
    pub short_label: String,
    pub icon_kind: String,
    pub cue_badge: String,
    #[serde(default)]
    pub visual_tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub elem_hint: Option<Elem>,
    pub section: SectionKind,
    pub loop_round: u8,
    pub is_off_field: bool,
    pub is_tail_adjustment: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub press_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub release_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub press_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub release_combat_ms: u64,
    pub cinematic_ms: u32,
    pub sp_before: f64,
    pub sp_after: f64,
    pub sp_cost: f64,
    pub sp_delta_note: String,
    pub ult_pct_after: [f64; 4],
    pub direct_damage: f64,
    pub reaction_damage: f64,
    pub follow_up_damage: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub follow_up_operator: Option<String>,
    pub total_damage: f64,
    pub cumulative_damage: f64,
    pub slack_ms: u32,
    pub enemy_badges: Vec<String>,
    pub covered_buffs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub blocked_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub coverage_warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub primary_breakdown: Option<DamageBreakdownReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub reaction_breakdown: Option<DamageBreakdownReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CueSectionReport {
    pub key: String,
    pub kind: SectionKind,
    pub title: String,
    pub repeat_count: u8,
    pub has_tail_variation: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_combat_ms: u64,
    pub total_damage: f64,
    /// Program indices shown when collapsed (e.g. round 1 template for `充能循环 ×N`)
    #[cfg_attr(feature = "ts-export", ts(type = "Array<number>"))]
    pub template_program_indices: Vec<usize>,
    /// Program indices per individual round `0..repeat_count` when expanded
    #[cfg_attr(feature = "ts-export", ts(type = "Array<Array<number>>"))]
    pub round_program_indices: Vec<Vec<usize>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorContributionReport {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub element: Elem,
    pub direct_damage: f64,
    pub reaction_damage: f64,
    pub true_damage: f64,
    pub total_damage: f64,
    pub share_pct: f64,
    pub attack_chains: u32,
    pub battle_casts: u32,
    pub combo_casts: u32,
    pub ult_casts: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Warn,
    Info,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AuditIssueReport {
    pub severity: AuditSeverity,
    pub category: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub program_index: Option<usize>,
    pub press_number: Option<u32>,
    pub operator_name: Option<String>,
    pub title: String,
    pub detail: String,
    pub suggestion: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ResistanceTierEvalReport {
    pub grade: String,
    pub res_value: f64,
    pub total_damage: f64,
    pub elapsed_dps: f64,
    pub combat_dps: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SkillMasteryEntryReport {
    pub skill_index: u8,
    pub slot_key: String,
    pub slot_label: String,
    pub skill_name: String,
    /// 1 = 首专, 2 = 次专, 3 = 选专, 0 = 可缓 (supports ties where multiple skills share the same tier!)
    pub priority_tier: u8,
    pub tier_label: String,
    pub casts: u32,
    pub team_dps_gain_pct: f64,
    pub personal_gain_pct: f64,
    pub is_threshold_critical: bool,
    pub highlight_note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorMasteryPriorityReport {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    /// Non-strict priority expression allowing `=` ties, e.g. `战技 = 终结 > 连携` or `终结 > 连携`
    pub expression: String,
    pub full_m3_team_gain_pct: f64,
    pub skills: [SkillMasteryEntryReport; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TierSolutionReport {
    pub tier: TierKey,
    pub tier_label: String,
    pub feasible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub infeasible_reason: Option<String>,
    pub cycle_badge: String,
    pub timing_note: String,
    pub main_control_slot: u8,
    pub main_control_operator_id: String,
    pub main_control_operator: String,
    pub resolved_roles: Vec<SlotRoleReport>,
    pub squad_loadout: Vec<SlotGearChoice>,
    pub panels: Vec<OperatorPanelReport>,
    pub charge_by_slot: Vec<SlotChargeReport>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub combat_ms: u64,
    pub total_damage: f64,
    pub burst_damage: f64,
    pub elapsed_dps: f64,
    pub combat_dps: f64,
    pub burst_elapsed_dps: f64,
    pub enemy_hp: f64,
    pub hp_cut_pct: f64,
    pub sp_consumed_total: f64,
    pub sp_recovered_total: f64,
    pub sp_overflow_total: f64,
    pub button_press_count: u32,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
    pub tightest_slack_ms: u32,
    pub program: Vec<ProgramInstruction>,
    pub sections: Vec<CueSectionReport>,
    pub cues: Vec<CueInstructionReport>,
    pub multi_lane: MultiLaneReport,
    pub by_operator: Vec<OperatorContributionReport>,
    pub resistance_curve: Vec<ResistanceTierEvalReport>,
    #[serde(default)]
    pub mastery_by_slot: Vec<OperatorMasteryPriorityReport>,
    pub issues: Vec<AuditIssueReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorDiffRow {
    pub operator_id: String,
    pub operator_name: String,
    pub manual_damage: f64,
    pub benchmark_damage: f64,
    pub delta_pct: f64,
    pub manual_ults: u32,
    pub benchmark_ults: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProgramComparisonReport {
    pub manual_elapsed_dps: f64,
    pub benchmark_elapsed_dps: f64,
    pub elapsed_dps_delta_pct: f64,
    pub manual_combat_dps: f64,
    pub benchmark_combat_dps: f64,
    pub manual_total_damage: f64,
    pub benchmark_total_damage: f64,
    pub manual_elapsed_sec: f64,
    pub benchmark_elapsed_sec: f64,
    pub manual_presses: u32,
    pub benchmark_presses: u32,
    pub by_operator: Vec<OperatorDiffRow>,
    pub summary_notes: Vec<String>,
}
