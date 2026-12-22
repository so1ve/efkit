use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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
#[serde(rename_all = "snake_case")]
pub enum RoleIntent {
    #[default]
    Auto,
    PrimaryCore,
    SubCore,
    PureSupport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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
#[serde(rename_all = "snake_case")]
pub enum ProgressionSource {
    #[default]
    Roster,
    Benchmark01,
    Benchmark56,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GearScope {
    #[default]
    KeepWeapons,
    WeaponsAndEquips,
    LockedOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioMode {
    #[default]
    Sustained,
    HotBurst,
    Timed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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
#[serde(rename_all = "snake_case")]
pub enum DerivedMovePolicyMode {
    #[default]
    Auto,
    Prefer,
    OncePerRound,
    Forbid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedPolicyMeta {
    pub key: String,
    pub operator_id: String,
    pub operator_name: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedPolicyEntry {
    pub key: String,
    pub mode: DerivedMovePolicyMode,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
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

fn default_target_count() -> u8 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInput {
    pub enemy_id: String,
    pub level: u8,
    pub def: f64,
    #[serde(default)]
    pub poise: f64,
    pub res: ElemResMap,
    #[serde(default = "default_target_count")]
    pub target_count: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StanceId {
    #[default]
    Default,
    WisdDominant,
    WillDominant,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
#[serde(rename_all = "camelCase")]
pub struct ComputePanelsRequest {
    pub squad: Vec<SlotLoadoutInput>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteMoveSpecReport {
    pub action: InstructionActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form_id: Option<String>,
    pub label: String,
    #[serde(default)]
    pub needs_main_control: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
#[serde(rename_all = "camelCase")]
pub struct ComputePanelsResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub panels: Vec<Option<OperatorPanelReport>>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub resolved_roles: Vec<SlotRoleReport>,
    #[serde(default)]
    pub palette_by_slot: Vec<OperatorPaletteReport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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
#[serde(rename_all = "snake_case")]
pub enum HoldKind {
    #[default]
    MaxStacks,
    PoolSettle,
    CustomDuration,
    EndTakeover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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
#[serde(rename_all = "camelCase")]
pub struct ProgramInstruction {
    pub id: String,
    pub slot: u8,
    #[serde(default)]
    pub operator_id: String,
    #[serde(default)]
    pub operator_name: String,
    pub action: InstructionActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form_id: Option<String>,
    #[serde(default)]
    pub cue: CueConditionKind,
    #[serde(default)]
    pub cue_value: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_kind: Option<HoldKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
#[serde(rename_all = "camelCase")]
pub struct SlotRoleReport {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub intent: RoleIntent,
    pub resolved: ResolvedRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeStatusKind {
    Surplus,
    Tight,
    Deficit,
    NoTarget,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
    #[serde(default = "default_true")]
    pub accepts_sp_convert: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
#[serde(rename_all = "camelCase")]
pub struct CueInstructionReport {
    /// 0-based index into `program`
    pub program_index: usize,
    /// 1-based player button number (`None` for semantic hold nodes)
    pub press_number: Option<u32>,
    pub id: String,
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub action: InstructionActionKind,
    pub form_id: String,
    pub action_label: String,
    pub short_label: String,
    pub icon_kind: String,
    pub cue_badge: String,
    pub section: SectionKind,
    pub loop_round: u8,
    pub is_off_field: bool,
    pub is_tail_adjustment: bool,
    pub press_elapsed_ms: u64,
    pub release_elapsed_ms: u64,
    pub press_combat_ms: u64,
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
    pub follow_up_operator: Option<String>,
    pub total_damage: f64,
    pub cumulative_damage: f64,
    pub slack_ms: u32,
    pub enemy_badges: Vec<String>,
    pub covered_buffs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage_warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_breakdown: Option<DamageBreakdownReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction_breakdown: Option<DamageBreakdownReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CueSectionReport {
    pub key: String,
    pub kind: SectionKind,
    pub title: String,
    pub repeat_count: u8,
    pub has_tail_variation: bool,
    pub start_elapsed_ms: u64,
    pub end_elapsed_ms: u64,
    pub start_combat_ms: u64,
    pub end_combat_ms: u64,
    pub total_damage: f64,
    /// Program indices shown when collapsed (e.g. round 1 template for `充能循环 ×N`)
    pub template_program_indices: Vec<usize>,
    /// Program indices per individual round `0..repeat_count` when expanded
    pub round_program_indices: Vec<Vec<usize>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainStageSpan {
    pub slot: u8,
    pub operator_name: String,
    pub stage_index: u8,
    pub total_stages: u8,
    pub is_final_strike: bool,
    pub is_enhanced_form: bool,
    pub start_elapsed_ms: u64,
    pub end_elapsed_ms: u64,
    pub hit_elapsed_ms: u64,
    pub hit_combat_ms: u64,
    pub damage: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActorActionSpan {
    pub slot: u8,
    pub operator_name: String,
    pub program_index: Option<usize>,
    pub press_number: Option<u32>,
    pub action: InstructionActionKind,
    pub label: String,
    pub is_off_field: bool,
    pub start_elapsed_ms: u64,
    pub end_elapsed_ms: u64,
    pub start_combat_ms: u64,
    pub end_combat_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CinematicSpan {
    pub slot: u8,
    pub operator_name: String,
    pub label: String,
    pub start_elapsed_ms: u64,
    pub end_elapsed_ms: u64,
    pub frozen_combat_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitTickReport {
    pub elapsed_ms: u64,
    pub combat_ms: u64,
    pub slot: u8,
    pub operator_name: String,
    pub program_index: Option<usize>,
    pub label: String,
    pub element: Elem,
    pub damage: f64,
    pub is_anchor_hit: bool,
    pub is_reaction: bool,
    pub is_fixed_true_dmg: bool,
    pub active_coverages: Vec<String>,
    pub missed_coverages: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffCoverageSpan {
    pub key: String,
    pub label: String,
    pub category: String,
    pub owner_slot: Option<u8>,
    pub element: Option<Elem>,
    pub value_label: String,
    pub start_elapsed_ms: u64,
    pub end_elapsed_ms: u64,
    pub start_combat_ms: u64,
    pub end_combat_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudBadgeSpec {
    pub slot: u8,
    pub operator_name: String,
    pub element: Elem,
    pub label: String,
    pub value_text: String,
    pub icon_slot: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stacks: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_stacks: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remain_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_sec: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudPromptSpec {
    pub slot: u8,
    pub operator_name: String,
    pub remain_sec: f64,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudUltWindowSpec {
    pub slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub label: String,
    pub remain_sec: f64,
    pub total_sec: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudSkillReadySpec {
    pub slot: u8,
    pub battle_form_id: String,
    pub battle_label: String,
    pub battle_sp_cost: f64,
    pub battle_ready: bool,
    pub p2_active: bool,
    pub p2_ready: bool,
    pub p2_progress_hits: u8,
    pub p2_remain_sec: f64,
    pub p2_total_sec: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudEnemySnap {
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub armor_break_stacks: u8,
    pub poise_ratio: f64,
    pub stagger_remain_sec: f64,
    pub burning_remain_sec: f64,
    pub conduct_remain_sec: f64,
    pub conduct_level: u8,
    #[serde(default)]
    pub conduct_is_omni: bool,
    pub frozen_remain_sec: f64,
    pub corrupt_remain_sec: f64,
    #[serde(default)]
    pub corrupt_shred: f64,
    pub fracture_remain_sec: f64,
    #[serde(default)]
    pub fracture_vuln: f64,
    pub damage_pool_amount: f64,
    pub damage_pool_remain_sec: f64,
    #[serde(default)]
    pub has_originium_crystal: bool,
    #[serde(default)]
    pub has_water_field: bool,
    #[serde(default)]
    pub has_arcane_matrix: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudKeyframe {
    pub elapsed_ms: u64,
    pub combat_ms: u64,
    pub controller_slot: u8,
    pub sp: f64,
    pub ult_energy: [f64; 4],
    pub ult_max: [f64; 4],
    pub combo_cd_remain_sec: [f64; 4],
    pub prompts: Vec<HudPromptSpec>,
    pub medallions: Vec<HudBadgeSpec>,
    #[serde(default)]
    pub ult_windows: Vec<HudUltWindowSpec>,
    #[serde(default)]
    pub skill_states: Vec<HudSkillReadySpec>,
    pub enemy: HudEnemySnap,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiLaneReport {
    pub total_elapsed_ms: u64,
    pub total_combat_ms: u64,
    pub controller_chains: Vec<ChainStageSpan>,
    pub actor_spans: Vec<ActorActionSpan>,
    pub cinematic_spans: Vec<CinematicSpan>,
    pub hits: Vec<HitTickReport>,
    pub buff_spans: Vec<BuffCoverageSpan>,
    pub hud_keyframes: Vec<HudKeyframe>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Warn,
    Info,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditIssueReport {
    pub severity: AuditSeverity,
    pub category: String,
    pub program_index: Option<usize>,
    pub press_number: Option<u32>,
    pub operator_name: Option<String>,
    pub title: String,
    pub detail: String,
    pub suggestion: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResistanceTierEvalReport {
    pub grade: String,
    pub res_value: f64,
    pub total_damage: f64,
    pub elapsed_dps: f64,
    pub combat_dps: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
#[serde(rename_all = "camelCase")]
pub struct TierSolutionReport {
    pub tier: TierKey,
    pub tier_label: String,
    pub feasible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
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
    pub elapsed_ms: u64,
    pub combat_ms: u64,
    pub total_damage: f64,
    pub burst_damage: f64,
    pub elapsed_dps: f64,
    pub combat_dps: f64,
    pub burst_elapsed_dps: f64,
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
#[serde(rename_all = "camelCase")]
pub struct CombatSolveV2Request {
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
    pub pinned_program: Option<Vec<ProgramInstruction>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatSolveV2Response {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub tiers: Vec<TierSolutionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_solution: Option<TierSolutionReport>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub sims_evaluated: u32,
    pub search_complete: bool,
}

impl CombatSolveV2Response {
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
#[serde(rename_all = "camelCase")]
pub struct CombatReplayV2Request {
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
    pub benchmark_program: Option<Vec<ProgramInstruction>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatReplayV2Response {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<TierSolutionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<ProgramComparisonReport>,
}

impl CombatReplayV2Response {
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            report: None,
            comparison: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatTablesV2Request {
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
#[serde(rename_all = "camelCase")]
pub struct CombatTablesV2Response {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub focus_operator_id: String,
    pub focus_operator: String,
    pub required_charge_eff: f64,
    pub charge_rows: Vec<ChargeGearTierRowReport>,
    pub weapon_rows: Vec<WeaponTableRowReport>,
    pub suit_rows: Vec<SuitTableRowReport>,
    pub potential_rows: Vec<PotentialLadderRowReport>,
}

impl CombatTablesV2Response {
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
