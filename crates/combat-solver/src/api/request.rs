use serde::{Deserialize, Serialize};

use super::{
    CombatError, DerivedPolicyEntry, DerivedPolicyMeta, ElemResMap, GearScope, OperatorPanelReport,
    ProgramComparisonReport, ResolvedRole, RoleIntent, ScenarioMode, SlotRoleReport, TierKey,
    TierSolutionReport,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct TargetConditions {
    pub enemy_attacks: bool,
    // Optional damage per unblocked attack, before shelter and shields.
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub enemy_hit_damage: Option<u32>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub enemy_hit_element: Option<super::Elem>,
    // Wind-up within the three-second attack cycle.
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub enemy_charge_ms: Option<u32>,
    pub target_below_half_hp: bool,
    pub allow_target_kill: bool,
    pub assume_overheal: bool,
    // Replace the first basic hit during each full stagger with a finisher.
    pub enable_finisher: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pickup_footwork_ms: Option<u32>,
}

impl TargetConditions {
    #[inline]
    pub const fn effective_pickup_footwork_ms(&self) -> u32 {
        match self.pickup_footwork_ms {
            Some(ms) if ms > 5_000 => 5_000,
            Some(ms) => ms,
            None => 1_100,
        }
    }
}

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
    #[serde(default)]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<TargetConditions>", optional))]
    pub conditions: TargetConditions,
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
            conditions: TargetConditions::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WeaponCandidateInput {
    pub weapon_id: String,
    pub weapon_level: u8,
    pub weapon_ranks: [u8; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SlotLoadoutInput {
    #[serde(default)]
    pub operator_id: String,
    pub level: u8,
    pub elite: u8,
    pub potential: u8,
    pub skill_levels: [u8; 4],
    pub weapon_id: String,
    pub weapon_level: u8,
    pub weapon_ranks: [u8; 3],
    /// Optional per-slot weapon candidate pool (e.g. player's owned armory) with each weapon's
    /// real level and skill ranks. When `Some`, `WeaponsAndEquips` restricts unlocked weapon
    /// search to valid same-type entries in this pool (falling back to the default weapon if empty).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub weapon_pool: Option<Vec<WeaponCandidateInput>>,
    pub equip_ids: [String; 4],
    pub equip_forge: u8,
    #[serde(default)]
    pub role_intent: RoleIntent,
    #[serde(default)]
    pub weapon_locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub locked_suit_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub tactical_item_id: Option<String>,
    #[serde(default)]
    pub tactical_item_locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub prebattle_potion_id: Option<String>,
    #[serde(default)]
    pub prebattle_potion_locked: bool,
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
        self.operator_id.trim()
    }

    #[inline]
    pub fn is_empty_slot(&self) -> bool {
        self.operator_key().is_empty()
    }

    /// Switches `weapon_id` to `weapon_id` and, when `weapon_pool` provides a matching entry,
    /// updates `weapon_level` and `weapon_ranks` to that candidate's exact progression.
    pub fn apply_weapon_candidate(&mut self, weapon_id: &str) {
        self.weapon_id.clear();
        self.weapon_id.push_str(weapon_id);
        if let Some(entry) = self
            .weapon_pool
            .as_deref()
            .and_then(|pool| pool.iter().find(|c| c.weapon_id == weapon_id))
        {
            self.weapon_level = entry.weapon_level;
            self.weapon_ranks = entry.weapon_ranks;
        }
    }

    /// Returns whether `weapon_id` is permitted by this slot's explicit `weapon_pool` constraint.
    pub fn weapon_allowed_by_pool(&self, weapon_id: &str) -> bool {
        if self.weapon_locked {
            return weapon_id == self.weapon_id;
        }
        match self.weapon_pool.as_deref() {
            Some(pool) => pool.iter().any(|c| c.weapon_id == weapon_id),
            None => true,
        }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub variant_key: Option<String>,
    pub cue_hint_key: String,
    #[serde(default)]
    pub needs_main_control: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OperatorPaletteReport {
    pub slot: u8,
    pub operator_id: String,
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
    pub error: Option<CombatError>,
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
    Plunge,
    Pickup,
    SwitchController,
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

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProgramInstruction {
    pub slot: u8,
    #[serde(default)]
    pub operator_id: String,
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

impl InstructionActionKind {
    pub(crate) fn is_derived_ult(self, form: Option<&str>) -> bool {
        self == Self::Ultimate && !matches!(form.map(str::trim), None | Some("" | "ult"))
    }
}

impl ProgramInstruction {
    pub fn is_derived_ult(&self) -> bool {
        self.action.is_derived_ult(self.form_id.as_deref())
    }

    pub fn is_base_ult(&self) -> bool {
        self.action == InstructionActionKind::Ultimate && !self.is_derived_ult()
    }
}

impl<'de> Deserialize<'de> for ProgramInstruction {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct WireInstruction {
            slot: u8,
            #[serde(default)]
            operator_id: String,
            action: String,
            form_id: Option<String>,
            #[serde(default)]
            cue: Option<String>,
            #[serde(default)]
            cue_value: u8,
            hold_kind: Option<HoldKind>,
            hold_ms: Option<u32>,
            #[serde(default)]
            section: SectionKind,
            #[serde(default)]
            loop_round: u8,
        }

        let mut wire = WireInstruction::deserialize(deserializer)?;
        let action = if wire.action == "ultimate_p2" {
            if wire.form_id.as_deref().is_none_or(str::is_empty) {
                wire.form_id = Some("ult_p2".into());
            }
            InstructionActionKind::Ultimate
        } else {
            InstructionActionKind::deserialize(
                serde::de::value::StringDeserializer::<D::Error>::new(wire.action),
            )?
        };
        let cue = match wire.cue.as_deref() {
            None | Some("after_p2_open") => CueConditionKind::OnReady,
            Some(value) => CueConditionKind::deserialize(serde::de::value::StrDeserializer::<
                D::Error,
            >::new(value))?,
        };
        Ok(Self {
            slot: wire.slot,
            operator_id: wire.operator_id,
            action,
            form_id: wire.form_id,
            cue,
            cue_value: wire.cue_value,
            hold_kind: wire.hold_kind,
            hold_ms: wire.hold_ms,
            section: wire.section,
            loop_round: wire.loop_round,
        })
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
    /// Optional pinned global in-game Combo Skill priority order (operator IDs, highest first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pinned_combo_priority: Option<Vec<String>>,
    /// Optional per-weapon copy limits across the squad. When `Some`, unlocked slots may not
    /// collectively exceed the configured copy count for any weapon ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub weapon_copy_limits: Option<std::collections::BTreeMap<String, u8>>,
    #[serde(default)]
    pub derived_policies: Vec<DerivedPolicyEntry>,
    /// If present, optimizes unlocked gear specifically for this pinned manual program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pinned_program: Option<Vec<ProgramInstruction>>,
    #[serde(default)]
    pub auto_consumables: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CombatSolveResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub error: Option<CombatError>,
    pub tiers: Vec<TierSolutionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pinned_solution: Option<TierSolutionReport>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub sims_evaluated: u32,
    pub search_complete: bool,
}

impl CombatSolveResponse {
    pub fn err(error: CombatError) -> Self {
        Self {
            ok: false,
            error: Some(error),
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub tier: Option<TierKey>,
    // One role per occupied slot, in the order of the solution's resolved roles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub resolved_roles: Option<Vec<ResolvedRole>>,
    pub squad: Vec<SlotLoadoutInput>,
    pub target: TargetInput,
    pub scenario: ScenarioMode,
    #[serde(default)]
    pub timed_seconds: f64,
    #[serde(default)]
    pub main_control_operator_id: String,
    /// Optional pinned global in-game Combo Skill priority order (operator IDs, highest first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub pinned_combo_priority: Option<Vec<String>>,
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
    pub error: Option<CombatError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub report: Option<TierSolutionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub comparison: Option<ProgramComparisonReport>,
}

impl CombatReplayResponse {
    pub fn err(error: CombatError) -> Self {
        Self {
            ok: false,
            error: Some(error),
            report: None,
            comparison: None,
        }
    }
}
