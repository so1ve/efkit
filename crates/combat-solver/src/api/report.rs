use serde::{Deserialize, Serialize};

use super::{
    AttrKey, Elem, ElemResMap, HoldKind, InstructionActionKind, MoveBlockReason, MultiLaneReport,
    ProgramInstruction, SectionKind, SkillSlotKey, StanceId, TargetStateReq, TierKey,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GearStatContributionReport {
    pub key: String,
    pub order: u16,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub stance_badge: Option<String>,
    #[serde(default)]
    pub stance_id: StanceId,
    pub weapon_skill_id: String,
    #[serde(default)]
    pub slot0_cd_reduce_sec: f64,
    #[serde(default)]
    pub gear_stat_contributions: Vec<GearStatContributionReport>,
}

/// Pure IR-derived slot capability metadata (replaces legacy `SlotRoleReport` / `ResolvedRole`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotCapabilityReport {
    pub slot: u8,
    pub operator_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub build_region_badge: Option<String>,
    pub combo_trigger_key: String,
    pub is_reactive_combo: bool,
    pub is_final_strike_combo: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotGearChoice {
    pub slot: u8,
    pub operator_id: String,
    pub weapon_id: String,
    pub equip_ids: [String; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub tactical_item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub prebattle_potion_id: Option<String>,
    pub changed_weapon: bool,
    pub changed_equips: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChargeStatusCode {
    HotStartFull,
    Surplus,
    Tight,
    Deficit,
    Unreachable,
    #[default]
    NoTarget,
}

impl ChargeStatusCode {
    pub fn is_shortfall(self) -> bool {
        matches!(self, Self::Deficit | Self::Unreachable)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LimitingCastKind {
    #[default]
    None,
    HotStartFirst,
    FirstCycle,
    NthCast {
        cast_number: u8,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct SlotChargeReport {
    pub slot: u8,
    pub operator_id: String,
    pub status: ChargeStatusCode,
    pub actual_eff: f64,
    // Efficiency and margin are inapplicable (both zero) for Unreachable.
    pub required_eff: f64,
    pub margin_pct_points: f64,
    pub ult_cost: f64,
    pub ult_casts: u8,
    pub limiting_cast: LimitingCastKind,
    pub base_from_battle: f64,
    pub base_from_combo: f64,
    pub base_from_sp_convert: f64,
    pub flat_energy: f64,
    #[serde(default)]
    pub tactical_item_energy: f64,
    #[serde(default)]
    pub tactical_item_uses: u8,
    pub accepts_sp_convert: bool,
}

impl Default for SlotChargeReport {
    fn default() -> Self {
        Self {
            slot: 0,
            operator_id: String::new(),
            status: ChargeStatusCode::NoTarget,
            actual_eff: 0.0,
            required_eff: 0.0,
            margin_pct_points: 0.0,
            ult_cost: 0.0,
            ult_casts: 0,
            limiting_cast: LimitingCastKind::None,
            base_from_battle: 0.0,
            base_from_combo: 0.0,
            base_from_sp_convert: 0.0,
            flat_energy: 0.0,
            tactical_item_energy: 0.0,
            tactical_item_uses: 0,
            accepts_sp_convert: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ModifierSourceEntry {
    pub key: String,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub stacks: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub elem: Option<Elem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DamageBreakdownReport {
    pub hit_key: String,
    pub element: Elem,
    pub is_reaction: bool,
    pub is_fixed_true_dmg: bool,
    pub base_atk: i32,
    pub runtime_atk_pct: f64,
    pub ability_atk_scalar: f64,
    pub panel_atk: f64,
    pub runtime_atk: f64,
    pub skill_multiplier: f64,
    pub level_coeff: f64,
    pub link_mult: f64,
    pub arts_intensity_mult: f64,
    pub crit_mult: f64,
    pub dmg_bonus_mult: f64,
    pub dmg_bonus_sources: Vec<ModifierSourceEntry>,
    pub amp_mult: f64,
    pub amp_sources: Vec<ModifierSourceEntry>,
    pub vuln_mult: f64,
    pub vuln_sources: Vec<ModifierSourceEntry>,
    pub stagger_mult: f64,
    pub def_mult: f64,
    pub res_mult: f64,
    pub base_res: f64,
    pub effective_res: f64,
    pub res_sources: Vec<ModifierSourceEntry>,
    pub expected_damage: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnemyBadgeEntry {
    Inflict { elem: Elem, stacks: u8 },
    ArmorBreak { stacks: u8 },
    Burning,
    Conduct { level: u8 },
    Frozen,
    Corrupt { shred: f64 },
    Fracture,
    Stagger,
    Attachment { key: String },
    Field { key: String },
    DamagePool { key: String, amount: f64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DroppedBuffEntry {
    pub hit_key: String,
    pub buff_key: String,
    pub expired_before_press: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoverageWarning {
    DroppedBuffs {
        entries: Vec<DroppedBuffEntry>,
    },
    TightSlack {
        slack_ms: u32,
        recommended_ms: u32,
        tier: TierKey,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum CueWaitKind {
    GlobalInputLock,
    ActorAnimationLock,
    SpRegen,
    ComboTrigger {
        trigger_key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional))]
        source_slot: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
        source_program_index: Option<usize>,
    },
    SkillCooldown {
        skill: SkillSlotKey,
    },
    StanceLockout {
        stance_key: String,
    },
    FinalStrikeUnlock {
        required_strikes: u8,
    },
    FieldWindow {
        field_key: String,
    },
    TargetStacks {
        state: TargetStateReq,
        target_stacks: u8,
    },
    TacticalEnergy {
        item_slot: u8,
    },
    InflightEnergy,
    InflightDamageDrain,
    EnemyReactionWindow,
    ExplicitHold {
        hold_kind: HoldKind,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CueWaitReport {
    pub reason: CueWaitKind,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub wait_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub wait_elapsed_ms: u64,
    pub controller_slot: u8,
    pub basic_stages: u8,
    pub final_strikes: u8,
    pub enhanced_attacks: u8,
    pub aerial_attacks: u8,
    pub had_finisher: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum CueLinkageKind {
    ComboFromTrigger {
        trigger_key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional))]
        source_slot: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
        source_program_index: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional))]
        causal_fact_key: Option<String>,
        trigger_event_seq: u32,
    },
    DerivedFollowUp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
        parent_program_index: Option<usize>,
        window_key: String,
        is_precise_timing: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional))]
        window_remain_ms: Option<u32>,
    },
    FieldInteraction {
        field_key: String,
        field_owner_slot: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
        field_program_index: Option<usize>,
        remain_combat_ms: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PlayerOperationKind {
    EnhancedBasicStance {
        stance_key: String,
        duration_combat_ms: u32,
        actual_duration_combat_ms: u32,
        takes_forced_control: bool,
        chains_completed: u8,
        enhanced_stages: u8,
        has_auto_finisher: bool,
    },
    AerialVolleyWindow {
        window_key: String,
        shots_fired: u8,
        max_shots: u8,
        duration_combat_ms: u32,
        ended_with_controller_heavy: bool,
    },
    ChanneledCast {
        duration_combat_ms: u32,
        grants_transient_link: bool,
    },
    FinalStrikeCounterWindow {
        window_key: String,
        required_final_strikes: u8,
        window_combat_ms: u32,
    },
    PlungeFieldWindow {
        field_key: String,
        window_combat_ms: u32,
    },
    ManualControllerSwitch {
        from_slot: u8,
        to_slot: u8,
    },
    ControllerGroundPickup {
        controller_slot: u8,
        footwork_ms: u32,
    },
    GuardCounterWindow {
        window_combat_ms: u32,
        triggered_counter: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChargeUltRole {
    SpBattery,
    ComboCdAccelerator,
    ReactionSeeder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChargeUltReport {
    pub role: ChargeUltRole,
    pub sp_recovered: f64,
    pub sp_convert_team_energy: f64,
    pub combo_cd_reduced_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TailExecutionReport {
    pub controller_slot: u8,
    pub controller_operator_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub active_stance_key: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub duration_combat_ms: u64,
    pub basic_stages: u8,
    pub enhanced_attacks: u8,
    pub aerial_attacks: u8,
    pub final_strikes: u8,
    pub has_auto_finisher: bool,
    pub tail_damage: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StepDefenseSupportEvent {
    pub slot: u8,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub elapsed_ms: u64,
    #[serde(flatten)]
    pub kind: DefenseSupportKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HpLossSource {
    EnemyAttack,
    SelfConsume,
    AllyConsume,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum DefenseSupportKind {
    Guarded {
        window_combat_ms: u32,
    },
    CounterTriggered,
    Evaded,
    ShieldApplied {
        target_slot: u8,
        amount: f64,
        #[cfg_attr(feature = "ts-export", ts(type = "number"))]
        dur_ms: u64,
    },
    Healed {
        target_slot: u8,
        amount: f64,
        overheal_amount: f64,
        was_full: bool,
    },
    SlotHpLost {
        target_slot: u8,
        amount: f64,
        source: HpLossSource,
    },
    EnemyTelegraph,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotHealthShieldSnap {
    pub missing_hp: f64,
    pub shield: f64,
    pub max_hp: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SecondaryTargetSummary {
    pub count: u8,
    pub inflictions: Vec<Elem>,
    pub burning: u8,
    pub conduct: u8,
    pub frozen: u8,
    pub corrupt: u8,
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
    pub action: InstructionActionKind,
    pub form_id: String,
    pub action_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub variant_key: Option<String>,
    pub icon_kind: String,
    pub cue_hint_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub cue_hint_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub elem_hint: Option<Elem>,
    pub section: SectionKind,
    pub loop_round: u8,
    pub is_off_field: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub combo_source_slot: Option<u8>,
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
    pub sp_delta: f64,
    pub ult_pct_after: [f64; 4],
    pub direct_damage: f64,
    pub reaction_damage: f64,
    pub follow_up_damage: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub follow_up_operator_id: Option<String>,
    pub total_damage: f64,
    pub cumulative_damage: f64,
    pub slack_ms: Option<u32>,
    pub enemy_badges: Vec<EnemyBadgeEntry>,
    pub covered_buffs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub blocked_reason: Option<MoveBlockReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub coverage_warning: Option<CoverageWarning>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub primary_breakdown: Option<DamageBreakdownReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub reaction_breakdown: Option<DamageBreakdownReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub wait_before: Option<CueWaitReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub linkage: Option<CueLinkageKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_ops: Vec<PlayerOperationKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hud_badges: Vec<super::HudBadgeSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defense_events: Vec<StepDefenseSupportEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub secondary_summary: Option<SecondaryTargetSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub squad_health_shields: Option<[SlotHealthShieldSnap; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub charge_ult: Option<ChargeUltReport>,
    #[serde(default)]
    pub grants_link: bool,
    #[serde(default)]
    pub consumed_link_stacks: u8,
    #[serde(default)]
    pub controller_slot_at_press: u8,
    #[serde(default)]
    pub controller_slot_after: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub active_stance_owner_slot: Option<u8>,
}

impl CueInstructionReport {
    pub fn is_derived_ult(&self) -> bool {
        self.action.is_derived_ult(Some(&self.form_id))
    }

    pub fn is_base_ult(&self) -> bool {
        self.action == InstructionActionKind::Ultimate && !self.is_derived_ult()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CueRoundReport {
    pub round_index: usize,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    pub total_damage: f64,
    pub program_indices: Vec<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CueSectionReport {
    pub key: String,
    pub kind: SectionKind,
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
    /// Program indices shown when collapsed (round 1 template for repeated charge loop)
    #[cfg_attr(feature = "ts-export", ts(type = "Array<number>"))]
    pub template_program_indices: Vec<usize>,
    /// Program indices per individual round `0..repeat_count` when expanded
    #[cfg_attr(feature = "ts-export", ts(type = "Array<Array<number>>"))]
    pub round_program_indices: Vec<Vec<usize>>,
    pub rounds: Vec<CueRoundReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorContributionReport {
    pub slot: u8,
    pub operator_id: String,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AuditIssueCode {
    ActionBlocked,
    BuffCoverageDropped,
    TightCoverageSlack,
    CoverageSlackInfo,
    ChargeDeficit,
    ChargeUnreachable,
    TacticalItemFiniteCharges,
    SpOverflow,
    ComboPriorityConflict,
    HealthyWithCoverage,
    HealthyClean,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AuditIssueReport {
    pub code: AuditIssueCode,
    pub severity: AuditSeverity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub slot: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub operator_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub program_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub press_number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub action_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub block_reason: Option<MoveBlockReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub coverage_warning: Option<CoverageWarning>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub limiting_cast: Option<LimitingCastKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub value_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub value_b: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ResistanceGrade {
    Weakness,
    D,
    C,
    B,
    A,
    S,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ResistanceTierEvalReport {
    pub grade: ResistanceGrade,
    pub res_value: f64,
    pub total_damage: f64,
    pub elapsed_dps: f64,
    pub combat_dps: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MasteryTier {
    Primary,
    Secondary,
    Optional,
    #[default]
    Defer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MasteryHighlight {
    Unused { slot: SkillSlotKey },
    CooldownReduced { from_sec: f64, to_sec: f64 },
    DamagePoolRate { from_pct: f64, to_pct: f64 },
    VulnOrShred { from_pct: f64, to_pct: f64 },
    BuffRate { from_pct: f64, to_pct: f64 },
    SpGain { from_val: f64, to_val: f64 },
    CritScaling,
    ReactionMultiplier,
    MultiplierScaling,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SkillMasteryEntryReport {
    pub skill_slot: SkillSlotKey,
    pub tier: MasteryTier,
    pub rank: u8,
    pub casts: u32,
    pub team_dps_gain_pct: f64,
    pub personal_gain_pct: f64,
    pub is_threshold_critical: bool,
    pub tight_cd_savings: bool,
    pub highlights: Vec<MasteryHighlight>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorMasteryPriorityReport {
    pub slot: u8,
    pub operator_id: String,
    /// Non-strict priority ranking groups (each inner Vec contains tied skills, ordered highest priority first).
    pub tier_groups: Vec<Vec<SkillSlotKey>>,
    pub full_m3_team_gain_pct: f64,
    pub skills: [SkillMasteryEntryReport; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InfeasibleReason {
    ActionBlocked {
        operator_id: String,
        reason: MoveBlockReason,
    },
    ChargeDeficit {
        operator_id: String,
        required_eff: f64,
        actual_eff: f64,
    },
    ChargeUnreachable {
        operator_id: String,
    },
    PrimaryMissingUlt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CycleSummaryKind {
    HotBurst,
    Timed,
    MultiChargeBurst,
    SustainedLoop,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TacticalItemTriggerReport {
    pub slot: u8,
    pub operator_id: String,
    pub item_id: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub trigger_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub trigger_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub land_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub land_combat_ms: u64,
    pub energy_ratio: f64,
    pub is_team: bool,
    pub charge_index: u8,
    pub charges_max: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TierSolutionReport {
    pub tier: TierKey,
    pub feasible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub infeasible_reason: Option<InfeasibleReason>,
    pub cycle_kind: CycleSummaryKind,
    pub main_control_slot: u8,
    pub main_control_operator_id: String,
    /// Recommended in-game global Combo Skill trigger priority order (formation slots, highest first).
    #[serde(default)]
    pub combo_priority_slots: Vec<u8>,
    /// Whether simultaneous/overlapping Combo triggers constrained `combo_priority_slots`.
    #[serde(default)]
    pub combo_priority_constrained: bool,
    pub slot_capabilities: Vec<SlotCapabilityReport>,
    pub squad_loadout: Vec<SlotGearChoice>,
    pub panels: Vec<OperatorPanelReport>,
    pub charge_by_slot: Vec<SlotChargeReport>,
    #[serde(default)]
    pub tactical_item_events: Vec<TacticalItemTriggerReport>,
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
    pub expected_extra_sp: f64,
    pub sp_overflow_total: f64,
    pub button_press_count: u32,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
    pub tightest_slack_ms: Option<u32>,
    pub program: Vec<ProgramInstruction>,
    pub sections: Vec<CueSectionReport>,
    pub cues: Vec<CueInstructionReport>,
    pub multi_lane: MultiLaneReport,
    pub by_operator: Vec<OperatorContributionReport>,
    pub resistance_curve: Vec<ResistanceTierEvalReport>,
    #[serde(default)]
    pub mastery_by_slot: Vec<OperatorMasteryPriorityReport>,
    pub issues: Vec<AuditIssueReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub tail_span: Option<TailExecutionReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorDiffRow {
    pub operator_id: String,
    pub manual_damage: f64,
    pub benchmark_damage: f64,
    pub delta_pct: Option<f64>,
    pub manual_ults: u32,
    pub benchmark_ults: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ComparisonNote {
    DpsHigher {
        delta_pct: f64,
        manual_presses: u32,
        benchmark_presses: u32,
    },
    DpsLower {
        delta_pct: f64,
        manual_sec: f64,
        benchmark_sec: f64,
    },
    DpsEven,
    BlockedSteps {
        count: u32,
    },
    CoverageRisks {
        count: u32,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProgramComparisonReport {
    pub manual_elapsed_dps: f64,
    pub benchmark_elapsed_dps: f64,
    pub elapsed_dps_delta_pct: Option<f64>,
    pub manual_combat_dps: f64,
    pub benchmark_combat_dps: f64,
    pub manual_total_damage: f64,
    pub benchmark_total_damage: f64,
    pub manual_elapsed_sec: f64,
    pub benchmark_elapsed_sec: f64,
    pub manual_presses: u32,
    pub benchmark_presses: u32,
    pub by_operator: Vec<OperatorDiffRow>,
    pub summary_notes: Vec<ComparisonNote>,
}
