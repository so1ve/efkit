use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

const SP_NATURAL_REGEN_PER_SEC: f64 = 12.5;
const MAX_TIMED_BUFFS: usize = 20;

// Element codes
const ELEM_PHYSICAL: u8 = 0;
const ELEM_FIRE: u8 = 1;
const ELEM_PULSE: u8 = 2;
const ELEM_CRYST: u8 = 3;
const ELEM_NATURAL: u8 = 4;
const ELEM_SPELL: u8 = 5;
const ELEM_ALL: u8 = 6;
const ELEM_NONE: u8 = 255;

// Role codes
const ROLE_MAIN_DPS: u8 = 0;
const ROLE_SUB_DPS: u8 = 1;
const ROLE_BATTERY: u8 = 2;
const ROLE_SUPPORT: u8 = 3;

// Rule codes
const BATTLE_MAX_STACK: u8 = 1;
const BATTLE_CONSERVE: u8 = 2;

const ULT_ALIGN_BURST: u8 = 0;
const ULT_ASAP: u8 = 1;

// Battle tag bitmask
const TAG_FIRE_INFLICT: u32 = 1 << 0;
const TAG_PULSE_INFLICT: u32 = 1 << 1;
const TAG_CRYST_INFLICT: u32 = 1 << 2;
const TAG_NATURAL_INFLICT: u32 = 1 << 3;
const TAG_NOGUARD: u32 = 1 << 4;
const TAG_CRUSH: u32 = 1 << 5;
const TAG_FRACTURE: u32 = 1 << 6;
const TAG_AIRBORNE: u32 = 1 << 7;
const TAG_KNOCKDOWN: u32 = 1 << 8;
const TAG_RETURN: u32 = 1 << 9;

// Recent event bitmask (replaces JS Set<string>)
const EV_SPELL_INFLICT: u32 = 1 << 0;
const EV_FIRE_INFLICT: u32 = 1 << 1;
const EV_PULSE_INFLICT: u32 = 1 << 2;
const EV_CRYST_INFLICT: u32 = 1 << 3;
const EV_NATURAL_INFLICT: u32 = 1 << 4;
const EV_SPELL_BURST: u32 = 1 << 5;
const EV_NATURAL_BURST: u32 = 1 << 6;
const EV_SPELL_STATUS: u32 = 1 << 7;
const EV_BURNING: u32 = 1 << 8;
const EV_CONDUCT: u32 = 1 << 9;
const EV_CONDUCT_CONSUMED: u32 = 1 << 10;
const EV_FROZEN: u32 = 1 << 11;
const EV_CORRUPT: u32 = 1 << 12;
const EV_CONSUME: u32 = 1 << 13;
const EV_FIRE_CONSUMED: u32 = 1 << 14;
const EV_CRYST_CONSUMED: u32 = 1 << 15;
const EV_NOGUARD: u32 = 1 << 16;
const EV_CONSUME_NOGUARD: u32 = 1 << 17;
const EV_CC_CONTROL: u32 = 1 << 18;
const EV_LAST_COMBO: u32 = 1 << 19;
const EV_OTHER_COMBO: u32 = 1 << 20;
const EV_XAIHI_EMPTY: u32 = 1 << 21;

// Operator codes
const OP_JSSPSI: u8 = 1; // 祀
const OP_LASTRITE: u8 = 2; // 别礼
const OP_TANGTANG: u8 = 3; // 汤汤
const OP_JUE: u8 = 4; // 诀
const OP_LAEVAT: u8 = 5; // 莱万汀
const OP_CAMILLE: u8 = 6; // 卡缪
const OP_WULFGARD: u8 = 7; // 狼卫
const OP_SWEETPIE: u8 = 8; // 小刻
const OP_TYPHOEA: u8 = 9; // 提弗洛斯
const OP_LIINO: u8 = 10; // 梨诺
const OP_GILBERTA: u8 = 11; // 洁尔佩塔
const OP_BOUNDA: u8 = 12; // 萤石
const OP_ARDELIA: u8 = 13; // 艾尔黛拉
const OP_ANTAL: u8 = 14; // 安塔尔
const OP_XAIHI: u8 = 15; // 赛希
const OP_ZHUANG: u8 = 16; // 庄方宜
const OP_PERLICA: u8 = 17; // 佩丽卡
const OP_ARCLIGHT: u8 = 18; // 弧光
const OP_AVYWENNA: u8 = 19; // 艾维文娜
const OP_MINGHE: u8 = 20; // 明河
const OP_YVONNE: u8 = 21; // 伊冯
const OP_ALESH: u8 = 22; // 阿列什
const OP_ESTELLA: u8 = 23; // 埃特拉
const OP_ENDMIN: u8 = 24; // 管理员
const OP_CHEN: u8 = 25; // 陈千语
const OP_LIFENG: u8 = 26; // 黎风
const OP_POGRANI: u8 = 27; // 骏卫
const OP_DAPAN: u8 = 28; // 大潘
const OP_MIFU: u8 = 29; // 弭弗
const OP_ROSSI: u8 = 30; // 洛茜
const OP_MIMINO: u8 = 31; // 米米诺
const OP_AKEKURI: u8 = 32; // 秋栗

// Suit codes
const SUIT_ATK01: u8 = 1; // 阿伯莉
const SUIT_ATK02: u8 = 2; // 50式应龙
const SUIT_ATTRI01: u8 = 3; // 碾骨
const SUIT_BURST01: u8 = 4; // 潮涌
const SUIT_SPELLBURST: u8 = 5; // 险关
const SUIT_FIRE_NATR01: u8 = 6; // 动火用
const SUIT_PULSE_CRYST01: u8 = 7; // 脉冲式
const SUIT_USP01: u8 = 8; // 天灾防护
const SUIT_USP02: u8 = 9; // 长息
const SUIT_ATB01: u8 = 10; // 拓荒
const SUIT_COMBO_CD01: u8 = 11; // 清波
const SUIT_POISE01: u8 = 12; // 轻超域
const SUIT_CRUSH_FRACTURE: u8 = 13; // 旧锋

// Weapon codes
const WPN_JET: u8 = 1; // sk_wpn_lance_0011
const WPN_YAOYE: u8 = 2; // sk_wpn_lance_0014
const WPN_GOLDEN_AGE: u8 = 3; // sk_wpn_lance_0016
const WPN_HANYE: u8 = 4; // sk_wpn_funnel_0019
const WPN_SUZHEN: u8 = 5; // sk_wpn_funnel_0016
const WPN_LIANJIEDIAN: u8 = 6; // sk_wpn_funnel_0018
const WPN_YIWANG: u8 = 7; // sk_wpn_funnel_0009
const WPN_YUZHONG: u8 = 8; // sk_wpn_claym_0018
const WPN_HELAFENGE: u8 = 9; // sk_wpn_claym_0013
const WPN_LUOCAO: u8 = 10; // sk_wpn_pistol_0011
const WPN_GUZHOU: u8 = 11; // sk_wpn_funnel_0015
const WPN_RONGZHU: u8 = 12; // sk_wpn_sword_0006
const WPN_HONGYUAN: u8 = 13; // sk_wpn_sword_0021
const WPN_SHIMING: u8 = 14; // sk_wpn_funnel_0011
const WPN_CANGMING: u8 = 15; // sk_wpn_funnel_0013
const WPN_MINGRI: u8 = 16; // sk_wpn_pistol_0013
const WPN_SWEETDEAL: u8 = 17; // sk_wpn_lance_0017
const WPN_METEOR: u8 = 18; // sk_wpn_lance_0018
const WPN_DUHONG: u8 = 19; // sk_wpn_lance_0015
const WPN_BUZHIGUI: u8 = 20; // sk_wpn_sword_0016
const WPN_KUNAN: u8 = 21; // sk_wpn_funnel_0020
const WPN_BAOPO: u8 = 22; // sk_wpn_funnel_0008
const WPN_GEN_COMBO_ATK: u8 = 23;
const WPN_GEN_PHY_STACK: u8 = 24;
const WPN_GEN_BATTLE_CRYST: u8 = 25;
const WPN_MISHIHUANGYE: u8 = 26; // sk_wpn_funnel_0004 (迷失荒野)
const WPN_YAOWANG: u8 = 27; // sk_wpn_sword_0026 (遥望)
const WPN_RERONG: u8 = 28; // sk_wpn_sword_0012 (热熔切割器)
const WPN_ZHULIN: u8 = 29; // sk_wpn_sword_0020 (逐鳞3.0)

// Action kinds
const ACT_ATTACK_CHAIN: u8 = 0;
const ACT_PLUNGING_ATTACK: u8 = 1;
const ACT_BATTLE_SKILL: u8 = 2;
const ACT_LIINO_TOGGLE: u8 = 3;
const ACT_STANCE_CANCEL: u8 = 4;
const ACT_COMBO_SKILL: u8 = 5;
const ACT_ULTIMATE_SKILL: u8 = 6;
const ACT_ULTIMATE_P2: u8 = 7;
const ACT_FIELD_PICKUP: u8 = 8;
const ACT_WAIT_SP: u8 = 9;

// Phase codes
const PH_CHARGE: u8 = 0;
const PH_READY: u8 = 1;
const PH_SETUP: u8 = 2;
const PH_BURST: u8 = 3;

// Team contract
#[derive(Clone, Copy, PartialEq, Eq)]
enum TeamContract {
    CrystStack,
    CrystFreeze,
    FireMolten,
    PulseConduct,
    NaturalBurst,
    PhysicalBreak,
    General,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CombatSolveRequest {
    /// "optimize_gear" | "beam_search_rotation" | "joint_gear_and_beam"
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
    pub attack_phys: bool,
    pub battle_phys: bool,
    pub combo_phys: bool,
    pub ult_phys: bool,

    // Pre-extracted skill coefficients at operator's current skillLevels + potential
    pub attack_mult: f64,
    pub attack_poise: f64,
    pub attack_atb: f64,
    pub plunge_mult: f64,

    pub battle_sp_cost: f64,
    pub battle_mult: f64,
    pub battle_poise: f64,
    #[serde(default)]
    pub battle_vals: [f64; 10],

    pub combo_base_cd: f64,
    pub combo_mult: f64,
    pub combo_poise: f64,
    pub combo_usp: f64,
    pub combo_atb: f64,
    #[serde(default)]
    pub combo_vals: [f64; 10],

    pub ult_base_cost: f64,
    pub ult_cd: f64,
    pub ult_mult: f64,
    pub ult_poise: f64,
    pub ult_atb: f64,
    #[serde(default)]
    pub ult_vals: [f64; 10],

    pub current_cand_idx: usize,
    pub candidates: Vec<EquipCandidateSpec>,
    #[serde(default)]
    pub non_charge_swaps: Vec<EquipCandidateSpec>,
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

// Buff categories stored in fixed-size Copy arrays
const BK_SELF_ATK: u8 = 0;
const BK_TEAM_ATK: u8 = 1;
const BK_SELF_DMG: u8 = 2;
const BK_TEAM_DMG: u8 = 3;
const BK_TEAM_AMP: u8 = 4;
const BK_ENEMY_VULN: u8 = 5;
const BK_ENEMY_RES: u8 = 6;
const BK_SELF_ARTS: u8 = 7;
const BK_SELF_CRIT: u8 = 8;
const BK_SELF_NORMAL_ATK: u8 = 9;

#[derive(Clone, Copy)]
struct TimedBuff {
    id: u16,
    kind: u8,
    owner: u8, // 0..4, or 255 for shared
    elem: u8,
    value: f64,
    expires_at: f64,
}

impl Default for TimedBuff {
    fn default() -> Self {
        Self {
            id: 0,
            kind: 0,
            owner: 255,
            elem: ELEM_ALL,
            value: 0.0,
            expires_at: -1.0,
        }
    }
}

#[derive(Clone, Copy)]
struct StepCompact {
    slot: u8,
    kind: u8,
    phase: u8,
    round_idx: u8, // 0 = burst, 1..=6 = charge-N
    wait_tenths: u16,
}

#[derive(Clone, Copy)]
struct FastSimState {
    t: f64,
    sp: f64,
    ult_energy: [f64; 4],
    ult_max: [f64; 4],
    base_usp_in_charge: [f64; 4],
    combo_ready_at: [f64; 4],
    ult_cd_ready_at: [f64; 4],
    ult_casts: [u8; 4],

    sweetpie_hot_nature: u8,
    sweetpie_weapons_held: u8,
    sweetpie_weapons_field: u8,
    sweetpie_food_field: u8,
    sweetpie_honey_cd: f64,

    laevat_molten: u8,
    laevat_ult_until: f64,
    laevat_ignore_fire_until: f64,

    typhoea_rev: u8,
    typhoea_arrows: u8,

    avywen_lances: u8,
    avywen_strong_lance: bool,

    zhuang_swords: u8,
    zhuang_first_battle_done: bool,
    zhuang_ult_until: f64,
    zhuang_free_battle_ready: bool,

    tang_vortex: u8,
    tang_graphic_until: f64,
    tang_natural_wave_pending: bool,

    pograni_oaths: u8,
    mifu_stage: u8,
    minghe_enhanced: bool,
    endmin_crystal: bool,

    jue_prison_until: f64,
    jue_array_until: f64,
    jue_cluster_hits: u8,
    jue_p2_ready: bool,

    liino_singing_until: f64,
    liino_high_song_until: f64,
    liino_toggle_cd_until: f64,
    liino_refund_ready_until: f64,
    liino_yaoye_stacks: u8,

    jsspsi_ink_until: f64,
    jsspsi_ink_rate: f64,
    jsspsi_ink_pool: f64,
    jsspsi_settled_true_dmg: f64,
    jsspsi_stage: u8, // 0=normal, 1=qimo, 2=shoubi
    jsspsi_soul_active: bool,

    bounda_bomb_until: f64,
    bounda_slow_until: f64,

    camille_hunt_until: f64,
    camille_blood_stacks: u8,

    mimino_unit_until: f64,
    lifeng_combo_buff: bool,
    lastrite_infusion_until: f64,
    xaihi_crystal_charges: u8,
    yvonne_instant_heavy: bool,
    last_applied_spell_elem: u8,

    yuzhong_next_combo: [f64; 4],
    hongyuan_next_skill: [f64; 4],
    next_combo_stacks: [u8; 4],
    next_battle_stacks: [u8; 4],
    disaster_suit_used: [bool; 4],
    wind_stacks: [u8; 4],

    poise_current: f64,
    poise_max: f64,
    stagger_until: f64,
    immobilize_until: f64,
    armor_break_stacks: u8,
    fracture_until: f64,
    fracture_bonus: f64,
    inflict_elem: u8,
    inflict_stacks: u8,
    last_consumed_stacks: u8,
    burning_until: f64,
    burning_bonus: f64,
    conduct_until: f64,
    conduct_level: u8,
    conduct_bonus: f64,
    frozen_until: f64,
    corrupt_until: f64,
    corrupt_res_shred: f64,

    recent_events: u32,
    buffs: [TimedBuff; MAX_TIMED_BUFFS],
    buff_len: usize,

    total_damage: f64,
    burst_damage: f64,
    burst_duration: f64,
    heavy_count: u8,
}

struct SimSummary {
    total_damage: f64,
    burst_damage: f64,
    dps: f64,
    duration_seconds: f64,
    base_usp: [f64; 4],
    ult_max: [f64; 4],
    ult_casts: [u8; 4],
    steps: Vec<StepCompact>,
}

fn arts_anomaly_enhance(em: f64) -> f64 {
    if em <= 0.0 {
        0.0
    } else {
        (2.0 * em) / (em + 300.0)
    }
}

impl FastSimState {
    fn new(req: &CombatSolveRequest, panels: &[PanelSpec; 4], hot: bool) -> Self {
        let mut ult_energy = [0.0; 4];
        let mut ult_max = [100.0; 4];
        let mut ult_ready_count = [0u8; 4];
        for i in 0..req.slots.len().min(4) {
            let cap = panels[i]
                .effective_ult_cost
                .max(req.slots[i].ult_base_cost)
                .max(60.0);
            ult_max[i] = if panels[i].effective_ult_cost > 1.0 {
                panels[i].effective_ult_cost
            } else {
                cap
            };
            ult_energy[i] = if hot { ult_max[i] } else { 0.0 };
            let _ = &mut ult_ready_count;
        }
        let mut st = Self {
            t: 0.0,
            sp: if hot { 300.0 } else { 200.0 },
            ult_energy,
            ult_max,
            base_usp_in_charge: [0.0; 4],
            combo_ready_at: [0.0; 4],
            ult_cd_ready_at: [0.0; 4],
            ult_casts: [0; 4],
            sweetpie_hot_nature: 0,
            sweetpie_weapons_held: 3,
            sweetpie_weapons_field: 0,
            sweetpie_food_field: 0,
            sweetpie_honey_cd: 0.0,
            laevat_molten: 0,
            laevat_ult_until: 0.0,
            laevat_ignore_fire_until: 0.0,
            typhoea_rev: 4,
            typhoea_arrows: 0,
            avywen_lances: 0,
            avywen_strong_lance: false,
            zhuang_swords: 0,
            zhuang_first_battle_done: false,
            zhuang_ult_until: 0.0,
            zhuang_free_battle_ready: false,
            tang_vortex: 0,
            tang_graphic_until: 0.0,
            tang_natural_wave_pending: false,
            pograni_oaths: 0,
            mifu_stage: 1,
            minghe_enhanced: false,
            endmin_crystal: false,
            jue_prison_until: 0.0,
            jue_array_until: 0.0,
            jue_cluster_hits: 0,
            jue_p2_ready: false,
            liino_singing_until: 0.0,
            liino_high_song_until: 0.0,
            liino_toggle_cd_until: 0.0,
            liino_refund_ready_until: 0.0,
            liino_yaoye_stacks: 0,
            jsspsi_ink_until: 0.0,
            jsspsi_ink_rate: 0.13,
            jsspsi_ink_pool: 0.0,
            jsspsi_settled_true_dmg: 0.0,
            jsspsi_stage: 0,
            jsspsi_soul_active: false,
            bounda_bomb_until: 0.0,
            bounda_slow_until: 0.0,
            camille_hunt_until: 0.0,
            camille_blood_stacks: 0,
            mimino_unit_until: 0.0,
            lifeng_combo_buff: false,
            lastrite_infusion_until: 0.0,
            xaihi_crystal_charges: 0,
            yvonne_instant_heavy: false,
            last_applied_spell_elem: ELEM_NONE,
            yuzhong_next_combo: [0.0; 4],
            hongyuan_next_skill: [0.0; 4],
            next_combo_stacks: [0; 4],
            next_battle_stacks: [0; 4],
            disaster_suit_used: [false; 4],
            wind_stacks: [0; 4],
            poise_current: 0.0,
            poise_max: if req.target.poise > 0.0 {
                req.target.poise
            } else {
                65.0
            },
            stagger_until: 0.0,
            immobilize_until: 0.0,
            armor_break_stacks: 0,
            fracture_until: 0.0,
            fracture_bonus: 0.0,
            inflict_elem: ELEM_NONE,
            inflict_stacks: 0,
            last_consumed_stacks: 1,
            burning_until: 0.0,
            burning_bonus: 0.0,
            conduct_until: 0.0,
            conduct_level: 0,
            conduct_bonus: 0.0,
            frozen_until: 0.0,
            corrupt_until: 0.0,
            corrupt_res_shred: 0.0,
            recent_events: 0,
            buffs: [TimedBuff::default(); MAX_TIMED_BUFFS],
            buff_len: 0,
            total_damage: 0.0,
            burst_damage: 0.0,
            burst_duration: 0.0,
            heavy_count: 0,
        };
        for i in 0..req.slots.len().min(4) {
            let p = &panels[i];
            if p.wpn_code == WPN_YAOWANG && p.wpn_vals[0] > 0.0 {
                st.upsert_buff(TimedBuff {
                    id: 9020,
                    kind: BK_TEAM_DMG,
                    owner: 255,
                    elem: ELEM_ALL,
                    value: p.wpn_vals[0],
                    expires_at: 20.0,
                });
                if p.wpn_vals[1] > 0.0 {
                    for ally in 0..req.slots.len().min(4) {
                        st.upsert_buff(TimedBuff {
                            id: 9030 + ally as u16,
                            kind: BK_SELF_ARTS,
                            owner: ally as u8,
                            elem: ELEM_ALL,
                            value: p.wpn_vals[1],
                            expires_at: 20.0,
                        });
                    }
                }
                break;
            }
        }
        st
    }

    #[inline]
    fn upsert_buff(&mut self, buff: TimedBuff) {
        for i in 0..self.buff_len {
            if self.buffs[i].id == buff.id {
                self.buffs[i] = buff;
                return;
            }
        }
        // Reclaim expired slot first
        for i in 0..self.buff_len {
            if self.buffs[i].expires_at <= self.t {
                self.buffs[i] = buff;
                return;
            }
        }
        if self.buff_len < MAX_TIMED_BUFFS {
            self.buffs[self.buff_len] = buff;
            self.buff_len += 1;
        } else {
            // Overwrite soonest expiring slot
            let mut min_idx = 0;
            let mut min_exp = self.buffs[0].expires_at;
            for i in 1..MAX_TIMED_BUFFS {
                if self.buffs[i].expires_at < min_exp {
                    min_exp = self.buffs[i].expires_at;
                    min_idx = i;
                }
            }
            self.buffs[min_idx] = buff;
        }
    }

    #[inline]
    fn find_buff_val(&self, id: u16) -> f64 {
        for i in 0..self.buff_len {
            let b = &self.buffs[i];
            if b.id == id && b.expires_at > self.t {
                return b.value;
            }
        }
        0.0
    }

    #[inline]
    fn has_active_buff(&self, id: u16) -> bool {
        for i in 0..self.buff_len {
            let b = &self.buffs[i];
            if b.id == id && b.expires_at > self.t {
                return true;
            }
        }
        false
    }

    #[inline]
    fn has_phys_vuln(&self) -> bool {
        for i in 0..self.buff_len {
            let b = &self.buffs[i];
            if b.kind == BK_ENEMY_VULN
                && b.expires_at > self.t
                && (b.elem == ELEM_PHYSICAL || b.elem == ELEM_ALL)
            {
                return true;
            }
        }
        false
    }

    #[inline]
    fn runtime_arts_intensity(&self, slot_idx: usize, panel: &PanelSpec) -> f64 {
        let mut em = panel.arts_intensity;
        for i in 0..self.buff_len {
            let b = &self.buffs[i];
            if b.kind == BK_SELF_ARTS && b.owner == slot_idx as u8 && b.expires_at > self.t {
                em += b.value;
            }
        }
        em
    }

    #[inline]
    fn settle_expired_ink(&mut self, force: bool) -> f64 {
        if self.jsspsi_ink_until > 0.0 && (force || self.t >= self.jsspsi_ink_until - 1e-6) {
            let d = self.jsspsi_ink_pool;
            self.jsspsi_ink_pool = 0.0;
            self.jsspsi_ink_until = 0.0;
            self.jsspsi_stage = 0;
            self.jsspsi_soul_active = false;
            return d;
        }
        0.0
    }

    #[inline]
    fn advance_time(&mut self, dt: f64, zhuang_slot: Option<usize>) {
        if dt <= 0.0 {
            return;
        }
        if self.zhuang_ult_until > self.t {
            if let Some(zs) = zhuang_slot {
                if self.combo_ready_at[zs] > self.t {
                    self.combo_ready_at[zs] = (self.combo_ready_at[zs] - dt * 3.0).max(self.t);
                }
            }
        }
        self.t = ((self.t + dt) * 100.0).round() / 100.0;
        self.sp = (self.sp + dt * SP_NATURAL_REGEN_PER_SEC).min(300.0);
    }

    #[inline]
    fn trigger_changxi(&mut self, panel: &PanelSpec) {
        if panel.suit_code == SUIT_USP02 {
            self.upsert_buff(TimedBuff {
                id: 9001,
                kind: BK_TEAM_DMG,
                owner: 255,
                elem: ELEM_ALL,
                value: if panel.suit_val1 > 0.0 {
                    panel.suit_val1
                } else {
                    0.16
                },
                expires_at: self.t
                    + if panel.suit_dur > 0.0 {
                        panel.suit_dur
                    } else {
                        15.0
                    },
            });
        }
    }

    #[inline]
    fn add_sp(&mut self, amount: f64, slot_idx: usize, panel: &PanelSpec) {
        if amount <= 0.0 {
            return;
        }
        self.sp = (self.sp + amount).min(300.0);
        if panel.suit_code == SUIT_ATB01 {
            self.upsert_buff(TimedBuff {
                id: 9002,
                kind: BK_TEAM_DMG,
                owner: 255,
                elem: ELEM_ALL,
                value: if panel.suit_val1 > 0.0 {
                    panel.suit_val1
                } else {
                    0.16
                },
                expires_at: self.t + 15.0,
            });
        }
        match panel.wpn_code {
            WPN_SWEETDEAL => {
                let step = panel.wpn_vals[0];
                if step > 0.0 {
                    let max_v = step * 3.0;
                    let prev = self.find_buff_val(9010);
                    self.upsert_buff(TimedBuff {
                        id: 9010,
                        kind: BK_TEAM_ATK,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: (prev + step).min(max_v),
                        expires_at: self.t + 30.0,
                    });
                }
            }
            WPN_METEOR => {
                if panel.wpn_vals[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 9011,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: panel.wpn_vals[1],
                        expires_at: self.t + 20.0,
                    });
                }
            }
            WPN_DUHONG => {
                if panel.wpn_vals[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 9012,
                        kind: BK_TEAM_ATK,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: panel.wpn_vals[0],
                        expires_at: self.t + 20.0,
                    });
                }
            }
            WPN_RERONG => {
                let step = panel.wpn_vals[0];
                if step > 0.0 {
                    let prev = self.find_buff_val(9014);
                    self.upsert_buff(TimedBuff {
                        id: 9014,
                        kind: BK_TEAM_ATK,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: (prev + step).min(step * 2.0),
                        expires_at: self.t + 20.0,
                    });
                }
            }
            WPN_BUZHIGUI => {
                if panel.wpn_vals[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 9100 + slot_idx as u16,
                        kind: BK_SELF_DMG,
                        owner: slot_idx as u8,
                        elem: ELEM_PHYSICAL,
                        value: panel.wpn_vals[0] * 3.0,
                        expires_at: self.t + 30.0,
                    });
                }
                if panel.wpn_vals[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 9013,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_PHYSICAL,
                        value: panel.wpn_vals[1] * 3.0,
                        expires_at: self.t + 30.0,
                    });
                }
            }
            _ => {}
        }
    }

    #[inline]
    fn is_in_enhancement_lock(&self, op_code: u8) -> bool {
        (op_code == OP_LIINO && self.liino_high_song_until > self.t)
            || (op_code == OP_LAEVAT && self.laevat_ult_until > self.t)
            || (op_code == OP_ZHUANG && self.zhuang_ult_until > self.t)
    }

    #[inline]
    fn add_ult_energy(
        &mut self,
        slot_idx: usize,
        op_code: u8,
        base_usp: f64,
        panel: &PanelSpec,
        in_charge_axis: bool,
        is_primary_carry: bool,
    ) {
        if base_usp <= 0.0 || self.is_in_enhancement_lock(op_code) {
            return;
        }
        let cur = self.ult_energy[slot_idx];
        let cap = self.ult_max[slot_idx];
        if self.ult_cd_ready_at[slot_idx] == 0.0
            && (!is_primary_carry || in_charge_axis || cur < cap - 1e-6)
        {
            self.base_usp_in_charge[slot_idx] += base_usp;
        }
        self.ult_energy[slot_idx] = (cur + base_usp * panel.ult_charge_eff).min(cap);
    }

    #[inline]
    fn distribute_team_sp_charge(
        &mut self,
        net_sp: f64,
        req: &CombatSolveRequest,
        panels: &[PanelSpec; 4],
        triggered_battle: bool,
        in_charge_axis: bool,
    ) {
        let n = req.slots.len().min(4);
        if net_sp > 0.0 {
            let base_team = (net_sp / 100.0) * 6.5;
            for i in 0..n {
                if req.slots[i].op_code == OP_LASTRITE {
                    continue;
                }
                self.add_ult_energy(
                    i,
                    req.slots[i].op_code,
                    base_team,
                    &panels[i],
                    in_charge_axis,
                    i == req.primary_carry_slot,
                );
            }
        }
        if triggered_battle {
            for i in 0..n {
                if panels[i].suit_code == SUIT_ATK02 {
                    self.next_combo_stacks[i] = (self.next_combo_stacks[i] + 1).min(3);
                }
            }
        }
    }

    #[inline]
    fn add_poise(&mut self, raw_poise: f64, panel: &PanelSpec, has_sweetpie: bool) {
        if raw_poise <= 0.0 || self.stagger_until > self.t {
            return;
        }
        self.poise_current += raw_poise * (1.0 + panel.poise_bonus);
        if self.poise_current >= self.poise_max {
            self.poise_current = 0.0;
            self.stagger_until = self.t + 8.0;
            if has_sweetpie && self.sweetpie_honey_cd <= self.t {
                self.sweetpie_food_field += 1;
                self.sweetpie_honey_cd = self.t + 20.0;
            }
        }
    }

    fn compute_damage(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        hit_elem: u8,
        skill_mult: f64,
        skill_kind: u8, // 0=attack, 1=battle, 2=combo, 3=ult, 4=reaction
        is_reaction: bool,
        extra_crit_dmg: f64,
        extra_dmg_bonus: f64,
        consume_combo_buff: bool,
    ) -> f64 {
        let now = self.t;
        let is_spell = hit_elem != ELEM_PHYSICAL;

        let mut runtime_atk_pct = panel.permanent_atk_pct;
        let mut extra_crit_rate = 0.0;
        let mut dmg_bonus = panel.elem_dmg_bonus[hit_elem as usize] + panel.all_dmg_bonus + extra_dmg_bonus;
        if is_spell {
            dmg_bonus += panel.spell_dmg_bonus;
        }
        if op.op_code == OP_BOUNDA && self.bounda_slow_until > now {
            dmg_bonus += 0.2;
        }
        if op.op_code == OP_CHEN && op.potential >= 1 {
            dmg_bonus += 0.1;
        }
        if !is_reaction {
            if skill_kind == 0 {
                dmg_bonus += panel.normal_atk_bonus;
            } else {
                dmg_bonus += panel.all_skill_bonus;
                match skill_kind {
                    1 => dmg_bonus += panel.battle_dmg_bonus,
                    2 => dmg_bonus += panel.combo_dmg_bonus,
                    3 => dmg_bonus += panel.ult_dmg_bonus,
                    _ => {}
                }
            }
        }

        let mut amp = 0.0;
        let mut vuln = 0.0;
        let mut cryst_vuln = 0.0;
        let mut shred = 0.0;

        for i in 0..self.buff_len {
            let b = &self.buffs[i];
            if b.expires_at <= now {
                continue;
            }
            let elem_match = b.elem == ELEM_ALL
                || (b.elem == ELEM_SPELL && is_spell)
                || b.elem == hit_elem;
            match b.kind {
                BK_SELF_ATK => {
                    if b.owner == slot_idx as u8 {
                        runtime_atk_pct += b.value;
                    }
                }
                BK_TEAM_ATK => runtime_atk_pct += b.value,
                BK_SELF_CRIT => {
                    if b.owner == slot_idx as u8 {
                        extra_crit_rate += b.value;
                    }
                }
                BK_SELF_DMG => {
                    if b.owner == slot_idx as u8 && elem_match {
                        dmg_bonus += b.value;
                    }
                }
                BK_SELF_NORMAL_ATK => {
                    if b.owner == slot_idx as u8 && skill_kind == 0 && !is_reaction {
                        dmg_bonus += b.value;
                    }
                }
                BK_TEAM_DMG => {
                    if elem_match {
                        dmg_bonus += b.value;
                    }
                }
                BK_TEAM_AMP => {
                    if (b.owner == 255 || b.owner == slot_idx as u8) && elem_match {
                        amp += b.value;
                    }
                }
                BK_ENEMY_VULN => {
                    if elem_match {
                        vuln += b.value;
                        if b.elem == ELEM_CRYST {
                            cryst_vuln += b.value;
                        }
                    }
                }
                BK_ENEMY_RES => {
                    if b.elem == ELEM_ALL || b.elem == hit_elem {
                        shred += b.value;
                    }
                }
                _ => {}
            }
        }

        if skill_kind == 2 && self.next_combo_stacks[slot_idx] > 0 {
            dmg_bonus += 0.2 * (self.next_combo_stacks[slot_idx] as f64);
            self.next_combo_stacks[slot_idx] = 0;
        }
        if skill_kind == 1 && self.next_battle_stacks[slot_idx] > 0 {
            dmg_bonus += 0.3 * (self.next_battle_stacks[slot_idx] as f64);
            self.next_battle_stacks[slot_idx] = 0;
        }
        if skill_kind == 2 && self.yuzhong_next_combo[slot_idx] > 0.0 {
            dmg_bonus += self.yuzhong_next_combo[slot_idx];
            self.yuzhong_next_combo[slot_idx] = 0.0;
        }
        if (skill_kind == 1 || skill_kind == 3)
            && hit_elem == ELEM_PHYSICAL
            && self.hongyuan_next_skill[slot_idx] > 0.0
        {
            dmg_bonus += self.hongyuan_next_skill[slot_idx];
            self.hongyuan_next_skill[slot_idx] = 0.0;
        }
        if consume_combo_buff && self.lifeng_combo_buff && (skill_kind == 1 || skill_kind == 3) {
            dmg_bonus += if skill_kind == 1 { 0.3 } else { 0.2 };
            self.lifeng_combo_buff = false;
        }

        if op.op_code == OP_LASTRITE && skill_kind == 3 && hit_elem == ELEM_CRYST && cryst_vuln > 0.0
        {
            vuln += cryst_vuln * 0.5;
        }

        let mut status_taken = 0.0;
        if hit_elem == ELEM_PHYSICAL && self.fracture_until > now {
            status_taken += self.fracture_bonus;
        }
        if is_spell && self.conduct_until > now {
            status_taken += self.conduct_bonus;
        }
        if hit_elem == ELEM_FIRE && self.burning_until > now {
            status_taken += self.burning_bonus;
        }

        if self.corrupt_until > now && self.corrupt_res_shred > 0.0 {
            shred += self.corrupt_res_shred;
        }
        if op.op_code == OP_LAEVAT && hit_elem == ELEM_FIRE && self.laevat_ignore_fire_until > now {
            shred += 20.0;
        }
        if op.op_code == OP_ZHUANG
            && hit_elem == ELEM_PULSE
            && op.potential >= 5
            && self.zhuang_ult_until > now
        {
            shred += 15.0;
        }

        let runtime_atk = (panel.base_atk_total * (1.0 + runtime_atk_pct) + panel.flat_atk)
            * (1.0 + panel.ability_atk_scalar);
        let level_coeff = if is_reaction {
            if is_spell {
                1.0 + (op.level as f64 - 1.0) / 196.0
            } else {
                1.0 + (op.level as f64 - 1.0) / 392.0
            }
        } else {
            1.0
        };
        let arts_mult = if is_reaction {
            1.0 + self.runtime_arts_intensity(slot_idx, panel) / 100.0
        } else {
            1.0
        };
        let c_rate = (panel.crit_rate + extra_crit_rate).clamp(0.0, 1.0);
        let crit_mult = 1.0 + c_rate * (panel.crit_dmg + extra_crit_dmg);
        let dmg_bonus_mult = 1.0 + dmg_bonus;
        let amp_mult = 1.0 + amp;
        let vuln_mult = (1.0 + vuln) * (1.0 + status_taken);
        let stagger_mult = if self.stagger_until > now {
            1.3 + panel.broken_dmg_bonus
        } else {
            1.0
        };
        let def_mult = 100.0 / (100.0 + req.target.def.max(0.0));
        let eff_res = (req.target.res[hit_elem as usize] - shred).min(req.max_resistance);
        let res_mult = (1.0 - eff_res / 100.0).max(0.1);

        let expected = runtime_atk
            * skill_mult
            * level_coeff
            * arts_mult
            * crit_mult
            * dmg_bonus_mult
            * amp_mult
            * vuln_mult
            * stagger_mult
            * def_mult
            * res_mult;

        if self.jsspsi_ink_until > now && self.jsspsi_ink_rate > 0.0 {
            self.jsspsi_ink_pool += expected * self.jsspsi_ink_rate;
        }
        expected
    }

    fn apply_weapon_and_suit_on_cast(&mut self, slot_idx: usize, panel: &PanelSpec, kind: u8) {
        // kind: 1=battle, 2=combo, 3=ult
        let now = self.t;
        let s = slot_idx as u8;
        let w = &panel.wpn_vals;
        match panel.wpn_code {
            WPN_JET => {
                if kind == 1 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 100 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_SPELL,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
                if kind == 2 && w[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 110 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_SPELL,
                        value: w[1],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_YAOYE => {
                if w[0] > 0.0 {
                    self.liino_yaoye_stacks = (self.liino_yaoye_stacks + 1).min(4);
                    self.upsert_buff(TimedBuff {
                        id: 120,
                        kind: BK_TEAM_ATK,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: w[0] * (self.liino_yaoye_stacks as f64),
                        expires_at: now + 20.0,
                    });
                }
            }
            WPN_GOLDEN_AGE => {
                if kind == 2 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 130,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[0],
                        expires_at: now + 20.0,
                    });
                }
            }
            WPN_HANYE => {
                if kind == 1 {
                    if w[0] > 0.0 {
                        self.upsert_buff(TimedBuff {
                            id: 140 + s as u16,
                            kind: BK_SELF_ARTS,
                            owner: s,
                            elem: ELEM_ALL,
                            value: w[0],
                            expires_at: now + 15.0,
                        });
                    }
                    self.wind_stacks[slot_idx] = 4;
                }
            }
            WPN_SUZHEN => {
                if !panel.stance_is_will {
                    if (kind == 1 || kind == 3) && w[0] > 0.0 {
                        self.upsert_buff(TimedBuff {
                            id: 150 + s as u16,
                            kind: BK_SELF_DMG,
                            owner: s,
                            elem: ELEM_SPELL,
                            value: w[0],
                            expires_at: now + 20.0,
                        });
                    }
                    if kind == 2 && w[1] > 0.0 {
                        self.upsert_buff(TimedBuff {
                            id: 160 + s as u16,
                            kind: BK_SELF_ATK,
                            owner: s,
                            elem: ELEM_ALL,
                            value: w[1],
                            expires_at: now + 20.0,
                        });
                    }
                } else if (kind == 2 || kind == 3) && w[3] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 170,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[2] + w[3],
                        expires_at: now + 25.0,
                    });
                }
            }
            WPN_LIANJIEDIAN => {
                if kind == 2 {
                    if w[0] > 0.0 {
                        self.upsert_buff(TimedBuff {
                            id: 180 + s as u16,
                            kind: BK_SELF_ATK,
                            owner: s,
                            elem: ELEM_ALL,
                            value: w[0] * 2.0,
                            expires_at: now + 20.0,
                        });
                    }
                    if w[1] > 0.0 {
                        self.upsert_buff(TimedBuff {
                            id: 190,
                            kind: BK_TEAM_ATK,
                            owner: 255,
                            elem: ELEM_ALL,
                            value: w[1] * 2.0,
                            expires_at: now + 20.0,
                        });
                    }
                }
            }
            WPN_YIWANG => {
                if kind == 3 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 200 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_SPELL,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
                if kind == 2 && w[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 210 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_SPELL,
                        value: w[1],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_YUZHONG => {
                if kind == 1 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 220,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: w[0],
                        expires_at: now + 30.0,
                    });
                }
                if (kind == 1 || kind == 3) && w[1] > 0.0 {
                    self.yuzhong_next_combo[slot_idx] = w[1];
                }
            }
            WPN_HELAFENGE => {
                if kind == 1 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 230 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_CRYST,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
                if kind == 2 && w[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 240 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_CRYST,
                        value: w[1],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_LUOCAO => {
                if (kind == 1 || kind == 3) && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 250 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_CRYST,
                        value: w[0],
                        expires_at: now + 20.0,
                    });
                }
                if (kind == 1 || kind == 3) && w[1] > 0.0 && (self.tang_vortex > 0 || kind == 3) {
                    self.upsert_buff(TimedBuff {
                        id: 260,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[1],
                        expires_at: now + 20.0,
                    });
                }
            }
            WPN_GUZHOU => {
                if kind == 1 && w[0] > 0.0 {
                    let prev = self.find_buff_val(270 + s as u16);
                    self.upsert_buff(TimedBuff {
                        id: 270 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_PULSE,
                        value: (prev + w[0]).min(w[0] * 2.0),
                        expires_at: now + 20.0,
                    });
                }
                if kind == 3 && w[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 280 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_PULSE,
                        value: w[1],
                        expires_at: now + 25.0,
                    });
                }
            }
            WPN_RONGZHU => {
                if kind == 3 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 290 + s as u16,
                        kind: BK_SELF_NORMAL_ATK,
                        owner: s,
                        elem: ELEM_FIRE,
                        value: w[0],
                        expires_at: now + 20.0,
                    });
                }
            }
            WPN_HONGYUAN => {
                if kind == 2 && w[0] > 0.0 {
                    self.hongyuan_next_skill[slot_idx] = w[0];
                }
            }
            WPN_SHIMING => {
                if kind == 2 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 300,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[0] + w[1],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_CANGMING => {
                if kind == 1 && w[0] > 0.0 && self.corrupt_until > now {
                    self.upsert_buff(TimedBuff {
                        id: 310,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[0],
                        expires_at: now + 25.0,
                    });
                }
            }
            WPN_MINGRI => {
                if (kind == 1 || kind == 2 || kind == 3) && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 320,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: w[0],
                        expires_at: now + 20.0,
                    });
                }
            }
            WPN_ZHULIN => {
                if kind == 1
                    && w[0] > 0.0
                    && self.inflict_elem == ELEM_CRYST
                    && self.inflict_stacks > 0
                {
                    self.upsert_buff(TimedBuff {
                        id: 325,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_CRYST,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_GEN_COMBO_ATK => {
                if kind == 2 && w[0] > 0.0 && w[0] < 2.0 {
                    self.upsert_buff(TimedBuff {
                        id: 330 + s as u16,
                        kind: BK_SELF_ATK,
                        owner: s,
                        elem: ELEM_ALL,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_GEN_PHY_STACK => {
                if (kind == 1 || kind == 2) && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 340 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_PHYSICAL,
                        value: w[0] * 2.0,
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_GEN_BATTLE_CRYST => {
                if kind == 1 && w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 350 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_CRYST,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
            }
            _ => {}
        }

        match panel.suit_code {
            SUIT_ATK01 => {
                if panel.suit_val1 > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 400 + (s as u16) * 4 + kind as u16,
                        kind: BK_SELF_ATK,
                        owner: s,
                        elem: ELEM_ALL,
                        value: panel.suit_val1,
                        expires_at: now + 15.0,
                    });
                }
            }
            SUIT_COMBO_CD01 => {
                if kind == 2 && panel.suit_val1 > 0.0 {
                    let prev = self.find_buff_val(430 + s as u16);
                    self.upsert_buff(TimedBuff {
                        id: 430 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_ALL,
                        value: (prev + panel.suit_val1).min(panel.suit_val1 * 2.0),
                        expires_at: now + 15.0,
                    });
                }
            }
            SUIT_ATTRI01 => {
                if kind == 2 {
                    self.next_battle_stacks[slot_idx] = (self.next_battle_stacks[slot_idx] + 1).min(2);
                }
            }
            _ => {}
        }
    }

    fn apply_arts_burst_wpn(&mut self, slot_idx: usize, panel: &PanelSpec, is_nat: bool) {
        let now = self.t;
        let s = slot_idx as u8;
        let w = &panel.wpn_vals;
        match panel.wpn_code {
            WPN_SWEETDEAL => {
                if w[1] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 500,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[1],
                        expires_at: now + 15.0,
                    });
                }
            }
            WPN_METEOR => {
                if is_nat && w[2] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 510 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_NATURAL,
                        value: w[2],
                        expires_at: now + 20.0,
                    });
                }
            }
            WPN_HANYE => {
                if self.wind_stacks[slot_idx] > 0 {
                    self.wind_stacks[slot_idx] -= 1;
                    let step = if w[1] > 0.0 { w[1] } else { 0.08 };
                    let prev = self.find_buff_val(520 + s as u16);
                    self.upsert_buff(TimedBuff {
                        id: 520 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_SPELL,
                        value: (prev + step).min(step * 4.0),
                        expires_at: now + 30.0,
                    });
                }
            }
            WPN_KUNAN => {
                if w[0] > 0.0 {
                    let step = w[0];
                    let max_b = step * 4.0;
                    let prev = self.find_buff_val(530 + s as u16);
                    let cur_b = (prev + step).min(max_b);
                    let extra = if cur_b >= max_b - 1e-4 { w[1] } else { 0.0 };
                    self.upsert_buff(TimedBuff {
                        id: 530 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_NATURAL,
                        value: cur_b + extra,
                        expires_at: now + 25.0,
                    });
                }
            }
            WPN_BAOPO => {
                if w[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 540,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: w[0],
                        expires_at: now + 15.0,
                    });
                }
            }
            _ => {}
        }
    }

    fn trigger_forced_anomaly(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        anomaly: u8, // 0=burning, 1=conduct, 2=frozen, 3=corrupt, 4=natural_burst
        dur_sec: f64,
        enh_rate: f64,
    ) -> f64 {
        let now = self.t;
        let s = slot_idx as u8;
        let em = self.runtime_arts_intensity(slot_idx, panel);
        let enh = arts_anomaly_enhance(em);

        if anomaly == 4 {
            self.recent_events |= EV_SPELL_BURST | EV_NATURAL_BURST;
            self.typhoea_rev = (self.typhoea_rev + 1).min(8);
            self.apply_arts_burst_wpn(slot_idx, panel, true);
            if panel.suit_code == SUIT_SPELLBURST {
                let prev = self.find_buff_val(600 + s as u16);
                self.upsert_buff(TimedBuff {
                    id: 600 + s as u16,
                    kind: BK_SELF_ARTS,
                    owner: s,
                    elem: ELEM_ALL,
                    value: (prev + 16.0).min(48.0),
                    expires_at: now + 20.0,
                });
            }
            let mult = if op.op_code == OP_TYPHOEA && self.typhoea_arrows > 0 {
                1.6 * 1.3 * enh_rate
            } else {
                1.6 * enh_rate
            };
            return self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_NATURAL,
                mult,
                4,
                true,
                0.0,
                0.0,
                false,
            );
        }

        self.recent_events |= EV_SPELL_STATUS;
        match anomaly {
            0 => {
                self.burning_until = self.burning_until.max(now + dur_sec);
                self.burning_bonus = 0.12 * (1.0 + enh);
                self.recent_events |= EV_BURNING;
                if panel.suit_code == SUIT_FIRE_NATR01 {
                    self.upsert_buff(TimedBuff {
                        id: 610 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_FIRE,
                        value: 0.5,
                        expires_at: now + 10.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 620 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_NATURAL,
                        value: 0.5,
                        expires_at: now + 10.0,
                    });
                }
                self.compute_damage(slot_idx, op, panel, req, ELEM_FIRE, 2.2, 4, true, 0.0, 0.0, false)
            }
            1 => {
                self.conduct_level = if self.conduct_until > now {
                    (self.conduct_level + 1).min(4)
                } else {
                    1
                };
                self.conduct_until = self.conduct_until.max(now + dur_sec);
                self.conduct_bonus = (0.12 + 0.04 * (self.conduct_level as f64 - 1.0)) * (1.0 + enh);
                self.recent_events |= EV_CONDUCT;
                if op.op_code == OP_PERLICA && op.potential >= 3 {
                    let prev = self.find_buff_val(630 + s as u16);
                    self.upsert_buff(TimedBuff {
                        id: 630 + s as u16,
                        kind: BK_SELF_ATK,
                        owner: s,
                        elem: ELEM_ALL,
                        value: (prev + 0.2).min(0.4),
                        expires_at: now + 5.0,
                    });
                }
                if panel.suit_code == SUIT_PULSE_CRYST01 {
                    self.upsert_buff(TimedBuff {
                        id: 640 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_PULSE,
                        value: 0.5,
                        expires_at: now + 10.0,
                    });
                }
                if panel.wpn_code == WPN_MISHIHUANGYE && panel.wpn_vals[0] > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 645,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_PHYSICAL,
                        value: panel.wpn_vals[0],
                        expires_at: now + 15.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 646,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_PULSE,
                        value: panel.wpn_vals[0],
                        expires_at: now + 15.0,
                    });
                }
                self.compute_damage(slot_idx, op, panel, req, ELEM_PULSE, 1.4, 4, true, 0.0, 0.0, false)
            }
            2 => {
                self.frozen_until = self.frozen_until.max(now + 6.0);
                self.recent_events |= EV_FROZEN | EV_CC_CONTROL;
                if panel.suit_code == SUIT_PULSE_CRYST01 {
                    self.upsert_buff(TimedBuff {
                        id: 650 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_CRYST,
                        value: 0.5,
                        expires_at: now + 10.0,
                    });
                }
                self.compute_damage(slot_idx, op, panel, req, ELEM_CRYST, 1.5, 4, true, 0.0, 0.0, false)
            }
            _ => {
                let extra_dur = if op.op_code == OP_JUE { 10.0 } else { 0.0 };
                let shred_m = if op.op_code == OP_JUE { 1.1 } else { 1.0 };
                self.corrupt_until = self.corrupt_until.max(now + dur_sec + extra_dur);
                self.corrupt_res_shred = self
                    .corrupt_res_shred
                    .max((12.0 * (1.0 + enh) * shred_m).round());
                self.recent_events |= EV_CORRUPT;
                if panel.suit_code == SUIT_FIRE_NATR01 {
                    self.upsert_buff(TimedBuff {
                        id: 620 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_NATURAL,
                        value: 0.5,
                        expires_at: now + 10.0,
                    });
                }
                self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    ELEM_NATURAL,
                    1.4,
                    4,
                    true,
                    0.0,
                    0.0,
                    false,
                )
            }
        }
    }

    fn apply_arts_infliction(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        elem: u8,
    ) -> f64 {
        let now = self.t;
        let s = slot_idx as u8;
        self.last_applied_spell_elem = elem;
        self.recent_events |= EV_SPELL_INFLICT;
        match elem {
            ELEM_FIRE => self.recent_events |= EV_FIRE_INFLICT,
            ELEM_PULSE => self.recent_events |= EV_PULSE_INFLICT,
            ELEM_CRYST => self.recent_events |= EV_CRYST_INFLICT,
            ELEM_NATURAL => self.recent_events |= EV_NATURAL_INFLICT,
            _ => {}
        }

        if self.inflict_elem == ELEM_NONE || self.inflict_stacks == 0 {
            self.inflict_elem = elem;
            self.inflict_stacks = 1;
            return 0.0;
        }
        if self.inflict_elem == elem {
            self.inflict_stacks = (self.inflict_stacks + 1).min(4);
            self.recent_events |= EV_SPELL_BURST;
            if elem == ELEM_NATURAL {
                self.recent_events |= EV_NATURAL_BURST;
                self.typhoea_rev = (self.typhoea_rev + 1).min(8);
            }
            self.apply_arts_burst_wpn(slot_idx, panel, elem == ELEM_NATURAL);
            if panel.suit_code == SUIT_BURST01 && self.inflict_stacks >= 2 {
                self.upsert_buff(TimedBuff {
                    id: 660 + s as u16,
                    kind: BK_SELF_DMG,
                    owner: s,
                    elem: ELEM_SPELL,
                    value: if panel.suit_val2 > 0.0 {
                        panel.suit_val2
                    } else {
                        0.35
                    },
                    expires_at: now + 15.0,
                });
            }
            if panel.suit_code == SUIT_SPELLBURST && (elem == ELEM_NATURAL || elem == ELEM_CRYST) {
                let prev = self.find_buff_val(600 + s as u16);
                self.upsert_buff(TimedBuff {
                    id: 600 + s as u16,
                    kind: BK_SELF_ARTS,
                    owner: s,
                    elem: ELEM_ALL,
                    value: (prev + 16.0).min(48.0),
                    expires_at: now + 20.0,
                });
            }
            return self.compute_damage(slot_idx, op, panel, req, elem, 1.6, 4, true, 0.0, 0.0, false);
        }

        let prev_elem = self.inflict_elem;
        self.last_consumed_stacks = self.inflict_stacks;
        self.inflict_elem = ELEM_NONE;
        self.inflict_stacks = 0;
        self.recent_events |= EV_CONSUME;
        if prev_elem == ELEM_FIRE {
            self.recent_events |= EV_FIRE_CONSUMED;
        }
        if prev_elem == ELEM_CRYST {
            self.recent_events |= EV_CRYST_CONSUMED;
        }
        match elem {
            ELEM_FIRE => self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 10.0, 1.0),
            ELEM_PULSE => self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0),
            ELEM_CRYST => self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0),
            _ => self.trigger_forced_anomaly(slot_idx, op, panel, req, 3, 12.0, 1.0),
        }
    }

    fn apply_phys_anomaly(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        kind: u8, // 0=stack, 1=crush, 2=fracture
        applied_cc: bool,
    ) -> f64 {
        let now = self.t;
        let s = slot_idx as u8;
        let enh = arts_anomaly_enhance(self.runtime_arts_intensity(slot_idx, panel));
        if applied_cc {
            self.recent_events |= EV_CC_CONTROL;
        }

        let mut shatter = 0.0;
        if self.frozen_until > now {
            self.frozen_until = 0.0;
            self.recent_events |= EV_CONSUME;
            shatter = self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_PHYSICAL,
                2.4,
                4,
                true,
                0.0,
                0.0,
                false,
            );
        }
        if self.endmin_crystal {
            self.endmin_crystal = false;
            self.recent_events |= EV_CONSUME;
        }

        if kind == 0 {
            self.armor_break_stacks = (self.armor_break_stacks + 1).min(4);
            self.recent_events |= EV_NOGUARD;
            if panel.suit_code == SUIT_POISE01 {
                let bonus = 0.08 * (self.armor_break_stacks as f64)
                    + if self.armor_break_stacks >= 4 {
                        0.16
                    } else {
                        0.0
                    };
                self.upsert_buff(TimedBuff {
                    id: 670 + s as u16,
                    kind: BK_SELF_DMG,
                    owner: s,
                    elem: ELEM_PHYSICAL,
                    value: bonus,
                    expires_at: now + 15.0,
                });
            }
            return shatter;
        }

        let consumed = self.armor_break_stacks.max(1);
        self.armor_break_stacks = 0;
        self.recent_events |= EV_CONSUME_NOGUARD | EV_CONSUME;

        if panel.suit_code == SUIT_CRUSH_FRACTURE {
            let has_sp = self.stagger_until > now || self.endmin_crystal || self.has_phys_vuln();
            self.upsert_buff(TimedBuff {
                id: 680 + s as u16,
                kind: BK_SELF_DMG,
                owner: s,
                elem: ELEM_PHYSICAL,
                value: 0.06 * (consumed as f64) * if has_sp { 1.5 } else { 1.0 },
                expires_at: now + 20.0,
            });
        }

        if kind == 2 {
            self.fracture_until = now + 15.0;
            self.fracture_bonus = (0.12 + 0.04 * (consumed as f64 - 1.0)) * (1.0 + enh);
            return shatter
                + self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    ELEM_PHYSICAL,
                    0.5 * (1.0 + consumed as f64),
                    4,
                    true,
                    0.0,
                    0.0,
                    false,
                );
        }

        let crush_m =
            1.5 * (1.0 + consumed as f64) * if op.op_code == OP_DAPAN { 1.2 } else { 1.0 };
        shatter
            + self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_PHYSICAL,
                crush_m,
                4,
                true,
                0.0,
                0.0,
                false,
            )
    }

    fn check_combo_ready(
        &self,
        slot_idx: usize,
        req: &CombatSolveRequest,
        panels: &[PanelSpec; 4],
    ) -> bool {
        if self.combo_ready_at[slot_idx] > self.t + 0.01 {
            return false;
        }
        let op = &req.slots[slot_idx];
        let ev = self.recent_events;
        match op.op_code {
            OP_ENDMIN => (ev & EV_OTHER_COMBO) != 0,
            OP_SWEETPIE => {
                self.sweetpie_weapons_held > 0
                    && (ev & (EV_NATURAL_INFLICT | EV_SPELL_BURST)) != 0
            }
            OP_TYPHOEA => self.typhoea_rev >= 8,
            OP_JUE => {
                let is_will = panels[slot_idx].stance_is_will;
                if (ev & EV_NATURAL_INFLICT) != 0 {
                    true
                } else if is_will && (ev & EV_SPELL_INFLICT) != 0 {
                    true
                } else {
                    (ev & EV_SPELL_INFLICT) != 0 && self.inflict_stacks >= 2
                }
            }
            OP_LAEVAT => {
                (ev & (EV_BURNING | EV_CORRUPT)) != 0
                    || self.burning_until > self.t
                    || self.corrupt_until > self.t
            }
            OP_GILBERTA => (ev & EV_SPELL_STATUS) != 0,
            OP_LIINO => {
                (self.liino_singing_until > self.t || self.liino_high_song_until > self.t)
                    && (ev & (EV_SPELL_STATUS | EV_CONSUME)) != 0
            }
            OP_PERLICA => (ev & EV_LAST_COMBO) != 0,
            OP_ARDELIA => {
                (ev & EV_LAST_COMBO) != 0 && self.armor_break_stacks == 0 && self.inflict_stacks == 0
            }
            OP_XAIHI => (ev & EV_XAIHI_EMPTY) != 0,
            OP_AVYWENNA | OP_ZHUANG => {
                (ev & EV_LAST_COMBO) != 0
                    && (self.inflict_elem == ELEM_PULSE
                        || self.conduct_until > self.t
                        || (ev & EV_PULSE_INFLICT) != 0)
            }
            OP_ARCLIGHT => (ev & (EV_CONDUCT | EV_CONDUCT_CONSUMED)) != 0,
            OP_TANGTANG => (ev & (EV_CRYST_INFLICT | EV_SPELL_BURST)) != 0,
            OP_YVONNE => {
                (ev & EV_LAST_COMBO) != 0 && (self.frozen_until > self.t || (ev & EV_FROZEN) != 0)
            }
            OP_ESTELLA => (ev & EV_FROZEN) != 0 || self.frozen_until > self.t,
            OP_LASTRITE => self.inflict_elem == ELEM_CRYST && self.inflict_stacks >= 3,
            OP_BOUNDA => {
                (self.inflict_elem == ELEM_CRYST || self.inflict_elem == ELEM_NATURAL)
                    && self.inflict_stacks >= 2
            }
            OP_CHEN | OP_MINGHE => (ev & EV_NOGUARD) != 0 || self.armor_break_stacks >= 1,
            OP_MIFU | OP_DAPAN => self.armor_break_stacks >= 3,
            OP_POGRANI => (ev & EV_CONSUME_NOGUARD) != 0,
            OP_LIFENG => {
                (ev & EV_LAST_COMBO) != 0 && (self.fracture_until > self.t || self.has_phys_vuln())
            }
            OP_ROSSI => self.armor_break_stacks >= 1 && self.inflict_stacks >= 1,
            OP_CAMILLE => (ev & (EV_FIRE_CONSUMED | EV_BURNING)) != 0,
            OP_JSSPSI => {
                (ev & (EV_CONSUME | EV_CRYST_CONSUMED | EV_FIRE_CONSUMED | EV_SPELL_STATUS)) != 0
            }
            OP_MIMINO => (ev & (EV_NOGUARD | EV_CONSUME_NOGUARD)) != 0,
            _ => false,
        }
    }

    fn try_trigger_jue_cluster(
        &mut self,
        req: &CombatSolveRequest,
        panels: &[PanelSpec; 4],
    ) -> f64 {
        if self.jue_array_until <= self.t || self.jue_cluster_hits >= 2 {
            return 0.0;
        }
        let Some(j_idx) = req.slots.iter().position(|s| s.op_code == OP_JUE) else {
            return 0.0;
        };
        let j_op = &req.slots[j_idx];
        let j_panel = &panels[j_idx];
        let mult = if j_op.ult_vals[0] > 0.0 {
            j_op.ult_vals[0]
        } else {
            3.6
        };
        self.jue_cluster_hits += 1;
        if j_op.potential >= 5 && self.combo_ready_at[j_idx] > self.t {
            self.combo_ready_at[j_idx] =
                self.t + (self.combo_ready_at[j_idx] - self.t) * 0.7;
        }
        if self.jue_cluster_hits >= 2 {
            self.jue_p2_ready = true;
        }
        if j_panel.stance_is_will {
            let vul = (j_panel.will * 0.0002).min(0.128);
            self.upsert_buff(TimedBuff {
                id: 701,
                kind: BK_ENEMY_VULN,
                owner: 255,
                elem: ELEM_CRYST,
                value: vul,
                expires_at: self.t + 10.0,
            });
            self.upsert_buff(TimedBuff {
                id: 702,
                kind: BK_ENEMY_VULN,
                owner: 255,
                elem: ELEM_NATURAL,
                value: vul,
                expires_at: self.t + 10.0,
            });
        }
        self.compute_damage(j_idx, j_op, j_panel, req, ELEM_NATURAL, mult, 3, false, 0.0, 0.0, false)
    }

    fn exec_step(
        &mut self,
        step: StepCompact,
        req: &CombatSolveRequest,
        panels: &[PanelSpec; 4],
        zhuang_slot: Option<usize>,
        tang_slot: Option<usize>,
        lastrite_slot: Option<usize>,
        has_sweetpie: bool,
    ) {
        let slot_idx = step.slot as usize;
        let op = &req.slots[slot_idx];
        let panel = &panels[slot_idx];
        let in_charge_axis = step.phase != PH_SETUP && step.phase != PH_BURST;
        let is_primary_carry = slot_idx == req.primary_carry_slot;
        let t_start = self.t;

        let mut step_dmg = 0.0;

        // Natural 4s Tangtang wave expiration
        if self.tang_natural_wave_pending
            && self.tang_graphic_until > 0.0
            && self.t >= self.tang_graphic_until
            && step.kind != ACT_PLUNGING_ATTACK
        {
            self.tang_natural_wave_pending = false;
            self.tang_graphic_until = 0.0;
            if let Some(ts) = tang_slot {
                let wave_m = if req.slots[ts].ult_vals[1] > 0.0 {
                    req.slots[ts].ult_vals[1]
                } else {
                    4.0
                };
                step_dmg += self.compute_damage(
                    ts,
                    &req.slots[ts],
                    &panels[ts],
                    req,
                    ELEM_CRYST,
                    wave_m,
                    3,
                    false,
                    0.0,
                    0.0,
                    false,
                );
            }
        }

        if step.kind != ACT_STANCE_CANCEL {
            step_dmg += self.settle_expired_ink(false);
        }

        if step.kind == ACT_WAIT_SP {
            let wait_dur = ((step.wait_tenths as f64) / 10.0).max(0.4);
            self.advance_time(wait_dur, zhuang_slot);
            self.recent_events = 0;
            step_dmg += self.settle_expired_ink(false);
            self.total_damage += step_dmg;
            if !in_charge_axis {
                self.burst_damage += step_dmg;
                self.burst_duration += self.t - t_start;
            }
            return;
        }

        let is_derived_battle = step.kind == ACT_BATTLE_SKILL
            && ((op.op_code == OP_CAMILLE
                && self.camille_hunt_until > self.t
                && req.micro.early_bomb_and_derived_tech)
                || (op.op_code == OP_JSSPSI
                    && self.jsspsi_stage == 1
                    && self.jsspsi_ink_until > self.t
                    && req.micro.jsspsi_ink_soul_detonate));
        if step.kind == ACT_ATTACK_CHAIN || (step.kind == ACT_BATTLE_SKILL && !is_derived_battle) {
            self.recent_events = 0;
        }

        match step.kind {
            ACT_LIINO_TOGGLE => {
                if self.sp < 25.0 {
                    self.advance_time((25.0 - self.sp) / SP_NATURAL_REGEN_PER_SEC, zhuang_slot);
                }
                self.liino_high_song_until = 0.0;
                self.sp = (self.sp - 25.0).max(0.0);
                self.liino_singing_until = self.t + 60.0;
                self.liino_toggle_cd_until = self.t + 3.2;
                self.upsert_buff(TimedBuff {
                    id: 710,
                    kind: BK_TEAM_ATK,
                    owner: 255,
                    elem: ELEM_ALL,
                    value: if op.battle_vals[0] > 0.0 {
                        op.battle_vals[0]
                    } else {
                        0.1
                    },
                    expires_at: self.t + 60.0,
                });
                self.trigger_changxi(panel);
                self.apply_weapon_and_suit_on_cast(slot_idx, panel, 1);
                step_dmg += self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    ELEM_PULSE,
                    op.battle_mult.max(2.4),
                    1,
                    false,
                    0.0,
                    0.0,
                    false,
                );
                self.distribute_team_sp_charge(25.0, req, panels, true, in_charge_axis);
                self.advance_time(0.25, zhuang_slot);
                self.add_poise(3.0, panel, has_sweetpie);
            }
            ACT_STANCE_CANCEL => {
                if op.op_code == OP_LIINO {
                    self.liino_singing_until = 0.0;
                    self.liino_high_song_until = 0.0;
                    self.liino_toggle_cd_until = self.t + 2.0;
                    self.advance_time(0.2, zhuang_slot);
                } else if op.op_code == OP_JSSPSI {
                    let rec = self.jsspsi_ink_pool;
                    self.jsspsi_ink_pool = 0.0;
                    self.jsspsi_ink_until = 0.0;
                    self.jsspsi_soul_active = false;
                    self.jsspsi_stage = 0;
                    step_dmg += rec.max(panel.panel_atk * 1.5);
                    self.advance_time(0.45, zhuang_slot);
                    self.add_poise(5.0, panel, has_sweetpie);
                } else if op.op_code == OP_MIMINO {
                    if self.sp < 50.0 {
                        self.advance_time((50.0 - self.sp) / SP_NATURAL_REGEN_PER_SEC, zhuang_slot);
                    }
                    self.sp = (self.sp - 50.0).max(0.0);
                    self.mimino_unit_until = 0.0;
                    self.upsert_buff(TimedBuff {
                        id: 720,
                        kind: BK_TEAM_AMP,
                        owner: 255,
                        elem: ELEM_PHYSICAL,
                        value: 0.07,
                        expires_at: self.t + 15.0,
                    });
                    self.trigger_changxi(panel);
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, false);
                    step_dmg += self.compute_damage(
                        slot_idx,
                        op,
                        panel,
                        req,
                        ELEM_PHYSICAL,
                        1.0,
                        1,
                        false,
                        0.0,
                        0.0,
                        false,
                    );
                    self.distribute_team_sp_charge(50.0, req, panels, true, in_charge_axis);
                    self.advance_time(0.65, zhuang_slot);
                    self.add_poise(10.0, panel, has_sweetpie);
                } else {
                    self.advance_time(0.3, zhuang_slot);
                }
            }
            ACT_PLUNGING_ATTACK => {
                let atk_elem = if op.attack_phys {
                    ELEM_PHYSICAL
                } else {
                    op.element
                };
                step_dmg += self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    atk_elem,
                    op.plunge_mult,
                    0,
                    false,
                    0.0,
                    0.0,
                    false,
                );
                if self.tang_graphic_until > self.t {
                    self.tang_graphic_until = 0.0;
                    self.tang_natural_wave_pending = false;
                    if let Some(ts) = tang_slot {
                        let t_op = &req.slots[ts];
                        let t_panel = &panels[ts];
                        let v_cnt = self.tang_vortex;
                        self.tang_vortex = 0;
                        let wave_m = if t_op.ult_vals[2] > 0.0 {
                            t_op.ult_vals[2]
                        } else {
                            7.0
                        };
                        let t_enh = if t_op.potential >= 5 { 2.4 } else { 1.6 };
                        let tornado_base = if t_op.battle_vals[1] > 0.0 {
                            t_op.battle_vals[1]
                        } else {
                            3.0
                        };
                        let tornado_m = (1.0 + v_cnt as f64) * tornado_base * t_enh;
                        if v_cnt >= 1 {
                            let v_val = if v_cnt >= 2 {
                                t_op.battle_vals[3].max(0.15)
                            } else {
                                t_op.battle_vals[2].max(0.10)
                            };
                            self.upsert_buff(TimedBuff {
                                id: 730,
                                kind: BK_ENEMY_VULN,
                                owner: 255,
                                elem: ELEM_SPELL,
                                value: v_val,
                                expires_at: self.t + 15.0,
                            });
                            if t_panel.wpn_code == WPN_LUOCAO && t_panel.wpn_vals[1] > 0.0 {
                                self.upsert_buff(TimedBuff {
                                    id: 260,
                                    kind: BK_ENEMY_VULN,
                                    owner: 255,
                                    elem: ELEM_SPELL,
                                    value: t_panel.wpn_vals[1],
                                    expires_at: self.t + 20.0,
                                });
                            }
                        }
                        step_dmg += self.apply_arts_infliction(ts, t_op, t_panel, req, ELEM_CRYST);
                        step_dmg += self.compute_damage(
                            ts,
                            t_op,
                            t_panel,
                            req,
                            ELEM_CRYST,
                            wave_m + tornado_m,
                            3,
                            false,
                            0.0,
                            0.0,
                            false,
                        );
                        self.add_poise(20.0, t_panel, has_sweetpie);
                    }
                }
                self.advance_time(0.85, zhuang_slot);
            }
            ACT_ULTIMATE_P2 => {
                self.jue_p2_ready = false;
                self.jue_array_until = 0.0;
                let mult = if !panel.stance_is_will {
                    if op.ult_vals[3] > 0.0 {
                        op.ult_vals[3]
                    } else {
                        14.4
                    }
                } else {
                    if op.ult_vals[4] > 0.0 {
                        op.ult_vals[4]
                    } else {
                        3.6
                    }
                };
                if panel.stance_is_will {
                    let vul = (panel.will * 0.0002).min(0.128);
                    self.upsert_buff(TimedBuff {
                        id: 701,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_CRYST,
                        value: vul,
                        expires_at: self.t + 10.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 702,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_NATURAL,
                        value: vul,
                        expires_at: self.t + 10.0,
                    });
                }
                step_dmg += self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    ELEM_NATURAL,
                    mult,
                    3,
                    false,
                    0.0,
                    0.0,
                    false,
                );
                self.ult_casts[slot_idx] = self.ult_casts[slot_idx].saturating_add(1);
                self.advance_time(0.95, zhuang_slot);
                self.add_poise(10.0, panel, has_sweetpie);
            }
            ACT_FIELD_PICKUP => {
                let mut sp_gain = 0.0;
                if self.sweetpie_weapons_field > 0 {
                    let pw = self.sweetpie_weapons_field;
                    self.sweetpie_weapons_held = (self.sweetpie_weapons_held + pw).min(3);
                    self.sweetpie_hot_nature = (self.sweetpie_hot_nature + pw).min(3);
                    self.sweetpie_weapons_field = 0;
                    let v = 0.015 * (self.sweetpie_hot_nature as f64);
                    self.upsert_buff(TimedBuff {
                        id: 740,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: v,
                        expires_at: self.t + 15.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 741,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_NATURAL,
                        value: v,
                        expires_at: self.t + 15.0,
                    });
                }
                if self.sweetpie_food_field > 0 {
                    sp_gain += (self.sweetpie_food_field as f64) * 10.0;
                    self.sweetpie_food_field = 0;
                }
                if sp_gain > 0.0 {
                    self.add_sp(sp_gain, slot_idx, panel);
                }
                self.advance_time(0.2, zhuang_slot);
            }
            ACT_ATTACK_CHAIN => {
                self.heavy_count = self.heavy_count.saturating_add(1);
                let in_laevat = op.op_code == OP_LAEVAT && self.laevat_ult_until > self.t;
                let in_zhuang = op.op_code == OP_ZHUANG && self.zhuang_ult_until > self.t;
                let is_yv_quick = op.op_code == OP_YVONNE && self.yvonne_instant_heavy;
                if is_yv_quick {
                    self.yvonne_instant_heavy = false;
                }
                let dur = if is_yv_quick {
                    0.9
                } else if in_laevat {
                    1.85
                } else {
                    2.1
                };
                let (mut total_m, mut poise, mut atb_gain) =
                    (op.attack_mult, op.attack_poise, op.attack_atb);
                if in_laevat {
                    let p5 = if op.potential >= 5 { 1.2 } else { 1.0 };
                    total_m = (1.46 + 1.82 + 2.6 + 4.56) * p5;
                    poise = 24.0;
                    atb_gain = 22.0;
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                } else if in_zhuang {
                    total_m = 6.6;
                    poise = 18.0;
                    atb_gain = 20.0;
                } else if is_yv_quick {
                    total_m = (total_m * 0.75).max(2.2);
                }
                let atk_elem = if in_laevat || !op.attack_phys {
                    op.element
                } else {
                    ELEM_PHYSICAL
                };
                step_dmg += self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    atk_elem,
                    total_m,
                    0,
                    false,
                    0.0,
                    if is_yv_quick { 0.5 } else { 0.0 },
                    false,
                );

                // Last Rite phantom follow-up
                if self.lastrite_infusion_until > self.t {
                    self.lastrite_infusion_until = 0.0;
                    if let Some(lrs) = lastrite_slot {
                        let lr_op = &req.slots[lrs];
                        let lr_panel = &panels[lrs];
                        if lr_op.potential >= 1 {
                            poise += 5.0;
                        }
                        if lr_panel.wpn_code == WPN_HELAFENGE && lr_panel.wpn_vals[0] > 0.0 {
                            self.upsert_buff(TimedBuff {
                                id: 230 + lrs as u16,
                                kind: BK_SELF_DMG,
                                owner: lrs as u8,
                                elem: ELEM_CRYST,
                                value: lr_panel.wpn_vals[0],
                                expires_at: self.t + 15.0,
                            });
                        }
                        step_dmg +=
                            self.apply_arts_infliction(lrs, lr_op, lr_panel, req, ELEM_CRYST);
                        let pm = lr_op.battle_mult.max(3.2)
                            + if lr_op.potential >= 1 { 0.2 } else { 0.0 };
                        step_dmg += self.compute_damage(
                            lrs,
                            lr_op,
                            lr_panel,
                            req,
                            ELEM_CRYST,
                            pm,
                            1,
                            false,
                            0.0,
                            0.0,
                            false,
                        );
                    }
                }

                // Xaihi crystal
                if self.xaihi_crystal_charges > 0 {
                    self.xaihi_crystal_charges -= 1;
                    self.upsert_buff(TimedBuff {
                        id: 750,
                        kind: BK_TEAM_AMP,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: 0.15,
                        expires_at: self.t + 20.0,
                    });
                    if self.xaihi_crystal_charges == 0 {
                        self.recent_events |= EV_XAIHI_EMPTY;
                    }
                }

                // Laevat Molten absorption
                if req.slots.iter().any(|s| s.op_code == OP_LAEVAT)
                    && self.inflict_elem == ELEM_FIRE
                    && self.inflict_stacks > 0
                {
                    self.last_consumed_stacks = self.inflict_stacks;
                    self.laevat_molten = (self.laevat_molten + self.inflict_stacks).min(4);
                    if self.laevat_molten >= 4 {
                        self.laevat_ignore_fire_until = self.t + 20.0;
                    }
                    self.inflict_elem = ELEM_NONE;
                    self.inflict_stacks = 0;
                    self.recent_events |= EV_CONSUME | EV_FIRE_CONSUMED;
                }

                step_dmg += self.try_trigger_jue_cluster(req, panels);
                self.advance_time(dur, zhuang_slot);
                self.add_sp(atb_gain, slot_idx, panel);
                self.add_poise(poise, panel, has_sweetpie);
                self.recent_events |= EV_LAST_COMBO;
            }
            ACT_BATTLE_SKILL => {
                if op.op_code == OP_CAMILLE
                    && self.camille_hunt_until > self.t
                    && req.micro.early_bomb_and_derived_tech
                {
                    self.camille_hunt_until = 0.0;
                    let p3 = if op.potential >= 3 { 1.3 } else { 1.0 };
                    let mult = (if op.combo_vals[0] > 0.0 {
                        op.combo_vals[0]
                    } else {
                        5.0
                    }) * p3;
                    let sp_gain = if op.combo_vals[1] > 0.0 {
                        op.combo_vals[1]
                    } else {
                        40.0
                    };
                    self.lifeng_combo_buff = true;
                    self.camille_blood_stacks = (self.camille_blood_stacks + 2).min(5);
                    let bps = if op.potential >= 5 { 0.1 } else { 0.04 };
                    self.upsert_buff(TimedBuff {
                        id: 760 + slot_idx as u16,
                        kind: BK_SELF_DMG,
                        owner: slot_idx as u8,
                        elem: ELEM_FIRE,
                        value: bps * (self.camille_blood_stacks as f64),
                        expires_at: self.t + 40.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 765,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_FIRE,
                        value: 0.01 * (self.camille_blood_stacks as f64),
                        expires_at: self.t + 40.0,
                    });
                    self.apply_weapon_and_suit_on_cast(slot_idx, panel, 2);
                    step_dmg += self.compute_damage(
                        slot_idx,
                        op,
                        panel,
                        req,
                        ELEM_FIRE,
                        mult,
                        2,
                        false,
                        0.0,
                        0.0,
                        false,
                    );
                    self.add_ult_energy(
                        slot_idx,
                        op.op_code,
                        10.0,
                        panel,
                        in_charge_axis,
                        is_primary_carry,
                    );
                    self.advance_time(0.65, zhuang_slot);
                    self.add_sp(sp_gain, slot_idx, panel);
                    self.add_poise(20.0, panel, has_sweetpie);
                    self.recent_events |= EV_OTHER_COMBO;
                } else if op.op_code == OP_JSSPSI
                    && self.jsspsi_stage == 1
                    && self.jsspsi_ink_until > self.t
                    && req.micro.jsspsi_ink_soul_detonate
                {
                    if self.sp < 15.0 {
                        self.advance_time((15.0 - self.sp) / SP_NATURAL_REGEN_PER_SEC, zhuang_slot);
                    }
                    self.sp = (self.sp - 15.0).max(0.0);
                    self.jsspsi_soul_active = true;
                    self.jsspsi_stage = 2;
                    self.apply_weapon_and_suit_on_cast(slot_idx, panel, 1);
                    self.distribute_team_sp_charge(15.0, req, panels, true, in_charge_axis);
                    self.advance_time(0.45, zhuang_slot);
                } else {
                    let mut dur = 1.1;
                    let mut raw_cost = op.battle_sp_cost;
                    if op.op_code == OP_LIINO {
                        raw_cost = 25.0;
                    } else if op.op_code == OP_MIFU && self.mifu_stage > 1 {
                        raw_cost = 50.0;
                    } else if op.op_code == OP_ZHUANG
                        && self.zhuang_ult_until > self.t
                        && self.zhuang_free_battle_ready
                    {
                        raw_cost = 0.0;
                        self.zhuang_free_battle_ready = false;
                    }
                    if self.sp < raw_cost {
                        let wait_t = ((raw_cost - self.sp) / SP_NATURAL_REGEN_PER_SEC).min(4.0);
                        self.advance_time(wait_t, zhuang_slot);
                    }
                    self.sp = (self.sp - raw_cost).max(0.0);
                    let mut refund_sp = 0.0;
                    let mut recover_sp = 0.0;
                    let mut extra_self_usp = 0.0;
                    let mut mult = op.battle_mult;
                    let mut hit_elem = if op.battle_phys {
                        ELEM_PHYSICAL
                    } else {
                        op.element
                    };

                    if panel.suit_code == SUIT_USP01
                        && !self.disaster_suit_used[slot_idx]
                        && raw_cost >= 50.0
                    {
                        self.disaster_suit_used[slot_idx] = true;
                        refund_sp += 50.0;
                    }
                    if self.liino_refund_ready_until > self.t
                        && raw_cost >= 25.0
                        && (op.element == ELEM_PULSE || op.element == ELEM_NATURAL)
                        && op.op_code != OP_LIINO
                    {
                        self.liino_refund_ready_until = 0.0;
                        refund_sp += 10.0;
                    }
                    self.apply_weapon_and_suit_on_cast(slot_idx, panel, 1);

                    match op.op_code {
                        OP_SWEETPIE => {
                            if self.sweetpie_weapons_field > 0 {
                                self.sweetpie_hot_nature =
                                    (self.sweetpie_hot_nature + self.sweetpie_weapons_field).min(3);
                                self.sweetpie_weapons_field = 0;
                            }
                            self.sweetpie_weapons_held = 3;
                            let w_cnt = self.sweetpie_hot_nature.min(3);
                            mult = op.battle_vals[0].max(3.0)
                                + op.battle_vals[1].max(1.0) * (w_cnt as f64);
                            if w_cnt > 0 {
                                let p1 = op.potential >= 1;
                                let d = if p1 { 25.0 } else { 15.0 };
                                let v = (if p1 { 0.035 } else { 0.015 }) * (w_cnt as f64);
                                self.upsert_buff(TimedBuff {
                                    id: 740,
                                    kind: BK_TEAM_DMG,
                                    owner: 255,
                                    elem: ELEM_SPELL,
                                    value: v,
                                    expires_at: self.t + d,
                                });
                                self.upsert_buff(TimedBuff {
                                    id: 741,
                                    kind: BK_TEAM_DMG,
                                    owner: 255,
                                    elem: ELEM_NATURAL,
                                    value: v,
                                    expires_at: self.t + d,
                                });
                            }
                            self.sweetpie_hot_nature = 0;
                            hit_elem = ELEM_NATURAL;
                            step_dmg +=
                                self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                            if w_cnt >= 3 {
                                step_dmg +=
                                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 5.0, 1.0);
                            }
                        }
                        OP_LAEVAT => {
                            let in_ult = self.laevat_ult_until > self.t;
                            if in_ult {
                                self.laevat_ult_until += dur;
                            }
                            let had_four = self.laevat_molten >= 4;
                            let base_m = if in_ult {
                                op.battle_vals[3].max(7.0)
                            } else {
                                op.battle_vals[0].max(2.8)
                            };
                            if had_four {
                                self.laevat_ignore_fire_until = self.t + 20.0;
                                let p1 = if op.potential >= 1 { 1.2 } else { 1.0 };
                                if !in_ult && op.potential >= 1 {
                                    refund_sp += 20.0;
                                }
                                let extra_m = if in_ult {
                                    op.battle_vals[4].max(9.0)
                                } else {
                                    op.battle_vals[1].max(7.7)
                                };
                                mult = base_m + extra_m * p1;
                                self.laevat_molten = 0;
                                if !in_ult {
                                    extra_self_usp += op.battle_vals[2].max(100.0);
                                }
                                step_dmg +=
                                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 5.0, 1.0);
                            } else {
                                self.laevat_molten = (self.laevat_molten + 1).min(4);
                                if self.laevat_molten >= 4 {
                                    self.laevat_ignore_fire_until = self.t + 20.0;
                                }
                                mult = base_m;
                            }
                        }
                        OP_TYPHOEA => {
                            dur = 2.4;
                            mult = op.battle_vals[0].max(4.1);
                            recover_sp += op.battle_vals[1].max(23.0);
                            let per_usp = op.battle_vals[2].max(12.0);
                            extra_self_usp += per_usp;
                            let mut consumed_nat = false;
                            if self.inflict_elem == ELEM_NATURAL && self.inflict_stacks > 0 {
                                let c = self.inflict_stacks.min(4);
                                self.inflict_stacks -= c;
                                if self.inflict_stacks == 0 {
                                    self.inflict_elem = ELEM_NONE;
                                }
                                self.typhoea_rev = (self.typhoea_rev + c).min(8);
                                extra_self_usp += (c as f64) * per_usp;
                                consumed_nat = true;
                            }
                            let bursts = (self.typhoea_arrows + 1).clamp(1, 3);
                            self.typhoea_arrows = self.typhoea_arrows.saturating_sub(bursts - 1);
                            let rate = if consumed_nat {
                                op.battle_vals[3].max(1.3)
                            } else {
                                1.0
                            };
                            for _ in 0..bursts {
                                step_dmg += self.trigger_forced_anomaly(
                                    slot_idx,
                                    op,
                                    panel,
                                    req,
                                    4,
                                    10.0,
                                    rate,
                                );
                            }
                            step_dmg += self.try_trigger_jue_cluster(req, panels);
                            self.recent_events |= EV_LAST_COMBO;
                        }
                        OP_JUE => {
                            let is_wisd = !panel.stance_is_will;
                            mult = if is_wisd {
                                op.battle_vals[0].max(5.0)
                            } else {
                                op.battle_vals[1].max(3.0)
                            };
                            if is_wisd
                                && self.jue_prison_until > self.t
                                && req.micro.jue_prison_pull_and_detonate
                            {
                                self.jue_prison_until = 0.0;
                                refund_sp += 30.0;
                                mult += op.combo_vals[0].max(6.2);
                                self.upsert_buff(TimedBuff {
                                    id: 770,
                                    kind: BK_ENEMY_VULN,
                                    owner: 255,
                                    elem: ELEM_ALL,
                                    value: 0.04,
                                    expires_at: self.t + 6.0,
                                });
                            }
                            step_dmg +=
                                self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                        }
                        OP_ZHUANG => {
                            let in_ult = self.zhuang_ult_until > self.t;
                            let had_conduct = self.conduct_until > self.t;
                            let is_first = !self.zhuang_first_battle_done && raw_cost > 0.0;
                            if raw_cost > 0.0 {
                                self.zhuang_first_battle_done = true;
                            }
                            let p1_extra = if is_first && op.potential >= 1 { 1 } else { 0 };
                            let base_gen = if raw_cost == 0.0 {
                                3
                            } else if had_conduct {
                                (self.conduct_level + 1).min(3)
                            } else if self.zhuang_swords < 3 {
                                1
                            } else {
                                0
                            };
                            if had_conduct && raw_cost > 0.0 {
                                self.conduct_until = 0.0;
                                self.recent_events |= EV_CONSUME | EV_CONDUCT_CONSUMED;
                                if op.battle_vals[3] > 0.0 {
                                    refund_sp += op.battle_vals[3];
                                }
                            }
                            self.zhuang_swords = (self.zhuang_swords + base_gen + p1_extra).min(9);
                            self.upsert_buff(TimedBuff {
                                id: 780 + slot_idx as u16,
                                kind: BK_TEAM_AMP,
                                owner: slot_idx as u8,
                                elem: ELEM_PULSE,
                                value: 0.18 + 0.02 * (self.zhuang_swords as f64),
                                expires_at: self.t + 5.0,
                            });
                            let per_base = if in_ult {
                                op.battle_vals[1].max(0.45)
                            } else {
                                op.battle_vals[0].max(0.45)
                            };
                            let c_mult = if had_conduct {
                                1.0 + 0.09 * (self.conduct_level.max(1) as f64)
                            } else {
                                1.0
                            };
                            let per_hit = per_base * c_mult;
                            let f_rate = op.battle_vals[2].max(6.0);
                            mult = per_hit * ((self.zhuang_swords.saturating_sub(1)).max(1) as f64)
                                + per_hit * f_rate;
                            if !in_ult {
                                extra_self_usp += ((self.zhuang_swords as f64) * 6.0).min(54.0);
                            } else {
                                step_dmg +=
                                    self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                            }
                        }
                        OP_AVYWENNA => {
                            let lances = self.avywen_lances.max(1) as f64;
                            mult = 1.5
                                + lances * 1.68
                                + if self.avywen_strong_lance { 4.32 } else { 0.0 };
                            if self.avywen_strong_lance {
                                step_dmg +=
                                    self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                            }
                            self.avywen_lances = 0;
                            self.avywen_strong_lance = false;
                        }
                        OP_YVONNE => {
                            if (self.inflict_elem == ELEM_CRYST || self.inflict_elem == ELEM_NATURAL)
                                && self.inflict_stacks > 0
                            {
                                let l = self.inflict_stacks;
                                self.last_consumed_stacks = l;
                                let was_c = self.inflict_elem == ELEM_CRYST;
                                self.inflict_elem = ELEM_NONE;
                                self.inflict_stacks = 0;
                                self.recent_events |= EV_CONSUME;
                                if was_c {
                                    self.recent_events |= EV_CRYST_CONSUMED;
                                }
                                self.yvonne_instant_heavy = true;
                                mult = op.battle_vals[0].max(4.0)
                                    + (l as f64) * op.battle_vals[1].max(2.0);
                                extra_self_usp += 10.0 + (l as f64) * 30.0;
                                step_dmg +=
                                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0);
                            } else {
                                mult = 2.5;
                                step_dmg +=
                                    self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
                            }
                        }
                        OP_TANGTANG => {
                            let v_cnt = self.tang_vortex;
                            self.tang_vortex = 0;
                            let p3 = if op.potential >= 3 { 1.1 } else { 1.0 };
                            let d1 = op.battle_vals[0].max(1.8);
                            let d2 = op.battle_vals[1].max(3.0);
                            mult = (d1 + (1.0 + v_cnt as f64) * d2) * p3;
                            if v_cnt > 0 {
                                refund_sp += if v_cnt >= 2 {
                                    40.0 + if op.potential >= 1 { 10.0 } else { 0.0 }
                                } else {
                                    20.0
                                };
                                self.upsert_buff(TimedBuff {
                                    id: 730,
                                    kind: BK_ENEMY_VULN,
                                    owner: 255,
                                    elem: ELEM_SPELL,
                                    value: if v_cnt >= 2 {
                                        op.battle_vals[3].max(0.15)
                                    } else {
                                        op.battle_vals[2].max(0.10)
                                    },
                                    expires_at: self.t + 15.0,
                                });
                                self.trigger_changxi(panel);
                            }
                            step_dmg +=
                                self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
                        }
                        OP_ARDELIA => {
                            mult = op.battle_mult.max(3.2);
                            if self.corrupt_until > self.t {
                                self.corrupt_until = 0.0;
                                self.recent_events |= EV_CONSUME;
                                self.upsert_buff(TimedBuff {
                                    id: 790,
                                    kind: BK_ENEMY_VULN,
                                    owner: 255,
                                    elem: ELEM_ALL,
                                    value: op.battle_vals[0].max(0.2),
                                    expires_at: self.t + 30.0,
                                });
                                self.trigger_changxi(panel);
                            }
                        }
                        OP_GILBERTA => {
                            mult = op.battle_mult.max(3.49);
                            step_dmg +=
                                self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                        }
                        OP_ANTAL => {
                            mult = op.battle_mult.max(2.0);
                            self.upsert_buff(TimedBuff {
                                id: 795,
                                kind: BK_ENEMY_VULN,
                                owner: 255,
                                elem: ELEM_ALL,
                                value: op.battle_vals[0].max(0.1),
                                expires_at: self.t + 60.0,
                            });
                            self.trigger_changxi(panel);
                        }
                        OP_XAIHI => {
                            mult = 0.0;
                            dur = 0.7;
                            self.xaihi_crystal_charges = 2;
                            self.upsert_buff(TimedBuff {
                                id: 750,
                                kind: BK_TEAM_AMP,
                                owner: 255,
                                elem: ELEM_SPELL,
                                value: op.battle_vals[0].max(0.15),
                                expires_at: self.t + 25.0,
                            });
                            self.trigger_changxi(panel);
                        }
                        OP_LIINO => {
                            mult = op.battle_mult.max(2.4);
                            self.liino_singing_until = self.t + 60.0;
                            self.upsert_buff(TimedBuff {
                                id: 710,
                                kind: BK_TEAM_ATK,
                                owner: 255,
                                elem: ELEM_ALL,
                                value: op.battle_vals[0].max(0.1),
                                expires_at: self.t + 60.0,
                            });
                            self.trigger_changxi(panel);
                        }
                        OP_JSSPSI => {
                            mult = op.battle_mult.max(1.0);
                            self.jsspsi_ink_until = self.t + 20.0;
                            self.jsspsi_ink_rate = op.battle_vals[0].max(0.13);
                            self.jsspsi_ink_pool = 0.0;
                            self.jsspsi_stage = 1;
                            self.jsspsi_soul_active = false;
                            self.immobilize_until = self.immobilize_until.max(self.t + 1.5);
                            self.recent_events |= EV_CC_CONTROL;
                            let s1_elem = if req.slots[0].element == ELEM_FIRE {
                                ELEM_FIRE
                            } else {
                                ELEM_CRYST
                            };
                            step_dmg +=
                                self.apply_arts_infliction(slot_idx, op, panel, req, s1_elem);
                        }
                        OP_BOUNDA => {
                            self.bounda_slow_until = self.t + 6.0;
                            if req.micro.early_bomb_and_derived_tech {
                                self.bounda_bomb_until = self.t + 4.5;
                                mult = 0.4;
                            } else {
                                mult = op.battle_mult.max(4.2);
                                step_dmg += self.apply_arts_infliction(
                                    slot_idx,
                                    op,
                                    panel,
                                    req,
                                    ELEM_NATURAL,
                                );
                            }
                        }
                        OP_LASTRITE => {
                            dur = if req.main_control_slot == slot_idx {
                                0.35
                            } else {
                                0.75
                            };
                            mult = 0.0;
                            refund_sp += op.battle_vals[0].max(30.0);
                            extra_self_usp += op.battle_vals[1].max(16.0);
                            self.lastrite_infusion_until = self.t + 15.0;
                        }
                        OP_ALESH => {
                            mult = op.battle_mult.max(4.5);
                            hit_elem = ELEM_PHYSICAL;
                            if self.inflict_elem == ELEM_CRYST && self.inflict_stacks > 0 {
                                let l = self.inflict_stacks.min(4) as usize;
                                self.last_consumed_stacks = self.inflict_stacks;
                                self.inflict_elem = ELEM_NONE;
                                self.inflict_stacks = 0;
                                self.recent_events |= EV_CONSUME | EV_CRYST_CONSUMED;
                                recover_sp += [0.0, 15.0, 25.0, 35.0, 45.0][l];
                                step_dmg +=
                                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0);
                            }
                        }
                        OP_ARCLIGHT => {
                            if self.conduct_until > self.t {
                                self.conduct_until = 0.0;
                                self.recent_events |= EV_CONSUME | EV_CONDUCT_CONSUMED;
                                mult = op.battle_vals[0].max(5.06);
                                hit_elem = ELEM_PULSE;
                                recover_sp += 40.0;
                            } else {
                                mult = 1.01;
                                hit_elem = ELEM_PHYSICAL;
                            }
                        }
                        OP_WULFGARD => {
                            if self.burning_until > self.t || self.conduct_until > self.t {
                                self.burning_until = 0.0;
                                self.conduct_until = 0.0;
                                self.recent_events |= EV_CONSUME;
                                mult = op.battle_vals[0].max(10.8);
                            } else {
                                mult = op.battle_mult.max(2.3);
                                step_dmg +=
                                    self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                            }
                        }
                        OP_POGRANI => {
                            mult = op.battle_mult.max(4.3);
                            if op.battle_vals[0] > 0.0 {
                                refund_sp += op.battle_vals[0];
                            }
                            let l = self.armor_break_stacks.max(1).min(4) as usize;
                            recover_sp += [0.0, 5.0, 15.0, 25.0, 35.0][l];
                            step_dmg +=
                                self.apply_phys_anomaly(slot_idx, op, panel, req, 2, false);
                        }
                        OP_ENDMIN => {
                            mult = op.battle_mult.max(3.5);
                            if self.endmin_crystal {
                                mult += 4.0;
                                if op.potential >= 1 {
                                    refund_sp += 50.0;
                                }
                            }
                            step_dmg +=
                                self.apply_phys_anomaly(slot_idx, op, panel, req, 1, false);
                        }
                        OP_LIFENG => {
                            mult = op.battle_mult.max(4.4);
                            if self.armor_break_stacks == 0 {
                                self.upsert_buff(TimedBuff {
                                    id: 800,
                                    kind: BK_ENEMY_VULN,
                                    owner: 255,
                                    elem: ELEM_PHYSICAL,
                                    value: op.battle_vals[0].max(0.12),
                                    expires_at: self.t + 12.0,
                                });
                            }
                            step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, true);
                        }
                        OP_MIFU => {
                            if self.mifu_stage == 1 {
                                mult = 1.5;
                                refund_sp += 50.0;
                                self.mifu_stage = 2;
                            } else if self.mifu_stage == 2 {
                                mult = 2.0;
                                let can_sky = self.armor_break_stacks >= 3;
                                step_dmg +=
                                    self.apply_phys_anomaly(slot_idx, op, panel, req, 1, false);
                                self.mifu_stage = if can_sky { 3 } else { 1 };
                            } else {
                                let has_v = self.stagger_until > self.t
                                    || self.fracture_until > self.t
                                    || self.has_phys_vuln();
                                mult = 6.0 * if has_v { 1.2 } else { 1.0 };
                                self.mifu_stage = 1;
                            }
                        }
                        OP_MINGHE => {
                            if self.minghe_enhanced {
                                mult = 7.0;
                                hit_elem = ELEM_PULSE;
                                self.minghe_enhanced = false;
                                if self.inflict_elem == ELEM_PULSE {
                                    self.inflict_elem = ELEM_NONE;
                                    self.inflict_stacks = 0;
                                    self.recent_events |= EV_CONSUME;
                                    self.armor_break_stacks = (self.armor_break_stacks + 1).min(4);
                                }
                                step_dmg +=
                                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0);
                            } else {
                                mult = 3.5;
                                hit_elem = ELEM_PHYSICAL;
                                step_dmg +=
                                    self.apply_phys_anomaly(slot_idx, op, panel, req, 0, false);
                            }
                        }
                        OP_ROSSI => {
                            let hb = self.armor_break_stacks > 0;
                            mult = 1.92 + if hb { 2.88 } else { 0.0 };
                            extra_self_usp += 15.0 + if hb { 10.0 } else { 0.0 };
                            step_dmg +=
                                self.apply_phys_anomaly(slot_idx, op, panel, req, 0, false);
                        }
                        OP_MIMINO => {
                            mult = 1.0;
                            refund_sp += 50.0;
                            self.mimino_unit_until = self.t + 15.0;
                        }
                        _ => {
                            if (op.battle_tags_mask & TAG_RETURN) != 0 {
                                refund_sp += 30.0;
                            }
                            if (op.battle_tags_mask & (TAG_AIRBORNE | TAG_KNOCKDOWN | TAG_NOGUARD))
                                != 0
                            {
                                step_dmg += self.apply_phys_anomaly(
                                    slot_idx,
                                    op,
                                    panel,
                                    req,
                                    0,
                                    (op.battle_tags_mask & (TAG_AIRBORNE | TAG_KNOCKDOWN)) != 0,
                                );
                            } else if (op.battle_tags_mask & TAG_FIRE_INFLICT) != 0 {
                                step_dmg +=
                                    self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                                if op.op_code == OP_CAMILLE {
                                    self.upsert_buff(TimedBuff {
                                        id: 805,
                                        kind: BK_ENEMY_VULN,
                                        owner: 255,
                                        elem: ELEM_FIRE,
                                        value: op.battle_vals[0].max(0.07),
                                        expires_at: self.t + 45.0,
                                    });
                                    self.trigger_changxi(panel);
                                }
                            } else if (op.battle_tags_mask & TAG_PULSE_INFLICT) != 0 {
                                step_dmg += self.apply_arts_infliction(
                                    slot_idx,
                                    op,
                                    panel,
                                    req,
                                    ELEM_PULSE,
                                );
                            } else if (op.battle_tags_mask & TAG_CRYST_INFLICT) != 0 {
                                step_dmg += self.apply_arts_infliction(
                                    slot_idx,
                                    op,
                                    panel,
                                    req,
                                    ELEM_CRYST,
                                );
                            } else if (op.battle_tags_mask & TAG_NATURAL_INFLICT) != 0 {
                                step_dmg += self.apply_arts_infliction(
                                    slot_idx,
                                    op,
                                    panel,
                                    req,
                                    ELEM_NATURAL,
                                );
                            }
                        }
                    }

                    if mult > 0.0 {
                        step_dmg += self.compute_damage(
                            slot_idx,
                            op,
                            panel,
                            req,
                            hit_elem,
                            mult,
                            1,
                            false,
                            0.0,
                            0.0,
                            true,
                        );
                    }
                    let net_sp = (raw_cost - refund_sp).max(0.0);
                    self.distribute_team_sp_charge(net_sp, req, panels, true, in_charge_axis);
                    if extra_self_usp > 0.0 {
                        self.add_ult_energy(
                            slot_idx,
                            op.op_code,
                            extra_self_usp,
                            panel,
                            in_charge_axis,
                            is_primary_carry,
                        );
                    }
                    self.advance_time(dur, zhuang_slot);
                    if refund_sp > 0.0 {
                        self.sp = (self.sp + refund_sp).min(300.0);
                    }
                    if recover_sp > 0.0 {
                        self.add_sp(recover_sp, slot_idx, panel);
                    }
                    self.add_poise(op.battle_poise, panel, has_sweetpie);
                }
            }
            ACT_COMBO_SKILL => {
                let mut base_cd = op.combo_base_cd.max(1.5);
                if op.op_code == OP_JUE && !panel.stance_is_will {
                    base_cd = (base_cd - 6.0).max(6.0);
                }
                let eff_cd = (base_cd * (1.0 - panel.combo_cd_reduction)).max(1.5);
                self.combo_ready_at[slot_idx] = self.t + eff_cd;
                self.apply_weapon_and_suit_on_cast(slot_idx, panel, 2);

                let mut mult = op.combo_mult;
                let mut hit_elem = if op.combo_phys {
                    ELEM_PHYSICAL
                } else {
                    op.element
                };
                let mut usp_gain = op.combo_usp;
                let mut sp_gain = op.combo_atb;

                match op.op_code {
                    OP_SWEETPIE => {
                        self.sweetpie_weapons_held = self.sweetpie_weapons_held.saturating_sub(1);
                        self.sweetpie_weapons_field = (self.sweetpie_weapons_field + 1).min(3);
                        if !req.micro.sweetpie_field_pickup {
                            self.sweetpie_hot_nature = (self.sweetpie_hot_nature + 1).min(3);
                            self.sweetpie_weapons_held = self.sweetpie_weapons_held.max(1);
                            self.sweetpie_weapons_field = 0;
                        }
                        mult = op.combo_mult.max(0.7);
                        sp_gain = op.combo_atb.max(12.0);
                        usp_gain = op.combo_usp.max(5.0);
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 4, 10.0, 1.0);
                    }
                    OP_TYPHOEA => {
                        let gain = (self.typhoea_rev / 2).max(1);
                        self.typhoea_arrows = (self.typhoea_arrows + gain).min(4);
                        self.typhoea_rev = 0;
                        mult = op.combo_mult.max(5.0);
                    }
                    OP_JUE => {
                        let is_will = panel.stance_is_will;
                        hit_elem = ELEM_NATURAL;
                        self.jue_prison_until = self.t + if is_will { 6.0 } else { 4.0 };
                        let vul = if is_will {
                            0.04 + (panel.will * 0.000125).min(0.08)
                        } else {
                            0.04
                        };
                        self.upsert_buff(TimedBuff {
                            id: 810,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_CRYST,
                            value: vul,
                            expires_at: self.t + 8.0,
                        });
                        self.upsert_buff(TimedBuff {
                            id: 811,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_NATURAL,
                            value: vul,
                            expires_at: self.t + 8.0,
                        });
                        self.trigger_changxi(panel);
                        let touch_m = op.combo_vals[1].max(0.8);
                        let boom_m = op.combo_vals[2].max(1.2);
                        if is_will {
                            mult = touch_m + boom_m;
                            let elem_apply = if self.inflict_elem != ELEM_NONE {
                                self.inflict_elem
                            } else if self.last_applied_spell_elem != ELEM_NONE {
                                self.last_applied_spell_elem
                            } else {
                                ELEM_NATURAL
                            };
                            step_dmg +=
                                self.apply_arts_infliction(slot_idx, op, panel, req, elem_apply);
                        } else {
                            mult = if req.micro.jue_prison_pull_and_detonate {
                                touch_m
                            } else {
                                touch_m + boom_m
                            };
                        }
                    }
                    OP_LIINO => {
                        mult = op.combo_mult.max(3.6);
                        usp_gain = op.combo_usp.max(20.0);
                        self.liino_refund_ready_until = self.t + 30.0;
                    }
                    OP_JSSPSI => {
                        let base_l = self.last_consumed_stacks.clamp(1, 4);
                        let eff_l = (base_l + if op.potential >= 5 { 1 } else { 0 }).min(5);
                        mult = op.combo_vals[0].max(7.5) + op.combo_vals[1].max(1.0) * (eff_l as f64);
                        if op.combo_vals[2] > 0.0 {
                            self.upsert_buff(TimedBuff {
                                id: 815 + slot_idx as u16,
                                kind: BK_SELF_ATK,
                                owner: slot_idx as u8,
                                elem: ELEM_ALL,
                                value: op.combo_vals[2] + op.combo_vals[3] * (eff_l as f64),
                                expires_at: self.t + 10.0,
                            });
                        }
                    }
                    OP_MIMINO => {
                        mult = op.combo_mult.max(3.2);
                        if self.mimino_unit_until > self.t
                            && req.micro.early_bomb_and_derived_tech
                        {
                            self.mimino_unit_until = 0.0;
                            mult += 2.0;
                            self.upsert_buff(TimedBuff {
                                id: 720,
                                kind: BK_TEAM_AMP,
                                owner: 255,
                                elem: ELEM_PHYSICAL,
                                value: 0.1,
                                expires_at: self.t + 15.0,
                            });
                            self.trigger_changxi(panel);
                            step_dmg +=
                                self.apply_phys_anomaly(slot_idx, op, panel, req, 0, false);
                        }
                    }
                    OP_MIFU => {
                        mult = op.combo_mult.max(3.2);
                        self.mifu_stage = 2;
                        self.upsert_buff(TimedBuff {
                            id: 820,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_PHYSICAL,
                            value: 0.12,
                            expires_at: self.t + 10.0,
                        });
                    }
                    OP_CAMILLE => {
                        let p3 = if op.potential >= 3 { 1.3 } else { 1.0 };
                        mult = op.combo_mult.max(3.0) * p3;
                        if self.has_active_buff(805) {
                            mult += 1.0 * p3;
                            self.lifeng_combo_buff = true;
                            self.camille_blood_stacks = (self.camille_blood_stacks + 2).min(5);
                            let bps = if op.potential >= 5 { 0.1 } else { 0.04 };
                            self.upsert_buff(TimedBuff {
                                id: 760 + slot_idx as u16,
                                kind: BK_SELF_DMG,
                                owner: slot_idx as u8,
                                elem: ELEM_FIRE,
                                value: bps * (self.camille_blood_stacks as f64),
                                expires_at: self.t + 40.0,
                            });
                        }
                    }
                    OP_LAEVAT => {
                        if self.laevat_ult_until > self.t {
                            self.laevat_ult_until += 0.55;
                        }
                        self.laevat_molten = (self.laevat_molten + 1).min(4);
                        if self.laevat_molten >= 4 {
                            self.laevat_ignore_fire_until = self.t + 20.0;
                        }
                        mult = op.combo_mult.max(5.4);
                        usp_gain = op.combo_usp.max(25.0);
                    }
                    OP_ENDMIN => {
                        mult = op.combo_mult.max(1.0);
                        self.endmin_crystal = true;
                    }
                    OP_GILBERTA => {
                        mult = op.combo_mult.max(3.15);
                        hit_elem = ELEM_NATURAL;
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, true);
                    }
                    OP_PERLICA => {
                        mult = op.combo_mult.max(1.8);
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 5.0, 1.0);
                    }
                    OP_ARDELIA => {
                        mult = op.combo_mult.max(3.5);
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 3, 7.0, 1.0);
                    }
                    OP_AVYWENNA => {
                        mult = op.combo_mult.max(3.8);
                        self.avywen_lances = (self.avywen_lances + 3).min(6);
                    }
                    OP_ZHUANG => {
                        let in_ult = self.zhuang_ult_until > self.t;
                        mult = if in_ult {
                            op.combo_vals[0].max(5.4)
                        } else {
                            op.combo_mult.max(3.6)
                        };
                        if self.inflict_elem == ELEM_PULSE && self.inflict_stacks > 0 {
                            usp_gain += (self.inflict_stacks as f64) * 10.0;
                            self.inflict_elem = ELEM_NONE;
                            self.inflict_stacks = 0;
                            self.recent_events |= EV_CONSUME;
                        }
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0);
                    }
                    OP_TANGTANG => {
                        mult = op.combo_mult.max(2.4);
                        self.tang_vortex = (self.tang_vortex + 1).min(2);
                    }
                    OP_YVONNE => {
                        mult = op.combo_mult.max(6.0);
                        usp_gain = op.combo_usp.max(20.0);
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0);
                    }
                    OP_XAIHI => {
                        mult = op.combo_mult.max(2.4);
                        hit_elem = ELEM_CRYST;
                        if self.inflict_elem == ELEM_CRYST || self.frozen_until > self.t {
                            self.upsert_buff(TimedBuff {
                                id: 825,
                                kind: BK_ENEMY_VULN,
                                owner: 255,
                                elem: ELEM_CRYST,
                                value: 0.1,
                                expires_at: self.t + 5.0,
                            });
                        }
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
                    }
                    OP_LASTRITE => {
                        let layers = self.inflict_stacks.max(3);
                        self.last_consumed_stacks = layers;
                        self.inflict_elem = ELEM_NONE;
                        self.inflict_stacks = 0;
                        self.recent_events |= EV_CONSUME | EV_CRYST_CONSUMED;
                        self.upsert_buff(TimedBuff {
                            id: 830,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_CRYST,
                            value: 0.04 * (layers as f64),
                            expires_at: self.t + 15.0,
                        });
                        mult = op.combo_vals[2].max(3.2)
                            + op.combo_vals[3].max(2.4) * (layers as f64);
                        let ub = op.combo_vals[0].max(40.0);
                        let us = op.combo_vals[1].max(15.0);
                        usp_gain = ub + ((layers.saturating_sub(2)) as f64) * us;
                    }
                    OP_ARCLIGHT => {
                        mult = op.combo_mult.max(3.5);
                        sp_gain = op.combo_atb.max(10.0);
                        usp_gain = op.combo_usp.max(5.0);
                    }
                    OP_DAPAN => {
                        mult = op.combo_mult.max(6.5);
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 1, false);
                    }
                    OP_POGRANI => {
                        mult = op.combo_mult.max(5.14);
                        sp_gain = op.combo_atb.max(23.0);
                        if self.pograni_oaths > 0 {
                            self.pograni_oaths -= 1;
                            mult += if self.pograni_oaths == 0 { 4.5 } else { 1.0 };
                            sp_gain += if self.pograni_oaths == 0 { 40.0 } else { 10.0 };
                        }
                    }
                    OP_LIFENG => {
                        mult = op.combo_mult.max(4.8);
                        self.lifeng_combo_buff = true;
                    }
                    OP_ROSSI => {
                        let layers = self.inflict_stacks.max(1);
                        self.last_consumed_stacks = layers;
                        self.inflict_elem = ELEM_NONE;
                        self.inflict_stacks = 0;
                        self.recent_events |= EV_CONSUME;
                        mult = 4.5 + 0.6 * (layers as f64);
                        usp_gain = 20.0;
                        self.armor_break_stacks = (self.armor_break_stacks + 1).min(4);
                        self.upsert_buff(TimedBuff {
                            id: 835 + slot_idx as u16,
                            kind: BK_SELF_CRIT,
                            owner: slot_idx as u8,
                            elem: ELEM_ALL,
                            value: 0.25,
                            expires_at: self.t + 15.0,
                        });
                    }
                    OP_MINGHE => {
                        mult = op.combo_mult.max(3.6);
                        hit_elem = ELEM_PULSE;
                        self.minghe_enhanced = true;
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                    }
                    OP_ESTELLA => {
                        mult = 3.6 + if self.frozen_until > self.t { 6.3 } else { 0.0 };
                        self.upsert_buff(TimedBuff {
                            id: 840,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_PHYSICAL,
                            value: 0.15,
                            expires_at: self.t + 6.0,
                        });
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, false);
                    }
                    OP_CHEN => {
                        mult = op.combo_mult.max(2.7);
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, true);
                    }
                    OP_WULFGARD => {
                        mult = op.combo_mult.max(1.35);
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                    }
                    OP_BOUNDA => {
                        mult = op.combo_mult.max(3.8);
                        sp_gain = op.combo_atb.max(10.0);
                        let elem_apply = if self.inflict_elem == ELEM_CRYST {
                            ELEM_CRYST
                        } else {
                            ELEM_NATURAL
                        };
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, elem_apply);
                    }
                    OP_ANTAL => {
                        mult = op.combo_mult.max(3.4);
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                    }
                    _ => {}
                }

                if mult > 0.0 {
                    step_dmg += self.compute_damage(
                        slot_idx,
                        op,
                        panel,
                        req,
                        hit_elem,
                        mult,
                        2,
                        false,
                        0.0,
                        0.0,
                        false,
                    );
                }
                self.add_ult_energy(
                    slot_idx,
                    op.op_code,
                    usp_gain,
                    panel,
                    in_charge_axis,
                    is_primary_carry,
                );
                self.advance_time(0.55, zhuang_slot);
                if sp_gain > 0.0 {
                    self.add_sp(sp_gain, slot_idx, panel);
                }
                self.add_poise(op.combo_poise, panel, has_sweetpie);
                self.recent_events |= EV_OTHER_COMBO;
            }
            ACT_ULTIMATE_SKILL => {
                let mut dur = 1.4;
                self.ult_energy[slot_idx] = 0.0;
                self.ult_cd_ready_at[slot_idx] = self.t + op.ult_cd.max(15.0);
                self.ult_casts[slot_idx] = self.ult_casts[slot_idx].saturating_add(1);
                self.apply_weapon_and_suit_on_cast(slot_idx, panel, 3);

                let mut mult = op.ult_mult;
                let mut hit_elem = if op.ult_phys {
                    ELEM_PHYSICAL
                } else {
                    op.element
                };
                let mut sp_gain = op.ult_atb;
                let mut extra_crit_dmg = 0.0;

                match op.op_code {
                    OP_SWEETPIE => {
                        mult = op.ult_mult.max(6.0);
                        sp_gain = 30.0
                            + if req.micro.sweetpie_field_pickup {
                                self.sweetpie_food_field += 2;
                                0.0
                            } else {
                                20.0
                            };
                        hit_elem = ELEM_NATURAL;
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                    }
                    OP_TYPHOEA => {
                        self.typhoea_arrows = (self.typhoea_arrows + 2).min(4);
                        mult = op.ult_mult.max(14.0);
                    }
                    OP_LAEVAT => {
                        self.laevat_ult_until = self.t + 15.0;
                        mult = 0.0;
                    }
                    OP_ENDMIN => {
                        mult = op.ult_mult.max(8.0);
                        if self.endmin_crystal {
                            self.endmin_crystal = false;
                            self.recent_events |= EV_CONSUME;
                            mult += op.ult_vals[0].max(6.0);
                            if op.potential >= 3 {
                                self.ult_energy[slot_idx] =
                                    (self.ult_energy[slot_idx] + 15.0).min(self.ult_max[slot_idx]);
                            }
                        }
                    }
                    OP_GILBERTA => {
                        mult = op.ult_mult.max(7.5);
                        let vul = 0.3 + (self.armor_break_stacks as f64) * 0.1;
                        self.upsert_buff(TimedBuff {
                            id: 845,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_SPELL,
                            value: vul,
                            expires_at: self.t + 8.0,
                        });
                        self.trigger_changxi(panel);
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                    }
                    OP_JUE => {
                        mult = op.ult_mult.max(1.8);
                        self.jue_array_until = self.t + 20.0;
                        self.jue_cluster_hits = 0;
                        self.jue_p2_ready = false;
                        if !panel.stance_is_will {
                            self.upsert_buff(TimedBuff {
                                id: 850 + slot_idx as u16,
                                kind: BK_TEAM_AMP,
                                owner: slot_idx as u8,
                                elem: ELEM_SPELL,
                                value: 0.24,
                                expires_at: self.t + 15.0,
                            });
                            step_dmg +=
                                self.trigger_forced_anomaly(slot_idx, op, panel, req, 3, 15.0, 1.0);
                        } else {
                            let vul = (panel.will * 0.0002).min(0.128);
                            self.upsert_buff(TimedBuff {
                                id: 701,
                                kind: BK_ENEMY_VULN,
                                owner: 255,
                                elem: ELEM_CRYST,
                                value: vul,
                                expires_at: self.t + 10.0,
                            });
                            self.upsert_buff(TimedBuff {
                                id: 702,
                                kind: BK_ENEMY_VULN,
                                owner: 255,
                                elem: ELEM_NATURAL,
                                value: vul,
                                expires_at: self.t + 10.0,
                            });
                            self.trigger_changxi(panel);
                            let copy_e = if self.inflict_elem != ELEM_NONE {
                                self.inflict_elem
                            } else {
                                self.last_applied_spell_elem
                            };
                            if copy_e != ELEM_NONE {
                                step_dmg +=
                                    self.apply_arts_infliction(slot_idx, op, panel, req, copy_e);
                            }
                        }
                        if !req.micro.jue_prison_pull_and_detonate {
                            mult += 7.2;
                            self.jue_array_until = 0.0;
                        }
                    }
                    OP_TANGTANG => {
                        mult = op.ult_vals[0].max(3.2);
                        self.immobilize_until = self.immobilize_until.max(self.t + 3.0);
                        self.recent_events |= EV_CC_CONTROL;
                        if req.micro.tang_plunge_detonate {
                            self.tang_graphic_until = self.t + 4.0;
                            self.tang_natural_wave_pending = true;
                        } else {
                            mult += op.ult_vals[1].max(4.0);
                        }
                    }
                    OP_BOUNDA => {
                        mult = op.ult_mult.max(10.0);
                        if self.bounda_bomb_until > self.t {
                            self.bounda_bomb_until = 0.0;
                            mult += 4.2 * 1.3;
                            step_dmg += self.apply_arts_infliction(
                                slot_idx,
                                op,
                                panel,
                                req,
                                ELEM_NATURAL,
                            );
                        }
                        if (self.inflict_elem == ELEM_CRYST || self.inflict_elem == ELEM_NATURAL)
                            && self.inflict_stacks >= 2
                        {
                            let e = self.inflict_elem;
                            step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, e);
                        }
                    }
                    OP_CAMILLE => {
                        mult = op.ult_mult.max(6.0);
                        sp_gain = 40.0;
                        self.camille_hunt_until = self.t + 15.0;
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                    }
                    OP_MIFU => {
                        mult = op.ult_mult.max(8.0);
                        self.mifu_stage = 2;
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, true);
                    }
                    OP_XAIHI => {
                        mult = 0.0;
                        let amp_v = (0.24 + panel.wisd * 0.0003).min(0.36);
                        self.upsert_buff(TimedBuff {
                            id: 855,
                            kind: BK_TEAM_AMP,
                            owner: 255,
                            elem: ELEM_ALL,
                            value: amp_v,
                            expires_at: self.t + 12.0,
                        });
                        self.trigger_changxi(panel);
                    }
                    OP_LIINO => {
                        mult = op.ult_mult.max(9.6);
                        let amp_v = (0.12 + panel.will * 0.0004).min(0.32);
                        self.liino_high_song_until = self.t + 15.0;
                        self.upsert_buff(TimedBuff {
                            id: 710,
                            kind: BK_TEAM_ATK,
                            owner: 255,
                            elem: ELEM_ALL,
                            value: 0.1,
                            expires_at: self.t + 15.0,
                        });
                        self.upsert_buff(TimedBuff {
                            id: 860,
                            kind: BK_TEAM_AMP,
                            owner: 255,
                            elem: ELEM_ALL,
                            value: amp_v,
                            expires_at: self.t + 15.0,
                        });
                        self.trigger_changxi(panel);
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0);
                    }
                    OP_ANTAL => {
                        mult = 0.0;
                        self.upsert_buff(TimedBuff {
                            id: 865,
                            kind: BK_TEAM_AMP,
                            owner: 255,
                            elem: ELEM_ALL,
                            value: 0.2,
                            expires_at: self.t + 12.0,
                        });
                        self.trigger_changxi(panel);
                    }
                    OP_JSSPSI => {
                        mult = op.ult_mult.max(5.0);
                        let amp_v = op.ult_vals[0].max(0.36);
                        self.upsert_buff(TimedBuff {
                            id: 870,
                            kind: BK_TEAM_AMP,
                            owner: 255,
                            elem: ELEM_CRYST,
                            value: amp_v,
                            expires_at: self.t + 12.0,
                        });
                        self.upsert_buff(TimedBuff {
                            id: 871,
                            kind: BK_TEAM_AMP,
                            owner: 255,
                            elem: ELEM_FIRE,
                            value: amp_v,
                            expires_at: self.t + 12.0,
                        });
                        self.trigger_changxi(panel);
                        if self.combo_ready_at[0] > self.t {
                            self.combo_ready_at[0] = (self.combo_ready_at[0] - 20.0).max(self.t);
                        }
                    }
                    OP_LASTRITE => {
                        mult = op.ult_mult.max(16.0);
                        self.add_ult_energy(slot_idx, op.op_code, 10.0, panel, false, true);
                    }
                    OP_ZHUANG => {
                        mult = 0.0;
                        self.zhuang_ult_until = self.t + 25.0;
                        self.zhuang_free_battle_ready = true;
                    }
                    OP_ARCLIGHT => {
                        mult = op.ult_mult.max(9.0);
                        let _ = self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                        if self.inflict_elem == ELEM_PULSE {
                            self.inflict_elem = ELEM_NONE;
                            self.inflict_stacks = 0;
                            self.recent_events |= EV_CONSUME;
                        }
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0);
                    }
                    OP_AVYWENNA => {
                        mult = op.ult_mult.max(9.5);
                        self.avywen_strong_lance = true;
                        self.upsert_buff(TimedBuff {
                            id: 875,
                            kind: BK_ENEMY_RES,
                            owner: 255,
                            elem: ELEM_PULSE,
                            value: 20.0,
                            expires_at: self.t + 8.0,
                        });
                    }
                    OP_YVONNE => {
                        dur = 2.6;
                        let hf = self.frozen_until > self.t;
                        if hf {
                            self.frozen_until = 0.0;
                            self.recent_events |= EV_CONSUME;
                        }
                        mult = op.ult_vals[0].max(7.0)
                            + if hf { op.ult_vals[1].max(6.0) } else { 0.0 };
                        extra_crit_dmg = 0.4;
                        self.recent_events |= EV_LAST_COMBO;
                    }
                    OP_LIFENG => {
                        mult = 8.0 + if self.lifeng_combo_buff { 6.0 } else { 0.0 };
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, true);
                    }
                    OP_POGRANI => {
                        mult = 5.0;
                        self.pograni_oaths = 5;
                        sp_gain += 20.0;
                    }
                    OP_CHEN => {
                        mult = op.ult_mult.max(15.09);
                    }
                    OP_ROSSI => {
                        mult = 16.0;
                        extra_crit_dmg = 0.3;
                        step_dmg +=
                            self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                    }
                    OP_AKEKURI => {
                        mult = 0.0;
                        sp_gain = 80.0;
                    }
                    OP_MIMINO => {
                        mult = op.ult_mult.max(13.2);
                        let vul = (0.1 + panel.will * 0.0002).min(0.22);
                        self.upsert_buff(TimedBuff {
                            id: 880,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_PHYSICAL,
                            value: vul,
                            expires_at: self.t + 12.0,
                        });
                        self.trigger_changxi(panel);
                        step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, 0, true);
                    }
                    OP_WULFGARD => {
                        mult = op.ult_mult.max(3.6);
                        step_dmg +=
                            self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 5.0, 1.0);
                    }
                    _ => {}
                }

                if mult > 0.0 {
                    step_dmg += self.compute_damage(
                        slot_idx,
                        op,
                        panel,
                        req,
                        hit_elem,
                        mult,
                        3,
                        false,
                        extra_crit_dmg,
                        0.0,
                        true,
                    );
                }
                self.advance_time(dur, zhuang_slot);
                if sp_gain > 0.0 {
                    self.add_sp(sp_gain, slot_idx, panel);
                }
                self.add_poise(op.ult_poise, panel, has_sweetpie);
            }
            _ => {}
        }

        self.total_damage += step_dmg;
        if !in_charge_axis {
            self.burst_damage += step_dmg;
            self.burst_duration += self.t - t_start;
        }
    }
}

fn detect_contract(req: &CombatSolveRequest, panels: &[PanelSpec; 4]) -> TeamContract {
    let pc_code = req.slots[req.primary_carry_slot].op_code;
    let has = |c: u8| req.slots.iter().any(|s| s.op_code == c);
    if pc_code == OP_LASTRITE || (has(OP_LASTRITE) && !has(OP_YVONNE)) {
        return TeamContract::CrystStack;
    }
    if pc_code == OP_YVONNE || has(OP_YVONNE) {
        return TeamContract::CrystFreeze;
    }
    if pc_code == OP_LAEVAT || has(OP_LAEVAT) {
        return TeamContract::FireMolten;
    }
    if pc_code == OP_ZHUANG || has(OP_ZHUANG) {
        return TeamContract::PulseConduct;
    }
    if pc_code == OP_TYPHOEA
        || (pc_code == OP_JUE && !panels[req.primary_carry_slot].stance_is_will)
    {
        return TeamContract::NaturalBurst;
    }
    if req.slots[req.primary_carry_slot].element == ELEM_PHYSICAL {
        return TeamContract::PhysicalBreak;
    }
    TeamContract::General
}

fn combo_order_prio(op_code: u8, stance_is_will: bool) -> i32 {
    match op_code {
        OP_TANGTANG => 102,
        OP_JUE if stance_is_will => 100,
        OP_SWEETPIE => 94,
        OP_ARCLIGHT => 93,
        OP_CHEN | OP_MINGHE => 92,
        OP_XAIHI => 91,
        OP_LIINO => 90,
        OP_ENDMIN => 89,
        OP_MIMINO => 88,
        OP_LIFENG => 87,
        OP_CAMILLE => 86,
        OP_POGRANI => 85,
        OP_JSSPSI => 84,
        OP_TYPHOEA => 82,
        OP_JUE => 80,
        OP_LAEVAT => 78,
        OP_YVONNE => 76,
        OP_AVYWENNA => 75,
        OP_PERLICA => 74,
        OP_ZHUANG => 65,
        OP_LASTRITE => 62,
        OP_DAPAN | OP_MIFU | OP_ROSSI => 60,
        _ => 70,
    }
}

fn plan_and_simulate_standard(
    req: &CombatSolveRequest,
    panels: &[PanelSpec; 4],
    hot: bool,
    record_steps: bool,
) -> SimSummary {
    let n = req.slots.len().min(4);
    let mut rt = FastSimState::new(req, panels, hot);
    let contract = detect_contract(req, panels);

    let find_slot = |code: u8| req.slots.iter().position(|s| s.op_code == code);
    let jsspsi_slot = find_slot(OP_JSSPSI);
    let lastrite_slot = find_slot(OP_LASTRITE);
    let tang_slot = find_slot(OP_TANGTANG);
    let jue_slot = find_slot(OP_JUE);
    let liino_slot = find_slot(OP_LIINO);
    let sweetpie_slot = find_slot(OP_SWEETPIE);
    let camille_slot = find_slot(OP_CAMILLE);
    let bounda_slot = find_slot(OP_BOUNDA);
    let laevat_slot = find_slot(OP_LAEVAT);
    let zhuang_slot = find_slot(OP_ZHUANG);
    let perlica_slot = find_slot(OP_PERLICA);
    let arclight_slot = find_slot(OP_ARCLIGHT);
    let yvonne_slot = find_slot(OP_YVONNE);
    let ardelia_slot = find_slot(OP_ARDELIA);
    let lifeng_slot = find_slot(OP_LIFENG);
    let mifu_slot = find_slot(OP_MIFU);

    let is_jue_will = jue_slot.map(|j| panels[j].stance_is_will).unwrap_or(false);
    let jsspsi_battle_elem = if req.slots[0].element == ELEM_FIRE {
        ELEM_FIRE
    } else {
        ELEM_CRYST
    };

    struct PlanTrack {
        steps: Vec<StepCompact>,
        recent_steps: [StepCompact; 64],
        step_len: usize,
        current_charge_round: u8,
        completed_charge_rounds: u8,
        round_milestone_pending: bool,
        steps_in_round: usize,
        round_start_time: f64,
    }

    let mut tr = PlanTrack {
        steps: if record_steps {
            Vec::with_capacity(48)
        } else {
            Vec::new()
        },
        recent_steps: [StepCompact {
            slot: 0,
            kind: 255,
            phase: 0,
            round_idx: 1,
            wait_tenths: 0,
        }; 64],
        step_len: 0,
        current_charge_round: 1,
        completed_charge_rounds: 0,
        round_milestone_pending: false,
        steps_in_round: 0,
        round_start_time: 0.0,
    };

    let mut burst_cycle_armed = hot;
    let mut primary_ult_fired = false;
    let mut jsspsi_ink_setup_in_burst = false;
    let mut completed_bursts = 0usize;
    let mut align_wait_since: Option<f64> = None;

    let target_charge_rounds = if hot { 0 } else { req.charge_rounds };
    let single_cycle_auto = req.horizon_seconds <= 0.0;
    let max_time_limit = if single_cycle_auto {
        88.0
    } else {
        req.horizon_seconds
    };

    let is_ult_ready = |rt_ref: &FastSimState, s: usize| {
        rt_ref.ult_energy[s] >= rt_ref.ult_max[s] - 1e-6 && rt_ref.ult_cd_ready_at[s] <= rt_ref.t
    };

    let push_exec = |tr_ref: &mut PlanTrack,
                     rt_ref: &mut FastSimState,
                     slot: usize,
                     kind: u8,
                     phase: u8,
                     wait_sec: Option<f64>| {
        let is_burst = phase == PH_SETUP || phase == PH_BURST;
        let round_idx = if is_burst {
            0
        } else {
            tr_ref.current_charge_round
        };
        let wait_tenths = wait_sec
            .map(|w| (w * 10.0).round().max(4.0) as u16)
            .unwrap_or(0);
        let sc = StepCompact {
            slot: slot as u8,
            kind,
            phase,
            round_idx,
            wait_tenths,
        };
        let prev_swords = rt_ref.zhuang_swords;
        let prev_molten = rt_ref.laevat_molten;
        rt_ref.exec_step(
            sc,
            req,
            panels,
            zhuang_slot,
            tang_slot,
            lastrite_slot,
            sweetpie_slot.is_some(),
        );
        if tr_ref.step_len < 64 {
            tr_ref.recent_steps[tr_ref.step_len] = sc;
        }
        tr_ref.step_len += 1;
        if record_steps {
            tr_ref.steps.push(sc);
        }

        if !is_burst {
            tr_ref.steps_in_round += 1;
            let opc = req.slots[slot].op_code;
            match contract {
                TeamContract::CrystStack => {
                    if opc == OP_LASTRITE && kind == ACT_COMBO_SKILL {
                        tr_ref.round_milestone_pending = true;
                    }
                }
                TeamContract::FireMolten => {
                    if opc == OP_LAEVAT
                        && kind == ACT_BATTLE_SKILL
                        && prev_molten >= 4
                        && rt_ref.laevat_molten == 0
                    {
                        tr_ref.round_milestone_pending = true;
                    }
                }
                TeamContract::PulseConduct => {
                    if opc == OP_ZHUANG
                        && kind == ACT_BATTLE_SKILL
                        && rt_ref.zhuang_swords > prev_swords
                    {
                        let per_cool = perlica_slot
                            .map(|ps| rt_ref.combo_ready_at[ps] > rt_ref.t + 2.0)
                            .unwrap_or(true);
                        let zh_cool = rt_ref.combo_ready_at[slot] > rt_ref.t + 2.0;
                        if (tr_ref.current_charge_round == 1
                            && rt_ref.zhuang_swords >= 4
                            && per_cool
                            && zh_cool)
                            || rt_ref.zhuang_swords >= 9
                        {
                            tr_ref.round_milestone_pending = true;
                        }
                    }
                }
                TeamContract::CrystFreeze => {
                    if opc == OP_YVONNE && kind == ACT_COMBO_SKILL {
                        tr_ref.round_milestone_pending = true;
                    }
                }
                _ => {
                    if tr_ref.steps_in_round >= 6
                        && rt_ref.t - tr_ref.round_start_time >= 7.5
                        && ((opc == OP_TYPHOEA && kind == ACT_BATTLE_SKILL)
                            || (opc == OP_JUE && kind == ACT_BATTLE_SKILL)
                            || (opc == OP_SWEETPIE && kind == ACT_BATTLE_SKILL)
                            || (opc == OP_POGRANI && kind == ACT_COMBO_SKILL)
                            || (opc == OP_ENDMIN && kind == ACT_BATTLE_SKILL)
                            || tr_ref.steps_in_round >= 9)
                    {
                        tr_ref.round_milestone_pending = true;
                    }
                }
            }
        }
    };

    while rt.t < max_time_limit && tr.step_len < 80 {
        if single_cycle_auto && completed_bursts >= 1 && !burst_cycle_armed {
            break;
        }
        let driver = if let Some(ls) = laevat_slot.filter(|_| rt.laevat_ult_until > rt.t) {
            ls
        } else if let Some(zs) = zhuang_slot.filter(|_| rt.zhuang_ult_until > rt.t) {
            zs
        } else if let Some(ys) = yvonne_slot.filter(|_| rt.yvonne_instant_heavy) {
            ys
        } else {
            req.main_control_slot.min(n - 1)
        };

        // 0a. Tangtang plunge detonation
        let hold_plunge = burst_cycle_armed
            && contract == TeamContract::CrystStack
            && is_jue_will
            && rt.tang_graphic_until > rt.t + 1.45
            && jue_slot
                .map(|j| is_ult_ready(&rt, j) || rt.check_combo_ready(j, req, panels))
                .unwrap_or(false);
        if req.micro.tang_plunge_detonate && rt.tang_graphic_until > rt.t && !hold_plunge {
            push_exec(
                &mut tr,
                &mut rt,
                driver,
                ACT_PLUNGING_ATTACK,
                if burst_cycle_armed { PH_BURST } else { PH_CHARGE },
                None,
            );
            continue;
        }

        // 0b. Jue P2
        if let Some(js) = jue_slot {
            if req.micro.jue_prison_pull_and_detonate && rt.jue_p2_ready {
                push_exec(&mut tr, &mut rt, js, ACT_ULTIMATE_P2, PH_BURST, None);
                continue;
            }
        }

        // 0c. Camille 0-SP Hunt
        if let Some(cs) = camille_slot {
            if req.micro.early_bomb_and_derived_tech && rt.camille_hunt_until > rt.t {
                push_exec(
                    &mut tr,
                    &mut rt,
                    cs,
                    ACT_BATTLE_SKILL,
                    if burst_cycle_armed { PH_BURST } else { PH_CHARGE },
                    None,
                );
                continue;
            }
        }

        // 0d. Jsspsi Qimo
        if let Some(js) = jsspsi_slot {
            if req.micro.jsspsi_ink_soul_detonate
                && rt.jsspsi_stage == 1
                && rt.jsspsi_ink_until > rt.t
                && rt.sp >= 15.0
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    js,
                    ACT_BATTLE_SKILL,
                    if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                    None,
                );
                continue;
            }
        }

        // 2. Ready Combos
        let mut best_combo: Option<(usize, i32)> = None;
        for i in 0..n {
            if !rt.check_combo_ready(i, req, panels) {
                continue;
            }
            // Hold Last Rite 噬冬 at 3 Cryo stacks if 4th stack is right there
            if req.slots[i].op_code == OP_LASTRITE
                && !burst_cycle_armed
                && rt.inflict_elem == ELEM_CRYST
                && rt.inflict_stacks == 3
            {
                let hold = rt.lastrite_infusion_until > rt.t
                    || (req.micro.tang_plunge_detonate && rt.tang_graphic_until > rt.t)
                    || (rt.sp >= 85.0
                        && (tang_slot.is_some()
                            || rt.lastrite_infusion_until <= rt.t
                            || (jsspsi_slot.is_some()
                                && jsspsi_battle_elem == ELEM_CRYST
                                && rt.jsspsi_ink_until <= rt.t)));
                if hold {
                    continue;
                }
            }
            let pr = combo_order_prio(req.slots[i].op_code, panels[i].stance_is_will);
            if best_combo.map(|(_, bp)| pr > bp).unwrap_or(true) {
                best_combo = Some((i, pr));
            }
        }
        if let Some((cs, _)) = best_combo {
            push_exec(
                &mut tr,
                &mut rt,
                cs,
                ACT_COMBO_SKILL,
                if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                None,
            );
            continue;
        }

        // Evaluate Burst Axis readiness
        let carry_ready = is_ult_ready(&rt, req.primary_carry_slot);
        let next_completed = tr.completed_charge_rounds + u8::from(tr.round_milestone_pending);
        let rounds_ok = target_charge_rounds == 0 || next_completed >= target_charge_rounds;
        let zhuang_ok = !(contract == TeamContract::PulseConduct
            && req.slots[req.primary_carry_slot].op_code == OP_ZHUANG
            && (perlica_slot.is_some() || arclight_slot.is_some())
            && target_charge_rounds == 0)
            || rt.zhuang_swords >= 9
            || rt.t >= 38.0;

        let cryst_clean = contract != TeamContract::CrystStack
            || tr.round_milestone_pending
            || rt.inflict_elem != ELEM_CRYST
            || rt.t >= 48.0;

        if carry_ready && rounds_ok && zhuang_ok && cryst_clean && !burst_cycle_armed {
            let cryst_top_off = contract == TeamContract::CrystStack
                && tang_slot.is_some()
                && (0..n).all(|i| {
                    i == req.primary_carry_slot
                        || req.slots[i].ult_rule != ULT_ALIGN_BURST
                        || rt.ult_energy[i] / rt.ult_max[i] >= 0.82
                });
            let nearly_ready = !cryst_top_off
                && (0..n).any(|i| {
                    if i == req.primary_carry_slot || req.slots[i].ult_rule != ULT_ALIGN_BURST {
                        return false;
                    }
                    let pct = rt.ult_energy[i] / rt.ult_max[i];
                    (0.78..1.0).contains(&pct)
                });
            if nearly_ready && align_wait_since.is_none() {
                align_wait_since = Some(rt.t);
            }
            let wait_briefly = nearly_ready
                && align_wait_since
                    .map(|ws| rt.t - ws < 3.6)
                    .unwrap_or(false);
            if !wait_briefly {
                if contract == TeamContract::CrystStack
                    && tang_slot.is_some()
                    && rt.inflict_elem == ELEM_NONE
                    && rt.t + 6.0 < max_time_limit
                {
                    let sp_w = ((100.0 - rt.sp) / SP_NATURAL_REGEN_PER_SEC).max(0.0);
                    let raw_t_rem = if rt.tang_vortex == 0 {
                        tang_slot
                            .map(|ts| (rt.combo_ready_at[ts] - rt.t - 1.05).max(0.0))
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let t_cd_w = if raw_t_rem <= 3.5 { raw_t_rem } else { 0.0 };
                    let pre_w = sp_w.max(t_cd_w);
                    if pre_w > 0.2 {
                        push_exec(
                            &mut tr,
                            &mut rt,
                            driver,
                            ACT_WAIT_SP,
                            PH_READY,
                            Some(pre_w + 0.05),
                        );
                        continue;
                    }
                }
                tr.round_milestone_pending = false;
                burst_cycle_armed = true;
                primary_ult_fired = false;
                jsspsi_ink_setup_in_burst = false;
            }
        }

        if !burst_cycle_armed && tr.round_milestone_pending && !carry_ready {
            if contract == TeamContract::CrystStack {
                let lr_rem = lastrite_slot
                    .map(|lrs| (rt.combo_ready_at[lrs] - rt.t - 2.5).max(0.0))
                    .unwrap_or(0.0);
                let tang_rem = tang_slot
                    .map(|ts| (rt.combo_ready_at[ts] - rt.t - 2.5).max(0.0))
                    .unwrap_or(0.0);
                let target_sp = if jsspsi_slot.is_some()
                    && jsspsi_battle_elem == ELEM_CRYST
                    && rt.jsspsi_ink_until <= rt.t + 1.5
                {
                    175.0
                } else {
                    100.0
                };
                let sp_rem = ((target_sp - rt.sp) / SP_NATURAL_REGEN_PER_SEC).max(0.0);
                let wait_next = lr_rem.max(tang_rem).max(sp_rem);
                if wait_next > 0.25 && rt.t + wait_next < max_time_limit - 4.0 {
                    push_exec(
                        &mut tr,
                        &mut rt,
                        driver,
                        ACT_WAIT_SP,
                        PH_CHARGE,
                        Some(wait_next + 0.12),
                    );
                    continue;
                }
            }
            tr.round_milestone_pending = false;
            tr.completed_charge_rounds += 1;
            tr.current_charge_round += 1;
            tr.steps_in_round = 0;
            tr.round_start_time = rt.t;
        }

        // 2b. Sweetpie pickup
        if let Some(ss) = sweetpie_slot {
            if req.micro.sweetpie_field_pickup
                && (rt.sweetpie_food_field > 0
                    || (rt.sweetpie_weapons_field >= 2 && rt.sweetpie_hot_nature < 3)
                    || (rt.sweetpie_weapons_held == 0 && rt.sweetpie_weapons_field > 0))
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    ss,
                    ACT_FIELD_PICKUP,
                    if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                    None,
                );
                continue;
            }
        }

        // 2c. Jue Wisd early prison detonation
        if let Some(js) = jue_slot {
            if !is_jue_will
                && req.micro.jue_prison_pull_and_detonate
                && rt.jue_prison_until > rt.t + 0.3
                && rt.sp >= 100.0
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    js,
                    ACT_BATTLE_SKILL,
                    if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                    None,
                );
                continue;
            }
        }

        // 2d. Tactical Heavy-Strike Weaves
        if rt.lastrite_infusion_until > rt.t {
            push_exec(
                &mut tr,
                &mut rt,
                driver,
                ACT_ATTACK_CHAIN,
                if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                None,
            );
            continue;
        }
        if let Some(ys) = yvonne_slot {
            if rt.yvonne_instant_heavy
                || (rt.frozen_until > rt.t && rt.combo_ready_at[ys] <= rt.t)
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    driver,
                    ACT_ATTACK_CHAIN,
                    if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                    None,
                );
                continue;
            }
        }
        if contract == TeamContract::FireMolten
            && laevat_slot.is_some()
            && rt.inflict_elem == ELEM_FIRE
            && (rt.inflict_stacks >= 2 || (rt.laevat_molten == 3 && rt.inflict_stacks >= 1))
            && rt.laevat_molten < 4
        {
            push_exec(
                &mut tr,
                &mut rt,
                driver,
                ACT_ATTACK_CHAIN,
                if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                None,
            );
            continue;
        }
        if let Some(zs) = zhuang_slot {
            if contract == TeamContract::PulseConduct
                && rt.conduct_until <= rt.t
                && ((rt.inflict_elem == ELEM_PULSE
                    && rt.inflict_stacks >= 1
                    && rt.combo_ready_at[zs] <= rt.t)
                    || perlica_slot
                        .map(|ps| {
                            rt.combo_ready_at[ps] <= rt.t && rt.combo_ready_at[zs] > rt.t + 1.5
                        })
                        .unwrap_or(false))
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    driver,
                    ACT_ATTACK_CHAIN,
                    if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                    None,
                );
                continue;
            }
            if contract == TeamContract::PulseConduct
                && !burst_cycle_armed
                && rt.zhuang_swords >= 6
                && rt.zhuang_swords < 9
                && rt.conduct_until > rt.t
                && rt.conduct_level == 1
                && perlica_slot
                    .map(|ps| rt.combo_ready_at[ps] <= rt.t)
                    .unwrap_or(false)
            {
                push_exec(&mut tr, &mut rt, driver, ACT_ATTACK_CHAIN, PH_CHARGE, None);
                continue;
            }
        }
        if rt.xaihi_crystal_charges > 0 {
            push_exec(
                &mut tr,
                &mut rt,
                driver,
                ACT_ATTACK_CHAIN,
                if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                None,
            );
            continue;
        }
        if let Some(lfs) = lifeng_slot {
            if contract == TeamContract::PhysicalBreak
                && rt.combo_ready_at[lfs] <= rt.t
                && (rt.fracture_until > rt.t || rt.has_phys_vuln())
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    driver,
                    ACT_ATTACK_CHAIN,
                    if burst_cycle_armed { PH_SETUP } else { PH_CHARGE },
                    None,
                );
                continue;
            }
        }

        // 2e. Liino exact top-off toggle
        if let Some(lns) = liino_slot {
            if req.micro.liino_toggle_charge
                && !burst_cycle_armed
                && rt.sp >= 25.0
                && rt.liino_toggle_cd_until <= rt.t
                && rt.t > 4.0
                && req.slots[req.primary_carry_slot].op_code != OP_LASTRITE
            {
                let cap = rt.ult_max[req.primary_carry_slot];
                let cur = rt.ult_energy[req.primary_carry_slot];
                let one_g = 1.625 * panels[req.primary_carry_slot].ult_charge_eff;
                if cur < cap && cap - cur <= one_g * 2.5 {
                    push_exec(&mut tr, &mut rt, lns, ACT_LIINO_TOGGLE, PH_READY, None);
                    continue;
                }
            }
        }

        // 4. Burst Axis
        if burst_cycle_armed {
            if let Some(js) = jsspsi_slot {
                if !primary_ult_fired
                    && !jsspsi_ink_setup_in_burst
                    && rt.jsspsi_ink_until <= rt.t
                    && rt.sp >= 100.0
                    && (contract != TeamContract::FireMolten || jsspsi_battle_elem == ELEM_FIRE)
                    && (contract != TeamContract::CrystStack || jsspsi_battle_elem == ELEM_CRYST)
                {
                    jsspsi_ink_setup_in_burst = true;
                    push_exec(&mut tr, &mut rt, js, ACT_BATTLE_SKILL, PH_SETUP, None);
                    continue;
                }
            }

            if contract == TeamContract::CrystStack && !primary_ult_fired {
                if let Some(ts) = tang_slot {
                    let tang_need_ult = !is_ult_ready(&rt, ts) && rt.ult_cd_ready_at[ts] <= rt.t;
                    let jsspsi_need_ult = jsspsi_slot
                        .map(|j| !is_ult_ready(&rt, j) && rt.ult_cd_ready_at[j] <= rt.t)
                        .unwrap_or(false);
                    let need_tang_seed =
                        rt.inflict_elem == ELEM_NONE || tang_need_ult || jsspsi_need_ult;
                    if need_tang_seed {
                        let already_cast = (0..tr.step_len.min(64)).rev().any(|k| {
                            let st = tr.recent_steps[k];
                            st.round_idx == 0
                                && st.slot == ts as u8
                                && st.kind == ACT_BATTLE_SKILL
                        });
                        if !already_cast {
                            let sp_w = ((100.0 - rt.sp) / SP_NATURAL_REGEN_PER_SEC).max(0.0);
                            let raw_cd_w = if rt.tang_vortex == 0 {
                                (rt.combo_ready_at[ts] - rt.t - 1.05).max(0.0)
                            } else {
                                0.0
                            };
                            let cd_w = if raw_cd_w <= 3.5 { raw_cd_w } else { 0.0 };
                            let nw = sp_w.max(cd_w);
                            if nw > 0.15 {
                                push_exec(
                                    &mut tr,
                                    &mut rt,
                                    driver,
                                    ACT_WAIT_SP,
                                    PH_SETUP,
                                    Some(nw + 0.05),
                                );
                            } else {
                                push_exec(&mut tr, &mut rt, ts, ACT_BATTLE_SKILL, PH_SETUP, None);
                            }
                            continue;
                        }
                    }
                }
            }

            if contract == TeamContract::CrystStack {
                if let Some(js) = jsspsi_slot {
                    if (req.slots[js].role == ROLE_SUPPORT || req.slots[js].role == ROLE_BATTERY)
                        && is_ult_ready(&rt, js)
                    {
                        push_exec(&mut tr, &mut rt, js, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                        continue;
                    }
                }
                if let Some(ts) = tang_slot {
                    if req.primary_carry_slot != ts && is_ult_ready(&rt, ts) {
                        push_exec(&mut tr, &mut rt, ts, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                        continue;
                    }
                }
            }

            let mut best_sup_ult: Option<(usize, i32)> = None;
            for i in 0..n {
                let r = req.slots[i].role;
                if (r != ROLE_SUPPORT && r != ROLE_BATTERY) || !is_ult_ready(&rt, i) {
                    continue;
                }
                let pr = match req.slots[i].op_code {
                    OP_JSSPSI => 98,
                    OP_JUE => 96,
                    OP_GILBERTA | OP_XAIHI | OP_LIINO => 90,
                    _ => 85,
                };
                if best_sup_ult.map(|(_, bp)| pr > bp).unwrap_or(true) {
                    best_sup_ult = Some((i, pr));
                }
            }
            if let Some((su, _)) = best_sup_ult {
                push_exec(&mut tr, &mut rt, su, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                continue;
            }

            if let Some(ts) = tang_slot {
                if req.primary_carry_slot != ts && is_ult_ready(&rt, ts) {
                    push_exec(&mut tr, &mut rt, ts, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                    continue;
                }
            }

            // 4d. Pre-burst setups
            if req.slots[req.primary_carry_slot].op_code == OP_YVONNE
                && is_ult_ready(&rt, req.primary_carry_slot)
                && rt.frozen_until <= rt.t
                && (rt.inflict_elem == ELEM_CRYST || rt.inflict_elem == ELEM_NATURAL)
                && rt.inflict_stacks >= 1
                && rt.sp >= 100.0
            {
                push_exec(
                    &mut tr,
                    &mut rt,
                    req.primary_carry_slot,
                    ACT_BATTLE_SKILL,
                    PH_SETUP,
                    None,
                );
                continue;
            }
            if let (Some(lrs), Some(ts)) = (lastrite_slot, tang_slot) {
                if req.primary_carry_slot == lrs
                    && is_ult_ready(&rt, lrs)
                    && rt.inflict_elem == ELEM_CRYST
                    && rt.inflict_stacks == 2
                    && rt.combo_ready_at[lrs] <= rt.t
                    && rt.sp >= 100.0
                {
                    push_exec(&mut tr, &mut rt, ts, ACT_BATTLE_SKILL, PH_SETUP, None);
                    continue;
                }
            }
            if let Some(ss) = sweetpie_slot {
                if rt.sweetpie_hot_nature >= 3 && rt.sp >= 100.0 {
                    push_exec(&mut tr, &mut rt, ss, ACT_BATTLE_SKILL, PH_SETUP, None);
                    continue;
                }
            }
            if let Some(bs) = bounda_slot {
                if req.micro.early_bomb_and_derived_tech
                    && rt.bounda_bomb_until <= rt.t
                    && is_ult_ready(&rt, bs)
                    && rt.sp >= 100.0
                {
                    push_exec(&mut tr, &mut rt, bs, ACT_BATTLE_SKILL, PH_SETUP, None);
                    continue;
                }
            }
            if let Some(ads) = ardelia_slot {
                if rt.corrupt_until > rt.t && rt.sp >= 100.0 && !rt.has_active_buff(790) {
                    push_exec(&mut tr, &mut rt, ads, ACT_BATTLE_SKILL, PH_SETUP, None);
                    continue;
                }
            }

            // 4e. Sub-DPS then Primary Carry Ultimates
            let mut ready_dps: Option<usize> = None;
            for i in 0..n {
                let r = req.slots[i].role;
                if i != req.primary_carry_slot
                    && (r == ROLE_MAIN_DPS || r == ROLE_SUB_DPS)
                    && is_ult_ready(&rt, i)
                {
                    ready_dps = Some(i);
                    break;
                }
            }
            if ready_dps.is_none() && is_ult_ready(&rt, req.primary_carry_slot) {
                ready_dps = Some(req.primary_carry_slot);
            }
            if let Some(du) = ready_dps {
                if du == req.primary_carry_slot {
                    primary_ult_fired = true;
                }
                push_exec(&mut tr, &mut rt, du, ACT_ULTIMATE_SKILL, PH_BURST, None);
                continue;
            }

            // 4f. Post-Ult follow-ups
            if let Some(zs) = zhuang_slot {
                if rt.zhuang_ult_until > rt.t && (rt.zhuang_free_battle_ready || rt.sp >= 100.0) {
                    let casts = (0..tr.step_len.min(64))
                        .filter(|&k| {
                            let st = tr.recent_steps[k];
                            st.phase == PH_BURST && st.slot == zs as u8 && st.kind == ACT_BATTLE_SKILL
                        })
                        .count();
                    if rt.zhuang_free_battle_ready || casts < 2 {
                        push_exec(&mut tr, &mut rt, zs, ACT_BATTLE_SKILL, PH_BURST, None);
                        continue;
                    }
                }
            }
            if let Some(ls) = laevat_slot {
                if rt.laevat_ult_until > rt.t {
                    let l_steps = (0..tr.step_len.min(64))
                        .filter(|&k| {
                            let st = tr.recent_steps[k];
                            st.phase == PH_BURST && st.slot == ls as u8
                        })
                        .count();
                    if l_steps < 5 {
                        let kind = if rt.sp >= 100.0 && (rt.laevat_molten >= 4 || l_steps >= 4) {
                            ACT_BATTLE_SKILL
                        } else {
                            ACT_ATTACK_CHAIN
                        };
                        push_exec(&mut tr, &mut rt, ls, kind, PH_BURST, None);
                        continue;
                    }
                }
            }
            if req.slots[req.primary_carry_slot].op_code == OP_TYPHOEA
                && primary_ult_fired
                && rt.typhoea_arrows >= 2
                && rt.sp >= 100.0
            {
                let casts = (0..tr.step_len.min(64))
                    .filter(|&k| {
                        let st = tr.recent_steps[k];
                        st.phase == PH_BURST
                            && st.slot == req.primary_carry_slot as u8
                            && st.kind == ACT_BATTLE_SKILL
                    })
                    .count();
                if casts < 2 {
                    push_exec(
                        &mut tr,
                        &mut rt,
                        req.primary_carry_slot,
                        ACT_BATTLE_SKILL,
                        PH_BURST,
                        None,
                    );
                    continue;
                }
            }
            if jue_slot.is_some()
                && req.micro.jue_prison_pull_and_detonate
                && rt.jue_array_until > rt.t
                && rt.jue_cluster_hits < 2
            {
                push_exec(&mut tr, &mut rt, driver, ACT_ATTACK_CHAIN, PH_BURST, None);
                continue;
            }
            if let Some(js) = jsspsi_slot {
                if req.micro.jsspsi_ink_soul_detonate
                    && rt.jsspsi_soul_active
                    && rt.jsspsi_ink_pool > 0.0
                {
                    push_exec(&mut tr, &mut rt, js, ACT_STANCE_CANCEL, PH_BURST, None);
                    continue;
                }
            }
            if let Some(lns) = liino_slot {
                if req.micro.liino_toggle_charge
                    && rt.liino_high_song_until > rt.t + 2.5
                    && rt.sp >= 25.0
                {
                    push_exec(&mut tr, &mut rt, lns, ACT_LIINO_TOGGLE, PH_BURST, None);
                    continue;
                }
            }

            burst_cycle_armed = false;
            primary_ult_fired = false;
            jsspsi_ink_setup_in_burst = false;
            align_wait_since = None;
            completed_bursts += 1;
            if single_cycle_auto {
                break;
            }
        }

        // 5. ASAP Ultimates
        if let Some(asap) = (0..n).find(|&i| req.slots[i].ult_rule == ULT_ASAP && is_ult_ready(&rt, i))
        {
            push_exec(&mut tr, &mut rt, asap, ACT_ULTIMATE_SKILL, PH_CHARGE, None);
            continue;
        }

        // 6. Charge Axis Battle Skills
        if let Some(lns) = liino_slot {
            if rt.liino_singing_until <= rt.t && rt.liino_high_song_until <= rt.t && rt.sp >= 25.0 {
                push_exec(&mut tr, &mut rt, lns, ACT_BATTLE_SKILL, PH_CHARGE, None);
                continue;
            }
            if req.micro.liino_toggle_charge
                && rt.liino_toggle_cd_until <= rt.t
                && rt.sp >= 175.0
                && lastrite_slot.is_none()
            {
                push_exec(&mut tr, &mut rt, lns, ACT_LIINO_TOGGLE, PH_CHARGE, None);
                continue;
            }
        }

        let mifu_50 = mifu_slot.is_some() && rt.mifu_stage > 1 && rt.sp >= 50.0;
        if rt.sp >= 100.0 || mifu_50 {
            let mut chosen: Option<usize> = None;
            let mut best_sc: i32 = -1;

            for i in 0..n {
                let op = &req.slots[i];
                let opc = op.op_code;
                if opc == OP_LIINO {
                    continue;
                }
                let needed = if opc == OP_MIFU && rt.mifu_stage > 1 {
                    50.0
                } else {
                    100.0
                };
                if rt.sp < needed {
                    continue;
                }

                if opc == OP_JUE && is_jue_will {
                    if contract != TeamContract::NaturalBurst && contract != TeamContract::General {
                        continue;
                    }
                    let kick = contract == TeamContract::NaturalBurst && rt.inflict_elem == ELEM_NONE;
                    if !kick && op.battle_rule == BATTLE_CONSERVE && rt.sp < 260.0 {
                        continue;
                    }
                } else if op.battle_rule == BATTLE_CONSERVE && rt.sp < 240.0 {
                    continue;
                }

                if opc == OP_JSSPSI && rt.jsspsi_ink_until > rt.t {
                    continue;
                }
                if opc == OP_JSSPSI
                    && ((contract == TeamContract::CrystStack && jsspsi_battle_elem != ELEM_CRYST)
                        || (contract == TeamContract::FireMolten
                            && jsspsi_battle_elem != ELEM_FIRE
                            && rt.inflict_elem == ELEM_FIRE))
                {
                    continue;
                }
                if contract == TeamContract::CrystStack && rt.inflict_elem == ELEM_CRYST {
                    let non_cryst = if opc == OP_JSSPSI {
                        jsspsi_battle_elem != ELEM_CRYST
                    } else {
                        (op.battle_tags_mask
                            & (TAG_FIRE_INFLICT | TAG_PULSE_INFLICT | TAG_NATURAL_INFLICT))
                            != 0
                            || opc == OP_JUE
                    };
                    if non_cryst {
                        continue;
                    }
                }
                if contract == TeamContract::CrystFreeze
                    && rt.frozen_until > rt.t
                    && (op.battle_tags_mask & (TAG_NOGUARD | TAG_CRUSH | TAG_FRACTURE)) != 0
                {
                    continue;
                }
                if opc == OP_SWEETPIE
                    && op.battle_rule == BATTLE_MAX_STACK
                    && rt.sweetpie_hot_nature + rt.sweetpie_weapons_field < 3
                {
                    continue;
                }
                if opc == OP_LAEVAT
                    && op.battle_rule == BATTLE_MAX_STACK
                    && rt.laevat_molten < 4
                    && rt.sp < 255.0
                {
                    continue;
                }
                if opc == OP_WULFGARD
                    && (contract == TeamContract::FireMolten
                        || op.role == ROLE_SUPPORT
                        || op.role == ROLE_BATTERY)
                    && (rt.burning_until > rt.t || rt.conduct_until > rt.t)
                {
                    continue;
                }

                let mut sc: i32 = -1;
                match contract {
                    TeamContract::CrystStack => {
                        let has_tv = rt.has_active_buff(730);
                        let lr_in_round = (0..tr.step_len.min(64)).any(|k| {
                            let st = tr.recent_steps[k];
                            st.round_idx == tr.current_charge_round
                                && req.slots[st.slot as usize].op_code == OP_LASTRITE
                                && st.kind == ACT_BATTLE_SKILL
                        });
                        if opc == OP_TANGTANG
                            && rt.inflict_elem == ELEM_CRYST
                            && rt.inflict_stacks == 3
                        {
                            sc = 98;
                        } else if opc == OP_JSSPSI && rt.jsspsi_ink_until <= rt.t {
                            sc = 97;
                        } else if opc == OP_LASTRITE
                            && rt.lastrite_infusion_until <= rt.t
                            && (!lr_in_round
                                || (rt.inflict_elem == ELEM_CRYST
                                    && rt.inflict_stacks == 2
                                    && rt.tang_vortex == 0
                                    && rt.jsspsi_ink_until > rt.t + 1.5))
                            && (rt.inflict_elem == ELEM_NONE
                                || (rt.inflict_elem == ELEM_CRYST && rt.inflict_stacks <= 2))
                            && rt.ult_energy[i] < rt.ult_max[i]
                        {
                            sc = 95;
                        } else if opc == OP_TANGTANG
                            && (rt.tang_vortex >= 1
                                || rt.inflict_elem == ELEM_NONE
                                || (rt.inflict_elem == ELEM_CRYST && rt.inflict_stacks < 4)
                                || !has_tv)
                        {
                            sc = 94;
                        } else if opc == OP_XAIHI
                            && rt.xaihi_crystal_charges == 0
                            && !rt.has_active_buff(750)
                        {
                            sc = 88;
                        } else if opc == OP_LASTRITE
                            && rt.lastrite_infusion_until <= rt.t
                            && (tang_slot.is_none() || rt.sp >= 190.0)
                            && (rt.ult_energy[i] < rt.ult_max[i]
                                || (rt.inflict_elem == ELEM_CRYST && rt.inflict_stacks < 4))
                        {
                            sc = 84;
                        }
                    }
                    TeamContract::CrystFreeze => {
                        if opc == OP_YVONNE
                            && (rt.inflict_elem == ELEM_CRYST || rt.inflict_elem == ELEM_NATURAL)
                            && rt.inflict_stacks >= 2
                        {
                            sc = 96;
                        } else if opc == OP_JSSPSI && rt.jsspsi_ink_until <= rt.t {
                            sc = 92;
                        } else if opc == OP_XAIHI
                            && rt.xaihi_crystal_charges == 0
                            && !rt.has_active_buff(750)
                        {
                            sc = 90;
                        } else if opc == OP_TANGTANG
                            && (rt.tang_vortex >= 1
                                || rt.inflict_elem == ELEM_NONE
                                || (rt.inflict_elem == ELEM_CRYST && rt.inflict_stacks < 3))
                        {
                            sc = 89;
                        } else if opc == OP_YVONNE
                            && rt.inflict_elem == ELEM_CRYST
                            && rt.inflict_stacks >= 1
                            && rt.sp >= 180.0
                        {
                            sc = 83;
                        } else if opc == OP_YVONNE && rt.inflict_elem == ELEM_NONE && rt.sp >= 210.0 {
                            sc = 75;
                        }
                    }
                    TeamContract::FireMolten => {
                        if opc == OP_LAEVAT && rt.laevat_molten >= 4 {
                            sc = 98;
                        } else if opc == OP_SWEETPIE
                            && rt.sweetpie_hot_nature + rt.sweetpie_weapons_field >= 3
                        {
                            sc = 95;
                        } else if opc == OP_JSSPSI
                            && jsspsi_battle_elem == ELEM_FIRE
                            && rt.jsspsi_ink_until <= rt.t
                        {
                            sc = 93;
                        } else if opc == OP_CAMILLE
                            && (rt.inflict_elem == ELEM_NONE || !rt.has_active_buff(805))
                        {
                            sc = 90;
                        } else if opc == OP_WULFGARD
                            && rt.burning_until <= rt.t
                            && rt.conduct_until <= rt.t
                            && (rt.inflict_elem == ELEM_NONE
                                || (rt.inflict_elem == ELEM_FIRE
                                    && rt.inflict_stacks < 2
                                    && rt.sp >= 190.0
                                    && op.battle_rule != BATTLE_CONSERVE))
                        {
                            sc = if rt.inflict_elem == ELEM_NONE {
                                if op.battle_rule == BATTLE_CONSERVE && camille_slot.is_some() {
                                    78
                                } else {
                                    89
                                }
                            } else {
                                84
                            };
                        } else if opc == OP_CAMILLE
                            && rt.inflict_elem == ELEM_FIRE
                            && rt.inflict_stacks < 2
                        {
                            sc = 86;
                        } else if opc == OP_ARDELIA
                            && rt.corrupt_until > rt.t
                            && !rt.has_active_buff(790)
                        {
                            sc = 88;
                        } else if opc == OP_LAEVAT
                            && rt.laevat_molten == 3
                            && rt.inflict_elem == ELEM_NONE
                            && rt.sp >= 255.0
                        {
                            sc = 85;
                        }
                    }
                    TeamContract::PulseConduct => {
                        let zh_pot = zhuang_slot.map(|z| req.slots[z].potential).unwrap_or(0);
                        if opc == OP_ZHUANG
                            && rt.conduct_until > rt.t
                            && (rt.zhuang_swords < 9 || rt.ult_energy[i] < rt.ult_max[i])
                        {
                            let wait_p = perlica_slot
                                .map(|ps| {
                                    rt.zhuang_swords >= 6
                                        && rt.zhuang_swords < 9
                                        && rt.conduct_level == 1
                                        && rt.combo_ready_at[ps] <= rt.t + 0.5
                                })
                                .unwrap_or(false);
                            sc = if wait_p { -1 } else { 96 };
                        } else if opc == OP_ZHUANG
                            && zh_pot == 0
                            && rt.zhuang_swords == 0
                            && rt.conduct_until <= rt.t
                            && rt.inflict_elem == ELEM_NONE
                        {
                            sc = 94;
                        } else if opc == OP_ZHUANG
                            && rt.conduct_until <= rt.t
                            && rt.zhuang_swords >= 3
                            && rt.zhuang_swords < 9
                        {
                            continue;
                        } else if opc == OP_ARCLIGHT
                            && rt.conduct_until > rt.t
                            && zhuang_slot
                                .map(|z| rt.zhuang_swords >= 9 && is_ult_ready(&rt, z))
                                .unwrap_or(true)
                        {
                            sc = 92;
                        } else if opc == OP_ARCLIGHT
                            && zhuang_slot.is_some()
                            && rt.conduct_until <= rt.t
                        {
                            continue;
                        } else if opc == OP_MINGHE && rt.minghe_enhanced {
                            sc = 91;
                        } else if opc == OP_AVYWENNA && rt.avywen_lances >= 3 {
                            sc = 89;
                        } else if (opc == OP_PERLICA
                            || (op.battle_tags_mask & TAG_PULSE_INFLICT) != 0)
                            && rt.conduct_until <= rt.t
                            && (rt.inflict_elem != ELEM_PULSE
                                || (zhuang_slot
                                    .map(|z| rt.combo_ready_at[z] > rt.t + 3.0)
                                    .unwrap_or(true)
                                    && rt.sp >= 160.0))
                        {
                            sc = 90;
                        } else if opc == OP_ZHUANG
                            && rt.zhuang_swords >= 9
                            && !is_ult_ready(&rt, i)
                            && rt.sp >= 160.0
                        {
                            sc = 84;
                        }
                    }
                    TeamContract::PhysicalBreak => {
                        if opc == OP_MIFU && rt.mifu_stage > 1 {
                            sc = 94;
                        } else if opc == OP_MIMINO && rt.mimino_unit_until <= rt.t {
                            sc = 91;
                        } else if opc == OP_LIFENG
                            && (rt.armor_break_stacks == 0 || !rt.has_active_buff(800))
                        {
                            sc = 92;
                        } else if opc == OP_POGRANI
                            && rt.armor_break_stacks >= 3
                            && rt.fracture_until <= rt.t + 2.0
                        {
                            sc = 93;
                        } else if opc == OP_CHEN && rt.armor_break_stacks < 3 {
                            sc = 86;
                        } else if opc == OP_LIFENG && rt.armor_break_stacks < 3 {
                            sc = 84;
                        } else if opc == OP_ENDMIN
                            && rt.armor_break_stacks >= 3
                            && (!is_ult_ready(&rt, i) || !rt.endmin_crystal)
                        {
                            sc = 88;
                        } else if opc == OP_POGRANI && rt.armor_break_stacks >= 2 {
                            sc = 82;
                        } else if opc == OP_ROSSI {
                            sc = 83;
                        }
                    }
                    _ => {}
                }

                if sc < 0 {
                    if opc == OP_SWEETPIE && rt.sweetpie_hot_nature + rt.sweetpie_weapons_field >= 3
                    {
                        sc = 95;
                    } else if opc == OP_JUE
                        && !is_jue_will
                        && (rt.inflict_elem == ELEM_NONE || rt.jue_prison_until > rt.t)
                    {
                        sc = 91;
                    } else if opc == OP_GILBERTA
                        && (rt.inflict_elem == ELEM_NONE
                            || (contract == TeamContract::NaturalBurst
                                && rt.inflict_elem == ELEM_NATURAL
                                && rt.inflict_stacks < 2))
                    {
                        sc = 88;
                    } else if opc == OP_TYPHOEA
                        && (rt.inflict_elem == ELEM_NATURAL || rt.typhoea_arrows > 0)
                    {
                        sc = if rt.inflict_elem == ELEM_NATURAL {
                            90
                        } else {
                            81
                        };
                    } else if opc == OP_BOUNDA
                        && rt.bounda_bomb_until <= rt.t
                        && contract == TeamContract::NaturalBurst
                    {
                        sc = 83;
                    } else if opc == OP_JSSPSI && rt.jsspsi_ink_until <= rt.t {
                        sc = 86;
                    } else if opc == OP_ANTAL && !rt.has_active_buff(795) {
                        sc = 84;
                    } else if opc == OP_JUE
                        && is_jue_will
                        && contract == TeamContract::NaturalBurst
                        && rt.inflict_elem == ELEM_NONE
                    {
                        sc = 87;
                    } else if i == req.primary_carry_slot {
                        sc = 62;
                    } else if op.role == ROLE_SUB_DPS {
                        sc = 54;
                    }
                }

                if sc > best_sc {
                    best_sc = sc;
                    chosen = Some(i);
                }
            }

            if let Some(cb) = chosen {
                if best_sc >= 72 || (best_sc >= 50 && rt.sp >= 210.0) {
                    push_exec(&mut tr, &mut rt, cb, ACT_BATTLE_SKILL, PH_CHARGE, None);
                    continue;
                }
            }
        }

        if let Some(js) = jsspsi_slot {
            if req.micro.jsspsi_ink_soul_detonate
                && rt.jsspsi_soul_active
                && rt.jsspsi_ink_pool > 0.0
                && rt.t + 2.6 >= max_time_limit
            {
                push_exec(&mut tr, &mut rt, js, ACT_STANCE_CANCEL, PH_BURST, None);
                continue;
            }
        }

        if contract == TeamContract::CrystStack
            && !burst_cycle_armed
            && lastrite_slot
                .map(|lrs| rt.combo_ready_at[lrs] <= rt.t)
                .unwrap_or(false)
            && tang_slot.is_some()
            && rt.inflict_elem == ELEM_CRYST
            && rt.inflict_stacks == 3
            && rt.lastrite_infusion_until <= rt.t
            && (80.0..100.0).contains(&rt.sp)
        {
            let w = ((100.0 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.05).max(0.4);
            push_exec(&mut tr, &mut rt, driver, ACT_WAIT_SP, PH_CHARGE, Some(w));
            continue;
        }

        let prev_heavy_or_wait = tr.step_len > 0 && {
            let pk = tr.recent_steps[(tr.step_len - 1).min(63)].kind;
            pk == ACT_ATTACK_CHAIN || pk == ACT_WAIT_SP
        };
        if contract != TeamContract::CrystStack && !prev_heavy_or_wait && rt.sp < 72.0 {
            push_exec(&mut tr, &mut rt, driver, ACT_ATTACK_CHAIN, PH_CHARGE, None);
            continue;
        }

        let sp_def_w = if rt.sp < 100.0 {
            (100.0 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.08
        } else {
            0.0
        };
        let mut cd_w = 0.0;
        if rt.sp >= 100.0 {
            let mut min_cd = f64::INFINITY;
            for i in 0..n {
                let rem = rt.combo_ready_at[i] - rt.t;
                if rem > 0.15 && rem <= 9.5 && rem < min_cd {
                    min_cd = rem;
                }
            }
            if jsspsi_slot.is_some() && rt.jsspsi_ink_until > rt.t {
                let ir = rt.jsspsi_ink_until - rt.t;
                if ir <= 12.0 && ir < min_cd {
                    min_cd = ir;
                }
            }
            cd_w = if min_cd.is_finite() {
                min_cd + 0.08
            } else {
                1.6
            };
        }
        let wait_dur = sp_def_w.max(cd_w).clamp(0.5, 12.0);
        if rt.t + 0.6 < max_time_limit {
            let max_rem = (max_time_limit - rt.t).max(0.5);
            push_exec(
                &mut tr,
                &mut rt,
                driver,
                ACT_WAIT_SP,
                PH_CHARGE,
                Some(wait_dur.min(max_rem)),
            );
        } else {
            break;
        }
    }

    let rem_ink = rt.settle_expired_ink(true) + rt.jsspsi_settled_true_dmg;
    if rem_ink > 0.0 && tr.step_len > 0 {
        rt.total_damage += rem_ink;
        let last_ph = tr.recent_steps[(tr.step_len - 1).min(63)].phase;
        if last_ph == PH_SETUP || last_ph == PH_BURST {
            rt.burst_damage += rem_ink;
        }
    }

    let dur = rt.t.max(1.0);

    SimSummary {
        total_damage: rt.total_damage,
        burst_damage: rt.burst_damage,
        dps: rt.total_damage / dur,
        duration_seconds: dur,
        base_usp: rt.base_usp_in_charge,
        ult_max: rt.ult_max,
        ult_casts: rt.ult_casts,
        steps: tr.steps,
    }
}

fn score_squad_eval(
    req: &CombatSolveRequest,
    panels: &[PanelSpec; 4],
    sim: &SimSummary,
) -> f64 {
    let n = req.slots.len().min(4);
    let carry_ult_fired = sim.ult_casts[req.primary_carry_slot] > 0;
    let mut met_thresholds = 0usize;
    let mut shortfall_penalty = 0.0;
    let mut excess_charge_penalty = 0.0;
    let mut arts_utility_bonus = 0.0;
    let mut usp02_cnt = 0usize;
    let mut atb01_cnt = 0usize;

    for i in 0..n {
        let p = &panels[i];
        if p.suit_code == SUIT_USP02 {
            usp02_cnt += 1;
        } else if p.suit_code == SUIT_ATB01 {
            atb01_cnt += 1;
        }

        let base_earned = (sim.base_usp[i] * 100.0).round() / 100.0;
        let req_eff = if base_earned > 0.5 {
            (((sim.ult_max[i] / base_earned - 1e-9) * 1000.0).ceil() / 1000.0).max(1.0)
        } else {
            1.0
        };

        let u_casts = sim.ult_casts[i];
        if p.ult_charge_eff + 1e-6 >= req_eff && u_casts > 0 {
            met_thresholds += 1;
            let excess = (p.ult_charge_eff - req_eff).max(0.0);
            excess_charge_penalty += excess * 260_000.0;
        } else {
            let gap = (req_eff - p.ult_charge_eff).max(0.0);
            let w = if i == req.primary_carry_slot {
                6e7
            } else {
                1.2e7
            };
            shortfall_penalty += gap * w + if u_casts == 0 { 5e6 } else { 0.0 };
        }

        arts_utility_bonus += p.arts_intensity * 10.0
            + p.panel_atk * 1.2
            + if req.slots[i].op_code == OP_JUE && p.stance_is_will {
                p.will.min(640.0) * 40.0
            } else {
                0.0
            };
    }

    let dup_aura = (usp02_cnt.saturating_sub(1) + atb01_cnt.saturating_sub(1)) as f64 * 220_000.0;

    (if carry_ult_fired { 1e9 } else { 0.0 }) + (met_thresholds as f64) * 2.5e7 - shortfall_penalty
        + sim.dps * 140.0
        + sim.total_damage * 0.85
        + sim.burst_damage * 0.12
        - excess_charge_penalty
        - dup_aura
        + arts_utility_bonus
}

fn solve_optimal_gear(
    req: &CombatSolveRequest,
) -> ([usize; 4], [Option<usize>; 4], f64, usize) {
    let n = req.slots.len().min(4);
    let mut slot_order = [0usize, 1, 2, 3];
    slot_order.sort_by_key(|&i| {
        if i >= n {
            99
        } else if i == req.primary_carry_slot {
            0
        } else {
            match req.slots[i].role {
                ROLE_SUB_DPS => 1,
                ROLE_BATTERY => 2,
                _ => 3,
            }
        }
    });

    let mut memo: FxHashMap<[u16; 4], f64> = FxHashMap::default();
    let mut sims_evaluated = 0usize;

    let mut eval_indices = |idxs: &[usize; 4]| -> f64 {
        let key = [
            idxs[0] as u16,
            idxs[1] as u16,
            idxs[2] as u16,
            idxs[3] as u16,
        ];
        if let Some(&sc) = memo.get(&key) {
            return sc;
        }
        let panels = [
            req.slots[0].candidates[idxs[0]].panel,
            req.slots[1.min(n - 1)].candidates[idxs[1]].panel,
            req.slots[2.min(n - 1)].candidates[idxs[2]].panel,
            req.slots[3.min(n - 1)].candidates[idxs[3]].panel,
        ];
        let sim = plan_and_simulate_standard(req, &panels, false, false);
        sims_evaluated += 1;
        let sc = score_squad_eval(req, &panels, &sim);
        memo.insert(key, sc);
        sc
    };

    // 3 Seeds: Charge-Headroom, Zero-Charge Offense, Current/Recommended
    let mut seed_a = [0usize; 4];
    let mut seed_b = [0usize; 4];
    let mut seed_c = [0usize; 4];
    for i in 0..n {
        let len = req.slots[i].candidates.len();
        seed_c[i] = req.slots[i].current_cand_idx.min(len - 1);
        seed_a[i] = if i == req.primary_carry_slot {
            seed_c[i]
        } else {
            len - 1
        };
        let keep_chg = req.slots[i].role == ROLE_BATTERY
            || (req.slots[i].op_code == OP_JUE && req.slots[i].role == ROLE_SUPPORT);
        seed_b[i] = if keep_chg {
            ((len as f64 * 0.7) as usize).min(len - 1)
        } else {
            0
        };
    }

    let mut best_global_idxs = seed_c;
    let mut best_global_score = f64::NEG_INFINITY;

    for seed in [seed_a, seed_b, seed_c] {
        let mut cur = seed;
        let mut cur_sc = eval_indices(&cur);

        for _pass in 0..2 {
            let mut changed = false;
            for &s_idx in &slot_order {
                if s_idx >= n {
                    continue;
                }
                let c_len = req.slots[s_idx].candidates.len();
                if c_len <= 1 {
                    continue;
                }
                let mut best_c = cur[s_idx];
                let mut best_obj = f64::NEG_INFINITY;
                for c_idx in 0..c_len {
                    let mut trial = cur;
                    trial[s_idx] = c_idx;
                    let obj = eval_indices(&trial);
                    if obj > best_obj {
                        best_obj = obj;
                        best_c = c_idx;
                    }
                }
                if best_c != cur[s_idx] {
                    changed = true;
                    cur[s_idx] = best_c;
                }
                cur_sc = best_obj;
            }
            if !changed {
                break;
            }
        }

        // Joint 2-operator aura/offense pair-swap refinement (escapes 1-D coordinate local minima!)
        if n >= 3 {
            for i in 0..n {
                for j in (i + 1)..n {
                    if req.slots[i].role == ROLE_MAIN_DPS && req.slots[j].role == ROLE_MAIN_DPS {
                        continue;
                    }
                    // Test top 6 candidates of i × top 6 candidates of j around current charge
                    let ci_len = req.slots[i].candidates.len();
                    let cj_len = req.slots[j].candidates.len();
                    let step_i = (ci_len / 6).max(1);
                    let step_j = (cj_len / 6).max(1);
                    for ci in (0..ci_len).step_by(step_i) {
                        for cj in (0..cj_len).step_by(step_j) {
                            let mut trial = cur;
                            trial[i] = ci;
                            trial[j] = cj;
                            let obj = eval_indices(&trial);
                            if obj > cur_sc {
                                cur_sc = obj;
                                cur = trial;
                            }
                        }
                    }
                }
            }
        }

        if cur_sc > best_global_score {
            best_global_score = cur_sc;
            best_global_idxs = cur;
        }
    }

    // Zero-waste non-charge piece swap post-pass (using precomputed non_charge_swaps per slot)
    let mut chosen_swaps: [Option<usize>; 4] = [None; 4];
    for &s_idx in &slot_order {
        if s_idx >= n || req.slots[s_idx].non_charge_swaps.is_empty() {
            continue;
        }
        for (sw_idx, sw_cand) in req.slots[s_idx].non_charge_swaps.iter().enumerate() {
            let mut panels = [
                chosen_swaps[0]
                    .map(|k| req.slots[0].non_charge_swaps[k].panel)
                    .unwrap_or_else(|| req.slots[0].candidates[best_global_idxs[0]].panel),
                chosen_swaps[1]
                    .map(|k| req.slots[1.min(n - 1)].non_charge_swaps[k].panel)
                    .unwrap_or_else(|| {
                        req.slots[1.min(n - 1)].candidates[best_global_idxs[1]].panel
                    }),
                chosen_swaps[2]
                    .map(|k| req.slots[2.min(n - 1)].non_charge_swaps[k].panel)
                    .unwrap_or_else(|| {
                        req.slots[2.min(n - 1)].candidates[best_global_idxs[2]].panel
                    }),
                chosen_swaps[3]
                    .map(|k| req.slots[3.min(n - 1)].non_charge_swaps[k].panel)
                    .unwrap_or_else(|| {
                        req.slots[3.min(n - 1)].candidates[best_global_idxs[3]].panel
                    }),
            ];
            panels[s_idx] = sw_cand.panel;
            let sim = plan_and_simulate_standard(req, &panels, false, false);
            sims_evaluated += 1;
            let sc = score_squad_eval(req, &panels, &sim);
            if sc > best_global_score {
                best_global_score = sc;
                chosen_swaps[s_idx] = Some(sw_idx);
            }
        }
    }

    (best_global_idxs, chosen_swaps, best_global_score, sims_evaluated)
}

/* --- Combinatorial Beam-Search Rotation Optimizer (`Rust 极速全局搜轴`) --- */

#[derive(Clone)]
struct BeamNode {
    rt: FastSimState,
    steps: Vec<StepCompact>,
    burst_armed: bool,
    primary_ult_fired: bool,
    cur_round: u8,
    steps_in_round: u8,
    optimistic_score: f64,
}

fn state_dedup_signature(node: &BeamNode, n: usize) -> u64 {
    let rt = &node.rt;
    let t_b = (rt.t * 2.0) as u64 & 0x1FF;
    let sp_b = (rt.sp / 15.0) as u64 & 0x1F;
    let inf_b = ((rt.inflict_elem as u64 & 0x7) << 3) | (rt.inflict_stacks as u64 & 0x7);
    let stk_b = ((rt.zhuang_swords as u64 & 0xF) << 8)
        | ((rt.laevat_molten as u64 & 0x7) << 5)
        | ((rt.tang_vortex as u64 & 0x3) << 3)
        | (rt.armor_break_stacks as u64 & 0x7);
    let mut ult_b = 0u64;
    for i in 0..n {
        let q = ((rt.ult_energy[i] / rt.ult_max[i].max(1.0)) * 7.0) as u64 & 0x7;
        ult_b |= q << (i * 3);
        if rt.ult_casts[i] > 0 {
            ult_b |= 1 << (12 + i);
        }
    }
    let flags = (u64::from(node.burst_armed))
        | (u64::from(node.primary_ult_fired) << 1)
        | (u64::from(rt.jsspsi_ink_until > rt.t) << 2)
        | (u64::from(rt.lastrite_infusion_until > rt.t) << 3)
        | (u64::from(rt.tang_graphic_until > rt.t) << 4)
        | (u64::from(rt.jue_array_until > rt.t) << 5);

    t_b | (sp_b << 9) | (inf_b << 14) | (stk_b << 20) | (ult_b << 32) | (flags << 48)
}

fn action_kind_str(k: u8) -> &'static str {
    match k {
        ACT_ATTACK_CHAIN => "attack_chain",
        ACT_PLUNGING_ATTACK => "plunging_attack",
        ACT_BATTLE_SKILL => "battle_skill",
        ACT_LIINO_TOGGLE => "liino_toggle",
        ACT_STANCE_CANCEL => "stance_cancel",
        ACT_COMBO_SKILL => "combo_skill",
        ACT_ULTIMATE_SKILL => "ultimate_skill",
        ACT_ULTIMATE_P2 => "ultimate_p2",
        ACT_FIELD_PICKUP => "field_pickup",
        _ => "wait_sp",
    }
}

fn phase_str(p: u8) -> &'static str {
    match p {
        PH_READY => "ready",
        PH_SETUP => "setup",
        PH_BURST => "burst",
        _ => "charge",
    }
}

fn beam_search_optimal_rotation(
    req: &CombatSolveRequest,
    panels: &[PanelSpec; 4],
    hot: bool,
) -> (SimSummary, usize) {
    let baseline = plan_and_simulate_standard(req, panels, hot, true);
    let n = req.slots.len().min(4);
    let beam_width = if req.beam_width > 0 {
        req.beam_width.clamp(16, 128)
    } else {
        64
    };
    let contract = detect_contract(req, panels);

    let find_slot = |code: u8| req.slots.iter().position(|s| s.op_code == code);
    let _jsspsi_slot = find_slot(OP_JSSPSI);
    let lastrite_slot = find_slot(OP_LASTRITE);
    let tang_slot = find_slot(OP_TANGTANG);
    let jue_slot = find_slot(OP_JUE);
    let zhuang_slot = find_slot(OP_ZHUANG);
    let laevat_slot = find_slot(OP_LAEVAT);
    let yvonne_slot = find_slot(OP_YVONNE);
    let sweetpie_slot = find_slot(OP_SWEETPIE);
    let camille_slot = find_slot(OP_CAMILLE);
    let liino_slot = find_slot(OP_LIINO);
    let is_jue_will = jue_slot.map(|j| panels[j].stance_is_will).unwrap_or(false);
    let jsspsi_battle_elem = if req.slots[0].element == ELEM_FIRE {
        ELEM_FIRE
    } else {
        ELEM_CRYST
    };

    let single_cycle = req.horizon_seconds <= 0.0;
    let max_t = if single_cycle {
        (baseline.duration_seconds + 6.0).min(78.0)
    } else {
        req.horizon_seconds
    };

    let eval_terminal_obj = |dps: f64, total_dmg: f64, burst_dmg: f64, heavies: u8| -> f64 {
        dps * 155.0 + total_dmg * 0.90 + burst_dmg * 0.18 - (heavies as f64) * 18_000.0
    };

    let baseline_heavies = baseline
        .steps
        .iter()
        .filter(|s| s.kind == ACT_ATTACK_CHAIN)
        .count() as u8;
    let mut best_terminal_obj = eval_terminal_obj(
        baseline.dps,
        baseline.total_damage,
        baseline.burst_damage,
        baseline_heavies,
    );
    let mut best_summary: Option<SimSummary> = None;
    let mut nodes_visited = 0usize;

    let init_rt = FastSimState::new(req, panels, hot);
    let mut beam = vec![BeamNode {
        rt: init_rt,
        steps: Vec::with_capacity(44),
        burst_armed: hot,
        primary_ult_fired: false,
        cur_round: 1,
        steps_in_round: 0,
        optimistic_score: 0.0,
    }];

    for _depth in 0..46 {
        if beam.is_empty() {
            break;
        }
        let mut next_candidates: Vec<BeamNode> = Vec::with_capacity(beam.len() * 4);

        for node in &beam {
            let rt = &node.rt;
            if rt.t >= max_t {
                continue;
            }
            let driver = if let Some(ls) = laevat_slot.filter(|_| rt.laevat_ult_until > rt.t) {
                ls
            } else if let Some(zs) = zhuang_slot.filter(|_| rt.zhuang_ult_until > rt.t) {
                zs
            } else if let Some(ys) = yvonne_slot.filter(|_| rt.yvonne_instant_heavy) {
                ys
            } else {
                req.main_control_slot.min(n - 1)
            };

            let mut branch_actions: Vec<(usize, u8, u8, Option<f64>)> = Vec::with_capacity(8);

            // Forced instant follow-ups
            if let Some(js) = jue_slot {
                if req.micro.jue_prison_pull_and_detonate && rt.jue_p2_ready {
                    branch_actions.push((js, ACT_ULTIMATE_P2, PH_BURST, None));
                }
            }
            if branch_actions.is_empty() {
                if let Some(cs) = camille_slot {
                    if req.micro.early_bomb_and_derived_tech && rt.camille_hunt_until > rt.t {
                        branch_actions.push((
                            cs,
                            ACT_BATTLE_SKILL,
                            if node.burst_armed { PH_BURST } else { PH_CHARGE },
                            None,
                        ));
                    }
                }
            }

            if branch_actions.is_empty() {
                // 1) Plunging detonation of Tangtang graphic (branch BOTH detonate now AND hold for Ult/Combo!)
                if req.micro.tang_plunge_detonate && rt.tang_graphic_until > rt.t {
                    branch_actions.push((
                        driver,
                        ACT_PLUNGING_ATTACK,
                        if node.burst_armed { PH_BURST } else { PH_CHARGE },
                        None,
                    ));
                }

                // 2) Ready Combos (explore firing each ready combo; if Last Rite is at 3 Cryo, ALSO allow holding for 4th Cryo!)
                let mut any_non_hold_combo = false;
                for i in 0..n {
                    if rt.check_combo_ready(i, req, panels) {
                        let ph = if node.burst_armed { PH_SETUP } else { PH_CHARGE };
                        branch_actions.push((i, ACT_COMBO_SKILL, ph, None));
                        if !(req.slots[i].op_code == OP_LASTRITE && rt.inflict_stacks == 3) {
                            any_non_hold_combo = true;
                        }
                    }
                }

                if !any_non_hold_combo {
                    let carry_ult_ready = rt.ult_energy[req.primary_carry_slot]
                        >= rt.ult_max[req.primary_carry_slot] - 1e-6
                        && rt.ult_cd_ready_at[req.primary_carry_slot] <= rt.t;
                    let align_allies_ready = (0..n).all(|i| {
                        if i == req.primary_carry_slot || req.slots[i].ult_rule != ULT_ALIGN_BURST {
                            return true;
                        }
                        let frac = rt.ult_energy[i] / rt.ult_max[i].max(1.0);
                        rt.ult_casts[i] > 0 || frac >= 1.0 - 1e-6 || frac < 0.72
                    });
                    let open_burst_window =
                        node.burst_armed || (carry_ult_ready && (align_allies_ready || rt.t >= 44.0));
                    let any_ready_support_ult = (0..n).any(|i| {
                        i != req.primary_carry_slot
                            && (req.slots[i].role == ROLE_SUPPORT
                                || req.slots[i].role == ROLE_BATTERY)
                            && req.slots[i].ult_rule == ULT_ALIGN_BURST
                            && rt.ult_energy[i] >= rt.ult_max[i] - 1e-6
                            && rt.ult_cd_ready_at[i] <= rt.t
                    });

                    // 3) Ready Ultimates (in Burst or ASAP, branch ready Ultimates while ensuring support amp/vuln ults buff the Primary Carry!)
                    for i in 0..n {
                        let u_ready = rt.ult_energy[i] >= rt.ult_max[i] - 1e-6
                            && rt.ult_cd_ready_at[i] <= rt.t;
                        if !u_ready {
                            continue;
                        }
                        if i == req.primary_carry_slot && any_ready_support_ult {
                            continue;
                        }
                        if open_burst_window || req.slots[i].ult_rule == ULT_ASAP {
                            let ph = if i == req.primary_carry_slot {
                                PH_BURST
                            } else if open_burst_window {
                                PH_SETUP
                            } else {
                                PH_CHARGE
                            };
                            branch_actions.push((i, ACT_ULTIMATE_SKILL, ph, None));
                        }
                    }

                    // 4) Legal Battle Skills (respecting anti-pollution, Last Rite infusion & 20s Jsspsi lock)
                    for i in 0..n {
                        let op = &req.slots[i];
                        let opc = op.op_code;
                        let needed = if opc == OP_LIINO {
                            25.0
                        } else if opc == OP_MIFU && rt.mifu_stage > 1 {
                            50.0
                        } else if opc == OP_ZHUANG
                            && rt.zhuang_ult_until > rt.t
                            && rt.zhuang_free_battle_ready
                        {
                            0.0
                        } else {
                            100.0
                        };
                        if rt.sp < needed {
                            continue;
                        }
                        if opc == OP_LIINO
                            && (rt.liino_singing_until > rt.t || rt.liino_high_song_until > rt.t)
                        {
                            continue;
                        }
                        if opc == OP_JSSPSI && rt.jsspsi_ink_until > rt.t {
                            continue;
                        }
                        if opc == OP_LASTRITE && rt.lastrite_infusion_until > rt.t {
                            continue;
                        }
                        if opc == OP_WULFGARD
                            && (contract == TeamContract::FireMolten
                                || op.role == ROLE_SUPPORT
                                || op.role == ROLE_BATTERY)
                            && (rt.burning_until > rt.t || rt.conduct_until > rt.t)
                        {
                            continue;
                        }
                        if opc == OP_JUE
                            && is_jue_will
                            && contract != TeamContract::NaturalBurst
                            && contract != TeamContract::General
                        {
                            continue;
                        }
                        if contract == TeamContract::CrystStack && rt.inflict_elem == ELEM_CRYST {
                            let non_cryst = if opc == OP_JSSPSI {
                                jsspsi_battle_elem != ELEM_CRYST
                            } else {
                                (op.battle_tags_mask
                                    & (TAG_FIRE_INFLICT | TAG_PULSE_INFLICT | TAG_NATURAL_INFLICT))
                                    != 0
                                    || opc == OP_JUE
                            };
                            if non_cryst {
                                continue;
                            }
                        }
                        let ph = if open_burst_window {
                            if node.primary_ult_fired {
                                PH_BURST
                            } else {
                                PH_SETUP
                            }
                        } else {
                            PH_CHARGE
                        };
                        branch_actions.push((i, ACT_BATTLE_SKILL, ph, None));
                    }

                    // 5) Tactical Heavy Strikes (ONLY when mechanically motivated or in enhanced Ult stance!)
                    let tactical_heavy = rt.lastrite_infusion_until > rt.t
                        || rt.yvonne_instant_heavy
                        || rt.xaihi_crystal_charges > 0
                        || (rt.jue_array_until > rt.t && rt.jue_cluster_hits < 2)
                        || rt.laevat_ult_until > rt.t
                        || (contract == TeamContract::FireMolten
                            && rt.inflict_elem == ELEM_FIRE
                            && rt.inflict_stacks >= 1)
                        || (contract == TeamContract::PulseConduct && rt.conduct_until <= rt.t)
                        || (contract == TeamContract::CrystFreeze && rt.frozen_until > rt.t)
                        || (contract == TeamContract::PhysicalBreak
                            && (rt.fracture_until > rt.t || rt.has_phys_vuln()));
                    let last_was_heavy = node
                        .steps
                        .last()
                        .map(|s| s.kind == ACT_ATTACK_CHAIN)
                        .unwrap_or(false);
                    if tactical_heavy || (!last_was_heavy && rt.sp < 70.0 && contract != TeamContract::CrystStack)
                    {
                        let ph = if node.burst_armed {
                            if node.primary_ult_fired {
                                PH_BURST
                            } else {
                                PH_SETUP
                            }
                        } else {
                            PH_CHARGE
                        };
                        branch_actions.push((driver, ACT_ATTACK_CHAIN, ph, None));
                    }

                    // 6) Clean Movement / SP & Cooldown Recovery (`wait_sp`)
                    let last_was_wait = node
                        .steps
                        .last()
                        .map(|s| s.kind == ACT_WAIT_SP)
                        .unwrap_or(false);
                    if !last_was_wait {
                        if rt.sp < 100.0 {
                            let w_sp = ((100.0 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.08).max(0.5);
                            let ph = if node.burst_armed { PH_SETUP } else { PH_CHARGE };
                            branch_actions.push((driver, ACT_WAIT_SP, ph, Some(w_sp)));
                        }
                        if contract == TeamContract::CrystStack
                            && !node.burst_armed
                            && rt.sp >= 100.0
                            && rt.jsspsi_ink_until > rt.t
                        {
                            let ink_rem = rt.jsspsi_ink_until - rt.t;
                            if (0.5..=6.5).contains(&ink_rem) && rt.t + ink_rem < max_t - 4.0 {
                                branch_actions.push((
                                    driver,
                                    ACT_WAIT_SP,
                                    PH_CHARGE,
                                    Some(ink_rem + 0.1),
                                ));
                            }
                        }
                    }

                    if let Some(lns) = liino_slot {
                        if req.micro.liino_toggle_charge
                            && rt.sp >= 25.0
                            && rt.liino_toggle_cd_until <= rt.t
                        {
                            branch_actions.push((lns, ACT_LIINO_TOGGLE, PH_CHARGE, None));
                        }
                    }
                }
            }

            for (slot, kind, phase, wait_opt) in branch_actions {
                nodes_visited += 1;
                let mut next_rt = *rt;
                let next_burst_armed = node.burst_armed
                    || phase == PH_SETUP
                    || phase == PH_BURST
                    || (kind == ACT_ULTIMATE_SKILL && req.slots[slot].ult_rule != ULT_ASAP);
                let next_primary_fired = node.primary_ult_fired
                    || (kind == ACT_ULTIMATE_SKILL && slot == req.primary_carry_slot);
                let prev_molten = next_rt.laevat_molten;
                let sc = StepCompact {
                    slot: slot as u8,
                    kind,
                    phase,
                    round_idx: if next_burst_armed { 0 } else { node.cur_round },
                    wait_tenths: wait_opt
                        .map(|w| (w * 10.0).round().max(4.0) as u16)
                        .unwrap_or(0),
                };
                next_rt.exec_step(
                    sc,
                    req,
                    panels,
                    zhuang_slot,
                    tang_slot,
                    lastrite_slot,
                    sweetpie_slot.is_some(),
                );
                let mut next_cur_round = node.cur_round;
                let mut next_steps_in_round = node.steps_in_round.saturating_add(1);
                if !next_burst_armed {
                    let opc = req.slots[slot].op_code;
                    let hit_milestone = match contract {
                        TeamContract::CrystStack => opc == OP_LASTRITE && kind == ACT_COMBO_SKILL,
                        TeamContract::FireMolten => {
                            opc == OP_LAEVAT
                                && kind == ACT_BATTLE_SKILL
                                && prev_molten >= 4
                                && next_rt.laevat_molten == 0
                        }
                        TeamContract::PulseConduct => {
                            opc == OP_ZHUANG
                                && kind == ACT_BATTLE_SKILL
                                && (next_rt.zhuang_swords == 4 || next_rt.zhuang_swords >= 9)
                        }
                        TeamContract::CrystFreeze => opc == OP_YVONNE && kind == ACT_COMBO_SKILL,
                        _ => next_steps_in_round >= 8,
                    };
                    if hit_milestone && next_cur_round < 6 {
                        next_cur_round += 1;
                        next_steps_in_round = 0;
                    }
                }
                let mut next_steps = node.steps.clone();
                next_steps.push(sc);

                // Check terminal single-cycle completion
                let all_align_ults_done = next_primary_fired
                    && (0..n).all(|i| {
                        req.slots[i].ult_rule != ULT_ALIGN_BURST || next_rt.ult_casts[i] > 0
                    })
                    && (next_rt.jue_array_until <= next_rt.t
                        || !req.micro.jue_prison_pull_and_detonate)
                    && next_rt.tang_graphic_until <= next_rt.t
                    && next_rt.laevat_ult_until <= next_rt.t + 6.0
                    && next_rt.zhuang_ult_until <= next_rt.t + 17.0;

                if (single_cycle && all_align_ults_done) || (!single_cycle && next_rt.t >= max_t - 0.5)
                {
                    let mut fin_rt = next_rt;
                    let rem_ink = fin_rt.settle_expired_ink(true) + fin_rt.jsspsi_settled_true_dmg;
                    fin_rt.total_damage += rem_ink;
                    if next_burst_armed {
                        fin_rt.burst_damage += rem_ink;
                    }
                    let dur = fin_rt.t.max(1.0);
                    let dps = fin_rt.total_damage / dur;
                    let term_obj = eval_terminal_obj(
                        dps,
                        fin_rt.total_damage,
                        fin_rt.burst_damage,
                        fin_rt.heavy_count,
                    );
                    if term_obj > best_terminal_obj * 1.002 {
                        best_terminal_obj = term_obj;
                        best_summary = Some(SimSummary {
                            total_damage: fin_rt.total_damage,
                            burst_damage: fin_rt.burst_damage,
                            dps,
                            duration_seconds: dur,
                            base_usp: fin_rt.base_usp_in_charge,
                            ult_max: fin_rt.ult_max,
                            ult_casts: fin_rt.ult_casts,
                            steps: next_steps,
                        });
                    }
                    continue;
                }

                // Heuristic optimistic beam ranking: accrued damage + progress toward Ultimate energy + active stacks
                let mut energy_prog = 0.0;
                for i in 0..n {
                    let frac = (next_rt.ult_energy[i] / next_rt.ult_max[i].max(1.0)).min(1.0);
                    let w = if i == req.primary_carry_slot {
                        340_000.0
                    } else {
                        110_000.0
                    };
                    energy_prog += if next_rt.ult_casts[i] > 0 { w } else { frac * w };
                }
                let stack_prog = (next_rt.zhuang_swords as f64) * 28_000.0
                    + (next_rt.laevat_molten as f64) * 32_000.0
                    + (next_rt.inflict_stacks as f64) * 16_000.0;
                let time_cost = next_rt.t * 24_000.0 + (next_rt.heavy_count as f64) * 14_000.0;
                let opt_sc = next_rt.total_damage + energy_prog + stack_prog - time_cost;

                next_candidates.push(BeamNode {
                    rt: next_rt,
                    steps: next_steps,
                    burst_armed: next_burst_armed,
                    primary_ult_fired: next_primary_fired,
                    cur_round: next_cur_round,
                    steps_in_round: next_steps_in_round,
                    optimistic_score: opt_sc,
                });
            }
        }

        next_candidates.sort_by(|a, b| {
            b.optimistic_score
                .partial_cmp(&a.optimistic_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        beam.clear();
        let mut seen_sigs = FxHashSet::default();
        for cand in next_candidates {
            let sig = state_dedup_signature(&cand, n);
            if seen_sigs.insert(sig) {
                beam.push(cand);
                if beam.len() >= beam_width {
                    break;
                }
            }
        }
    }

    (best_summary.unwrap_or(baseline), nodes_visited)
}

pub fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let n = req.slots.len().min(4);
    if n == 0 || req.slots.iter().take(n).any(|s| s.candidates.is_empty()) {
        return CombatSolveResponse {
            ok: false,
            error: Some("编队干员或候选装备列表为空".to_string()),
            equip_ids_by_slot: Vec::new(),
            timeline: None,
            total_damage: 0.0,
            dps: 0.0,
            burst_damage: 0.0,
            duration_seconds: 0.0,
            sims_evaluated: 0,
            nodes_visited: 0,
        };
    }

    let hot = req.start_mode == "hot";
    let do_gear = req.mode == "optimize_gear" || req.mode == "joint_gear_and_beam";
    let do_beam = req.mode == "beam_search_rotation" || req.mode == "joint_gear_and_beam";

    let mut chosen_idxs = [0usize; 4];
    for i in 0..n {
        chosen_idxs[i] = req.slots[i]
            .current_cand_idx
            .min(req.slots[i].candidates.len() - 1);
    }
    let mut chosen_swaps: [Option<usize>; 4] = [None; 4];
    let mut sims_evaluated = 0usize;

    if do_gear {
        let (idxs, swaps, _sc, sims) = solve_optimal_gear(req);
        chosen_idxs = idxs;
        chosen_swaps = swaps;
        sims_evaluated += sims;
    }

    let mut final_panels = [req.slots[0].candidates[0].panel; 4];
    let mut equip_ids_out: Vec<[String; 4]> = Vec::with_capacity(n);
    for i in 0..n {
        if let Some(sw) = chosen_swaps[i] {
            let c = &req.slots[i].non_charge_swaps[sw];
            final_panels[i] = c.panel;
            equip_ids_out.push(c.equip_ids.clone());
        } else {
            let c = &req.slots[i].candidates[chosen_idxs[i]];
            final_panels[i] = c.panel;
            equip_ids_out.push(c.equip_ids.clone());
        }
    }

    let (summary, nodes_visited) = if do_beam {
        beam_search_optimal_rotation(req, &final_panels, hot)
    } else {
        (
            plan_and_simulate_standard(req, &final_panels, hot, false),
            0,
        )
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
