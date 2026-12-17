mod beam;
mod gear;
mod planner;
mod sim;

use serde::{Deserialize, Serialize};

use self::beam::{action_kind_str, beam_search_optimal_rotation, phase_str};
use self::gear::solve_optimal_gear;
use self::planner::plan_and_simulate_standard;

pub(super) const SP_NATURAL_REGEN_PER_SEC: f64 = 12.5;

// Element codes
pub(super) const ELEM_PHYSICAL: u8 = 0;
pub(super) const ELEM_FIRE: u8 = 1;
pub(super) const ELEM_PULSE: u8 = 2;
pub(super) const ELEM_CRYST: u8 = 3;
pub(super) const ELEM_NATURAL: u8 = 4;
pub(super) const ELEM_SPELL: u8 = 5;
pub(super) const ELEM_ALL: u8 = 6;
pub(super) const ELEM_NONE: u8 = 255;

// Role codes
pub(super) const ROLE_MAIN_DPS: u8 = 0;
pub(super) const ROLE_SUB_DPS: u8 = 1;
pub(super) const ROLE_BATTERY: u8 = 2;
pub(super) const ROLE_SUPPORT: u8 = 3;

// Rule codes
pub(super) const BATTLE_MAX_STACK: u8 = 1;
pub(super) const BATTLE_CONSERVE: u8 = 2;

pub(super) const ULT_ALIGN_BURST: u8 = 0;
pub(super) const ULT_ASAP: u8 = 1;

// Battle tag bitmask
pub(super) const TAG_FIRE_INFLICT: u32 = 1 << 0;
pub(super) const TAG_PULSE_INFLICT: u32 = 1 << 1;
pub(super) const TAG_CRYST_INFLICT: u32 = 1 << 2;
pub(super) const TAG_NATURAL_INFLICT: u32 = 1 << 3;
pub(super) const TAG_NOGUARD: u32 = 1 << 4;
pub(super) const TAG_CRUSH: u32 = 1 << 5;
pub(super) const TAG_FRACTURE: u32 = 1 << 6;
pub(super) const TAG_AIRBORNE: u32 = 1 << 7;
pub(super) const TAG_KNOCKDOWN: u32 = 1 << 8;
pub(super) const TAG_RETURN: u32 = 1 << 9;

// Operator codes
pub(super) const OP_JSSPSI: u8 = 1;
pub(super) const OP_LASTRITE: u8 = 2;
pub(super) const OP_TANGTANG: u8 = 3;
pub(super) const OP_JUE: u8 = 4;
pub(super) const OP_LAEVAT: u8 = 5;
pub(super) const OP_CAMILLE: u8 = 6;
pub(super) const OP_WULFGARD: u8 = 7;
pub(super) const OP_SWEETPIE: u8 = 8;
pub(super) const OP_TYPHOEA: u8 = 9;
pub(super) const OP_LIINO: u8 = 10;
pub(super) const OP_GILBERTA: u8 = 11;
pub(super) const OP_BOUNDA: u8 = 12;
pub(super) const OP_ARDELIA: u8 = 13;
pub(super) const OP_ANTAL: u8 = 14;
pub(super) const OP_XAIHI: u8 = 15;
pub(super) const OP_ZHUANG: u8 = 16;
pub(super) const OP_PERLICA: u8 = 17;
pub(super) const OP_ARCLIGHT: u8 = 18;
pub(super) const OP_AVYWENNA: u8 = 19;
pub(super) const OP_MINGHE: u8 = 20;
pub(super) const OP_YVONNE: u8 = 21;
pub(super) const OP_ALESH: u8 = 22;
pub(super) const OP_ESTELLA: u8 = 23;
pub(super) const OP_ENDMIN: u8 = 24;
pub(super) const OP_CHEN: u8 = 25;
pub(super) const OP_LIFENG: u8 = 26;
pub(super) const OP_POGRANI: u8 = 27;
pub(super) const OP_DAPAN: u8 = 28;
pub(super) const OP_MIFU: u8 = 29;
pub(super) const OP_ROSSI: u8 = 30;
pub(super) const OP_MIMINO: u8 = 31;
pub(super) const OP_AKEKURI: u8 = 32;

// Suit codes
pub(super) const SUIT_ATK01: u8 = 1;
pub(super) const SUIT_ATK02: u8 = 2;
pub(super) const SUIT_ATTRI01: u8 = 3;
pub(super) const SUIT_BURST01: u8 = 4;
pub(super) const SUIT_SPELLBURST: u8 = 5;
pub(super) const SUIT_FIRE_NATR01: u8 = 6;
pub(super) const SUIT_PULSE_CRYST01: u8 = 7;
pub(super) const SUIT_USP01: u8 = 8;
pub(super) const SUIT_USP02: u8 = 9;
pub(super) const SUIT_ATB01: u8 = 10;
pub(super) const SUIT_COMBO_CD01: u8 = 11;
pub(super) const SUIT_POISE01: u8 = 12;
pub(super) const SUIT_CRUSH_FRACTURE: u8 = 13;

// Action kinds
pub(super) const ACT_ATTACK_CHAIN: u8 = 0;
pub(super) const ACT_PLUNGING_ATTACK: u8 = 1;
pub(super) const ACT_BATTLE_SKILL: u8 = 2;
pub(super) const ACT_LIINO_TOGGLE: u8 = 3;
pub(super) const ACT_STANCE_CANCEL: u8 = 4;
pub(super) const ACT_COMBO_SKILL: u8 = 5;
pub(super) const ACT_ULTIMATE_SKILL: u8 = 6;
pub(super) const ACT_ULTIMATE_P2: u8 = 7;
pub(super) const ACT_FIELD_PICKUP: u8 = 8;
pub(super) const ACT_WAIT_SP: u8 = 9;

// Phase codes
pub(super) const PH_CHARGE: u8 = 0;
pub(super) const PH_READY: u8 = 1;
pub(super) const PH_SETUP: u8 = 2;
pub(super) const PH_BURST: u8 = 3;

#[derive(Debug, Clone, Deserialize)]
pub struct CombatSolveRequest {
    /// "optimize_gear" | "beam_search_rotation"
    pub mode: String,
    /// "cold" | "hot"
    pub start_mode: String,
    pub horizon_seconds: f64,
    pub charge_rounds: u8,
    pub main_control_slot: usize,
    pub primary_carry_slot: usize,
    pub max_resistance: f64,
    pub target: TargetSpec,
    pub micro: MicroSpec,
    pub slots: Vec<OperatorSlotSpec>,
    #[serde(default)]
    pub beam_width: usize,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct TargetSpec {
    pub def: f64,
    pub poise: f64,
    pub break_atb: f64,
    pub res: [f64; 5],
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct MicroSpec {
    pub liino_toggle_charge: bool,
    pub jue_prison_pull_and_detonate: bool,
    pub tang_plunge_detonate: bool,
    pub jsspsi_ink_soul_detonate: bool,
    pub sweetpie_field_pickup: bool,
    pub early_bomb_and_derived_tech: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default)]
pub struct SkillCoeffs {
    pub attack_phys: bool,
    pub battle_phys: bool,
    pub combo_phys: bool,
    pub ult_phys: bool,

    pub attack_mult: f64,
    pub attack_poise: f64,
    pub attack_atb: f64,
    pub plunge_mult: f64,
    pub finisher_mult: f64,

    pub battle_sp_cost: f64,
    pub battle_mult: f64,
    pub battle_poise: f64,

    pub combo_base_cd: f64,
    pub combo_mult: f64,
    pub combo_poise: f64,
    pub combo_usp: f64,
    pub combo_atb: f64,

    pub ult_base_cost: f64,
    pub ult_cd: f64,
    pub ult_mult: f64,
    pub ult_poise: f64,
    pub ult_atb: f64,

    pub sweetpie_base_mult: f64,
    pub sweetpie_per_weapon_mult: f64,
    pub sweetpie_burn_dur: f64,

    pub laevat_base_mult: f64,
    pub laevat_molten_mult: f64,
    pub laevat_molten_usp: f64,
    pub laevat_ult_base_mult: f64,
    pub laevat_ult_molten_mult: f64,
    pub laevat_burn_dur: f64,

    pub typhoea_battle_mult: f64,
    pub typhoea_battle_atb: f64,
    pub typhoea_base_usp: f64,
    pub typhoea_per_stack_usp: f64,
    pub typhoea_burst_rate: f64,

    pub jue_wisd_battle_mult: f64,
    pub jue_will_battle_mult: f64,

    pub zhuang_per_hit: f64,
    pub zhuang_ult_per_hit: f64,
    pub zhuang_conduct_bonus: f64,
    pub zhuang_ult_conduct_bonus: f64,
    pub zhuang_final_rate: f64,
    pub zhuang_sp_return: f64,
    pub zhuang_usp_per_sword: f64,

    pub avywen_base_mult: f64,
    pub avywen_per_lance_mult: f64,
    pub avywen_strong_lance_mult: f64,

    pub yvonne_consume_base_mult: f64,
    pub yvonne_per_layer_mult: f64,
    pub yvonne_usp_base: f64,
    pub yvonne_usp_per_layer: f64,

    pub tang_water_mult: f64,
    pub tang_tornado_mult: f64,
    pub tang_sp_return_1: f64,
    pub tang_sp_return_2: f64,
    pub tang_vuln_1: f64,
    pub tang_vuln_2: f64,

    pub ardelia_vuln: f64,
    pub antal_vuln: f64,
    pub xaihi_amp: f64,
    pub liino_atk_up: f64,
    pub liino_toggle_poise: f64,
    pub jsspsi_ink_rate: f64,
    pub jsspsi_ink_dur: f64,
    pub bounda_bomb_dur: f64,
    pub bounda_bomb_mult: f64,
    pub lastrite_sp_return: f64,
    pub lastrite_usp: f64,
    pub lastrite_infuse_dur: f64,
    pub arclight_consume_mult: f64,
    pub arclight_consume_atb: f64,
    pub wulfgard_consume_mult: f64,
    pub pograni_sp_return: f64,
    pub lifeng_vuln: f64,
    pub minghe_enhanced_mult: f64,
    pub rossi_base_mult: f64,
    pub rossi_break_bonus_mult: f64,
    pub rossi_base_usp: f64,
    pub rossi_break_usp: f64,
    pub mimino_combo_det_mult: f64,
    pub mimino_combo_amp: f64,
    pub mimino_cancel_mult: f64,
    pub mimino_cancel_amp: f64,
    pub mimino_cancel_poise: f64,
    pub camille_vuln: f64,
    pub generic_sp_return: f64,

    pub jue_prison_det_mult: f64,
    pub jue_touch_mult: f64,
    pub jue_boom_mult: f64,
    pub jue_sp_return_wisd: f64,
    pub jue_dur_wisd: f64,
    pub jue_dur_will: f64,
    pub jue_vuln_base: f64,
    pub jue_vuln_per_will: f64,
    pub jue_vuln_will_cap: f64,

    pub jsspsi_combo_base_mult: f64,
    pub jsspsi_combo_per_layer_mult: f64,
    pub jsspsi_p2_base_atk: f64,
    pub jsspsi_p2_per_layer_atk: f64,
    pub jsspsi_p2_dur: f64,

    pub camille_hunt_mult: f64,
    pub camille_hunt_atb: f64,
    pub camille_hunt_usp: f64,
    pub camille_hunt_poise: f64,

    pub mifu_vuln: f64,
    pub perlica_conduct_dur: f64,
    pub zhuang_ult_combo_mult: f64,
    pub zhuang_usp_per_pulse: f64,

    pub lastrite_combo_usp_base: f64,
    pub lastrite_combo_usp_per_layer: f64,
    pub lastrite_combo_base_mult: f64,
    pub lastrite_combo_per_layer_mult: f64,

    pub estella_frozen_bonus_mult: f64,
    pub estella_vuln: f64,

    pub sweetpie_food_atb: f64,
    pub typhoea_arrows_given: f64,
    pub laevat_ult_dur: f64,
    pub endmin_crystal_break_mult: f64,
    pub aglina_vuln_base: f64,
    pub aglina_vuln_per_break: f64,

    pub jue_cluster_mult: f64,
    pub jue_array_dur: f64,
    pub jue_corrupt_dur: f64,
    pub jue_p2_wisd_mult: f64,
    pub jue_p2_will_mult: f64,
    pub jue_p2_poise: f64,

    pub tang_field_mult: f64,
    pub tang_natural_wave_mult: f64,
    pub tang_plunge_wave_mult: f64,
    pub tang_plunge_poise: f64,
    pub tang_graphic_dur: f64,

    pub bounda_boom_bonus: f64,
    pub camille_hunt_dur: f64,
    pub xaihi_amp_base: f64,
    pub xaihi_amp_per_wisd: f64,
    pub xaihi_amp_cap: f64,
    pub liino_high_song_dur: f64,
    pub liino_ult_atk_up: f64,
    pub liino_amp_per_will: f64,
    pub antal_amp: f64,
    pub jsspsi_amp: f64,
    pub lastrite_ult_refund_usp: f64,
    pub zhuang_ult_dur: f64,
    pub yvonne_base_ult_mult: f64,
    pub yvonne_frozen_bonus_mult: f64,
    pub lifeng_combo_bonus_mult: f64,
    pub rossi_ult_crit_dmg: f64,
    pub akekuri_ult_atb: f64,
    pub mimino_vuln_base: f64,
    pub mimino_vuln_per_will: f64,
    pub mimino_vuln_cap: f64,
}

impl Default for SkillCoeffs {
    fn default() -> Self {
        Self {
            attack_phys: false,
            battle_phys: false,
            combo_phys: false,
            ult_phys: false,
            attack_mult: 3.2,
            attack_poise: 17.0,
            attack_atb: 19.0,
            plunge_mult: 1.8,
            finisher_mult: 9.0,
            battle_sp_cost: 100.0,
            battle_mult: 2.0,
            battle_poise: 10.0,
            combo_base_cd: 12.0,
            combo_mult: 3.0,
            combo_poise: 8.0,
            combo_usp: 10.0,
            combo_atb: 0.0,
            ult_base_cost: 100.0,
            ult_cd: 15.0,
            ult_mult: 5.0,
            ult_poise: 20.0,
            ult_atb: 0.0,
            sweetpie_base_mult: 3.0,
            sweetpie_per_weapon_mult: 1.0,
            sweetpie_burn_dur: 5.0,
            laevat_base_mult: 2.8,
            laevat_molten_mult: 7.7,
            laevat_molten_usp: 100.0,
            laevat_ult_base_mult: 7.0,
            laevat_ult_molten_mult: 9.0,
            laevat_burn_dur: 5.0,
            typhoea_battle_mult: 4.1,
            typhoea_battle_atb: 23.0,
            typhoea_base_usp: 12.0,
            typhoea_per_stack_usp: 12.0,
            typhoea_burst_rate: 1.3,
            jue_wisd_battle_mult: 5.0,
            jue_will_battle_mult: 3.0,
            zhuang_per_hit: 0.45,
            zhuang_ult_per_hit: 0.81,
            zhuang_conduct_bonus: 0.09,
            zhuang_ult_conduct_bonus: 0.18,
            zhuang_final_rate: 6.0,
            zhuang_sp_return: 0.0,
            zhuang_usp_per_sword: 6.0,
            avywen_base_mult: 1.5,
            avywen_per_lance_mult: 1.68,
            avywen_strong_lance_mult: 4.32,
            yvonne_consume_base_mult: 4.0,
            yvonne_per_layer_mult: 2.0,
            yvonne_usp_base: 10.0,
            yvonne_usp_per_layer: 30.0,
            tang_water_mult: 1.8,
            tang_tornado_mult: 3.0,
            tang_sp_return_1: 20.0,
            tang_sp_return_2: 40.0,
            tang_vuln_1: 0.10,
            tang_vuln_2: 0.15,
            ardelia_vuln: 0.2,
            antal_vuln: 0.1,
            xaihi_amp: 0.15,
            liino_atk_up: 0.1,
            liino_toggle_poise: 3.0,
            jsspsi_ink_rate: 0.13,
            jsspsi_ink_dur: 20.0,
            bounda_bomb_dur: 4.5,
            bounda_bomb_mult: 4.2,
            lastrite_sp_return: 30.0,
            lastrite_usp: 16.0,
            lastrite_infuse_dur: 15.0,
            arclight_consume_mult: 5.06,
            arclight_consume_atb: 40.0,
            wulfgard_consume_mult: 10.8,
            pograni_sp_return: 0.0,
            lifeng_vuln: 0.12,
            minghe_enhanced_mult: 7.0,
            rossi_base_mult: 1.92,
            rossi_break_bonus_mult: 2.88,
            rossi_base_usp: 15.0,
            rossi_break_usp: 10.0,
            mimino_combo_det_mult: 2.0,
            mimino_combo_amp: 0.1,
            mimino_cancel_mult: 1.0,
            mimino_cancel_amp: 0.07,
            mimino_cancel_poise: 10.0,
            camille_vuln: 0.07,
            generic_sp_return: 30.0,
            jue_prison_det_mult: 6.2,
            jue_touch_mult: 0.8,
            jue_boom_mult: 1.2,
            jue_sp_return_wisd: 30.0,
            jue_dur_wisd: 4.0,
            jue_dur_will: 6.0,
            jue_vuln_base: 0.04,
            jue_vuln_per_will: 0.000125,
            jue_vuln_will_cap: 0.08,
            jsspsi_combo_base_mult: 7.5,
            jsspsi_combo_per_layer_mult: 1.0,
            jsspsi_p2_base_atk: 0.0,
            jsspsi_p2_per_layer_atk: 0.03,
            jsspsi_p2_dur: 10.0,
            camille_hunt_mult: 5.0,
            camille_hunt_atb: 40.0,
            camille_hunt_usp: 10.0,
            camille_hunt_poise: 20.0,
            mifu_vuln: 0.12,
            perlica_conduct_dur: 5.0,
            zhuang_ult_combo_mult: 5.4,
            zhuang_usp_per_pulse: 10.0,
            lastrite_combo_usp_base: 40.0,
            lastrite_combo_usp_per_layer: 15.0,
            lastrite_combo_base_mult: 3.2,
            lastrite_combo_per_layer_mult: 2.4,
            estella_frozen_bonus_mult: 6.3,
            estella_vuln: 0.15,
            sweetpie_food_atb: 20.0,
            typhoea_arrows_given: 2.0,
            laevat_ult_dur: 15.0,
            endmin_crystal_break_mult: 6.0,
            aglina_vuln_base: 0.3,
            aglina_vuln_per_break: 0.1,
            jue_cluster_mult: 3.6,
            jue_array_dur: 20.0,
            jue_corrupt_dur: 15.0,
            jue_p2_wisd_mult: 14.4,
            jue_p2_will_mult: 3.6,
            jue_p2_poise: 10.0,
            tang_field_mult: 3.2,
            tang_natural_wave_mult: 4.0,
            tang_plunge_wave_mult: 7.0,
            tang_plunge_poise: 20.0,
            tang_graphic_dur: 4.0,
            bounda_boom_bonus: 0.3,
            camille_hunt_dur: 15.0,
            xaihi_amp_base: 0.24,
            xaihi_amp_per_wisd: 0.0003,
            xaihi_amp_cap: 0.36,
            liino_high_song_dur: 15.0,
            liino_ult_atk_up: 0.1,
            liino_amp_per_will: 0.0004,
            antal_amp: 0.2,
            jsspsi_amp: 0.36,
            lastrite_ult_refund_usp: 10.0,
            zhuang_ult_dur: 25.0,
            yvonne_base_ult_mult: 7.0,
            yvonne_frozen_bonus_mult: 6.0,
            lifeng_combo_bonus_mult: 6.0,
            rossi_ult_crit_dmg: 0.3,
            akekuri_ult_atb: 80.0,
            mimino_vuln_base: 0.1,
            mimino_vuln_per_will: 0.0002,
            mimino_vuln_cap: 0.22,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct OperatorSlotSpec {
    pub name: String,
    pub op_code: u8,
    pub element: u8,
    pub role: u8,
    pub battle_rule: u8,
    pub ult_rule: u8,
    pub potential: u8,
    pub level: u8,
    pub battle_tags_mask: u32,
    pub skills: SkillCoeffs,
    pub current_cand_idx: usize,
    pub candidates: Vec<EquipCandidateSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EquipCandidateSpec {
    pub equip_ids: [String; 4],
    pub charge_piece_mask: u8,
    pub panel: PanelSpec,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PanelSpec {
    pub base_atk_total: f64,
    pub permanent_atk_pct: f64,
    pub flat_atk: f64,
    pub ability_atk_scalar: f64,
    pub panel_atk: f64,
    pub wisd: f64,
    pub will: f64,
    pub crit_rate: f64,
    pub crit_dmg: f64,
    pub ult_charge_eff: f64,
    pub effective_ult_cost: f64,
    pub arts_intensity: f64,
    pub combo_cd_reduction: f64,
    pub poise_bonus: f64,
    pub broken_dmg_bonus: f64,
    pub normal_atk_bonus: f64,
    pub battle_dmg_bonus: f64,
    pub combo_dmg_bonus: f64,
    pub ult_dmg_bonus: f64,
    pub all_skill_bonus: f64,
    pub all_dmg_bonus: f64,
    pub spell_dmg_bonus: f64,
    pub elem_dmg_bonus: [f64; 5],
    pub suit_code: u8,
    pub suit_val1: f64,
    pub suit_val2: f64,
    pub suit_dur: f64,
    pub stance_is_will: bool,
    pub wpn_code: u8,
    #[serde(default)]
    pub wpn_vals: [f64; 8],
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedActionOut {
    pub id: String,
    #[serde(rename = "operatorName")]
    pub operator_name: String,
    pub kind: String,
    pub phase: String,
    #[serde(rename = "roundIndex")]
    pub round_index: u8,
    #[serde(skip_serializing_if = "Option::is_none", rename = "waitSeconds")]
    pub wait_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CombatSolveResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub equip_ids_by_slot: Vec<[String; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Vec<PlannedActionOut>>,
    pub total_damage: f64,
    pub dps: f64,
    pub burst_damage: f64,
    pub duration_seconds: f64,
    pub sims_evaluated: usize,
    pub nodes_visited: usize,
}

fn error_response(msg: impl Into<String>) -> CombatSolveResponse {
    CombatSolveResponse {
        ok: false,
        error: Some(msg.into()),
        equip_ids_by_slot: Vec::new(),
        timeline: None,
        total_damage: 0.0,
        dps: 0.0,
        burst_damage: 0.0,
        duration_seconds: 0.0,
        sims_evaluated: 0,
        nodes_visited: 0,
    }
}

pub fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let n = req.slots.len().min(4);
    if n == 0 || req.slots.iter().take(n).any(|s| s.candidates.is_empty()) {
        return error_response("编队干员或候选装备列表为空");
    }

    let (do_gear, do_beam) = match req.mode.as_str() {
        "optimize_gear" => (true, false),
        "beam_search_rotation" => (false, true),
        other => return error_response(format!("未知的战斗求解模式: {other}")),
    };

    let hot = req.start_mode == "hot";
    let mut chosen_idxs = [0usize; 4];
    for (i, slot) in req.slots.iter().take(n).enumerate() {
        chosen_idxs[i] = slot.current_cand_idx.min(slot.candidates.len() - 1);
    }
    let mut sims_evaluated = 0usize;

    if do_gear {
        let (idxs, sims) = solve_optimal_gear(req);
        chosen_idxs = idxs;
        sims_evaluated += sims;
    }

    let mut final_panels = [req.slots[0].candidates[0].panel; 4];
    let mut equip_ids_out: Vec<[String; 4]> = Vec::with_capacity(n);
    for (i, slot) in req.slots.iter().take(n).enumerate() {
        let cand = &slot.candidates[chosen_idxs[i]];
        final_panels[i] = cand.panel;
        equip_ids_out.push(cand.equip_ids.clone());
    }

    let (summary, nodes_visited) = if do_beam {
        beam_search_optimal_rotation(req, &final_panels, hot)
    } else {
        (plan_and_simulate_standard(req, &final_panels, hot, false), 0)
    };
    sims_evaluated += 1;

    let timeline = if do_beam {
        Some(
            summary
                .steps
                .iter()
                .enumerate()
                .map(|(idx, st)| PlannedActionOut {
                    id: format!("rust-{}", idx + 1),
                    operator_name: req.slots[st.slot as usize].name.clone(),
                    kind: action_kind_str(st.kind).to_string(),
                    phase: phase_str(st.phase).to_string(),
                    round_index: st.round_idx,
                    wait_seconds: if st.kind == ACT_WAIT_SP {
                        Some((st.wait_tenths as f64) / 10.0)
                    } else {
                        None
                    },
                })
                .collect(),
        )
    } else {
        None
    };

    CombatSolveResponse {
        ok: true,
        error: None,
        equip_ids_by_slot: equip_ids_out,
        timeline,
        total_damage: summary.total_damage,
        dps: summary.dps,
        burst_damage: summary.burst_damage,
        duration_seconds: summary.duration_seconds,
        sims_evaluated,
        nodes_visited,
    }
}
