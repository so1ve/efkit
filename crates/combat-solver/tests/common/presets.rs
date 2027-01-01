#![allow(dead_code)]

use std::sync::LazyLock;

use endfield_combat_solver::api::*;
use endfield_combat_solver::catalog::{CATALOG, CombatCatalogIndex};
use endfield_combat_solver::kits::OperatorId;
use serde::Deserialize;

const RAW_PRESETS_JSON: &str = include_str!("../../../../src/lib/data/combat-presets.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPresetSlot {
    slug: String,
    #[serde(default)]
    override_weapon_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPresetDef {
    pub id: String,
    pub featured: bool,
    slots: [RawPresetSlot; 4],
}

static PRESETS: LazyLock<Vec<RawPresetDef>> =
    LazyLock::new(|| serde_json::from_str(RAW_PRESETS_JSON).expect("parse combat-presets.json"));

pub fn presets() -> &'static [RawPresetDef] {
    &PRESETS
}

pub fn cat() -> &'static CombatCatalogIndex {
    &CATALOG
}

pub fn default_target() -> TargetInput {
    let enemy = &cat().raw.enemies[0];
    TargetInput {
        enemy_id: enemy.id.clone(),
        level: 90,
        def: enemy.def,
        poise: enemy.poise,
        res: enemy.res.clone(),
        target_count: 1,
        conditions: Default::default(),
    }
}

fn default_seed_equips() -> [String; 4] {
    let c = cat();
    [
        c.raw.t4_equips[c.equips_by_part[0][0]].id.clone(),
        c.raw.t4_equips[c.equips_by_part[1][0]].id.clone(),
        c.raw.t4_equips[c.equips_by_part[2][0]].id.clone(),
        c.raw.t4_equips[c.equips_by_part[2][1]].id.clone(),
    ]
}

pub fn mk_slot(op_id: OperatorId, override_weapon_id: Option<&str>) -> SlotLoadoutInput {
    let c = cat();
    let op = c
        .resolve_operator(op_id.as_char_id())
        .unwrap_or_else(|| panic!("missing operator {op_id:?}"));
    let override_valid = override_weapon_id.filter(|id| c.raw.weapons.contains_key(*id));
    let weapon_id = if let Some(wid) = override_valid {
        wid.to_string()
    } else if let Some(rec) = op.recommended_weapons.first() {
        rec.clone()
    } else {
        c.raw
            .weapons
            .values()
            .filter(|w| w.weapon_type == op.weapon_type)
            .max_by_key(|w| w.rarity)
            .map(|w| w.id.clone())
            .unwrap_or_else(|| op.default_weapon_id.clone())
    };
    SlotLoadoutInput {
        operator_id: op.id.clone(),
        level: 90,
        elite: 4,
        potential: 0,
        skill_levels: [12, 12, 12, 12],
        weapon_id,
        weapon_level: 90,
        weapon_ranks: [9, 9, 4],
        weapon_pool: None,
        equip_ids: default_seed_equips(),
        equip_forge: 3,
        weapon_locked: override_valid.is_some(),
        equip_locked: [false; 4],
        locked_suit_id: None,
        tactical_item_id: None,
        tactical_item_locked: false,
        prebattle_potion_id: None,
        prebattle_potion_locked: false,
        extra_atk_pct: 0.0,
        extra_elem_dmg: 0.0,
        extra_crit_rate: 0.0,
        extra_crit_dmg: 0.0,
        extra_ult_charge: 0.0,
        extra_arts_intensity: 0.0,
    }
}

fn op_id_from_slug(slug: &str) -> OperatorId {
    OperatorId::from_id_or_alias(slug).unwrap_or_else(|| panic!("unknown slug {slug}"))
}

pub fn preset_by_id(id: &str) -> &'static RawPresetDef {
    presets()
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("preset {id} not found"))
}

pub fn fixed_query(
    squad: Vec<SlotLoadoutInput>,
    target: TargetInput,
    scenario: ScenarioMode,
    timed_seconds: f64,
    gear_scope: GearScope,
) -> SolveQuery {
    SolveQuery {
        teams: vec![TeamQuery {
            members: MemberDomain::Fixed { slots: squad },
            formation: FormationMode::Fixed,
            controller: ControllerDomain::Auto,
            gear_scope,
            program: ProgramDomainInput::Search,
            target,
            scenario,
            timed_seconds,
            tier_set: TierSet::All,
            pinned_combo_priority: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
        }],
        roster: RosterInput::default(),
        inventory: InventoryInput::default(),
        fidelity: SolveFidelity::Full,
        ranking: RankingOptions::default(),
    }
}

pub fn build_preset_query(preset: &RawPresetDef, gear_scope: GearScope) -> SolveQuery {
    let squad = preset
        .slots
        .iter()
        .map(|s| mk_slot(op_id_from_slug(&s.slug), s.override_weapon_id.as_deref()))
        .collect();
    fixed_query(
        squad,
        default_target(),
        ScenarioMode::Sustained,
        30.0,
        gear_scope,
    )
}

pub fn query_slots(query: &SolveQuery) -> &[SlotLoadoutInput] {
    match &query.teams[0].members {
        MemberDomain::Fixed { slots } => slots,
        MemberDomain::Complete { .. } => &[],
    }
}

pub fn query_slots_mut(query: &mut SolveQuery) -> &mut Vec<SlotLoadoutInput> {
    match &mut query.teams[0].members {
        MemberDomain::Fixed { slots } => slots,
        MemberDomain::Complete { .. } => panic!("expected fixed squad"),
    }
}

pub fn tiers_of(resp: &SolveResponse) -> &[TierSolutionReport] {
    resp.raw_top
        .first()
        .map(|r| r.tiers.as_slice())
        .unwrap_or(&[])
}

pub fn pinned_of(resp: &SolveResponse) -> Option<&TierSolutionReport> {
    resp.raw_top
        .first()
        .and_then(|r| r.pinned_solution.as_ref())
}
