use super::{
    ACT_ATTACK_CHAIN, ACT_BATTLE_SKILL, ACT_COMBO_SKILL, ACT_FIELD_PICKUP, ACT_LIINO_TOGGLE,
    ACT_PLUNGING_ATTACK, ACT_STANCE_CANCEL, ACT_ULTIMATE_P2, ACT_ULTIMATE_SKILL, ACT_WAIT_SP,
    CombatSolveRequest, ELEM_ALL, ELEM_CRYST, ELEM_FIRE, ELEM_NATURAL, ELEM_NONE, ELEM_PHYSICAL,
    ELEM_PULSE, ELEM_SPELL, OP_AKEKURI, OP_ALESH, OP_ANTAL, OP_ARCLIGHT, OP_ARDELIA, OP_AVYWENNA,
    OP_BOUNDA, OP_CAMILLE, OP_CHEN, OP_DAPAN, OP_ENDMIN, OP_ESTELLA, OP_GILBERTA, OP_JSSPSI,
    OP_JUE, OP_LAEVAT, OP_LASTRITE, OP_LIFENG, OP_LIINO, OP_MIFU, OP_MIMINO, OP_MINGHE,
    OP_PERLICA, OP_POGRANI, OP_PURRCHE, OP_ROSSI, OP_SWEETPIE, OP_TANGTANG, OP_TYPHOEA,
    OP_WULFGARD, OP_XAIHI, OP_YVONNE, OP_ZHUANG, OperatorSlotSpec, PH_BURST, PH_SETUP, PanelSpec,
    SP_NATURAL_REGEN_PER_SEC, SUIT_ATB01, SUIT_ATK01, SUIT_ATK02, SUIT_ATTRI01, SUIT_BURST01,
    SUIT_COMBO_CD01, SUIT_CRUSH_FRACTURE, SUIT_FIRE_NATR01, SUIT_POISE01, SUIT_PULSE_CRYST01,
    SUIT_SPELLBURST, SUIT_USP01, SUIT_USP02, TAG_AIRBORNE, TAG_CRYST_INFLICT, TAG_FIRE_INFLICT,
    TAG_KNOCKDOWN, TAG_NATURAL_INFLICT, TAG_NOGUARD, TAG_PULSE_INFLICT, TAG_RETURN,
};

const MAX_TIMED_BUFFS: usize = 28;

// Buff IDs checked by rotation planner
pub(super) const BUFF_TANG_VULN: u16 = 730;
pub(super) const BUFF_XAIHI_AMP: u16 = 750;
pub(super) const BUFF_ARDELIA_VULN: u16 = 790;
pub(super) const BUFF_ANTAL_VULN: u16 = 795;
pub(super) const BUFF_LIFENG_VULN: u16 = 800;
pub(super) const BUFF_CAMILLE_VULN: u16 = 805;

// Recent event bitmask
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

// Weapon codes
const WPN_JET: u8 = 1;
const WPN_YAOYE: u8 = 2;
const WPN_GOLDEN_AGE: u8 = 3;
const WPN_HANYE: u8 = 4;
const WPN_SUZHEN: u8 = 5;
const WPN_LIANJIEDIAN: u8 = 6;
const WPN_YIWANG: u8 = 7;
const WPN_YUZHONG: u8 = 8;
const WPN_HELAFENGE: u8 = 9;
const WPN_LUOCAO: u8 = 10;
const WPN_GUZHOU: u8 = 11;
const WPN_RONGZHU: u8 = 12;
const WPN_HONGYUAN: u8 = 13;
const WPN_SHIMING: u8 = 14;
const WPN_CANGMING: u8 = 15;
const WPN_MINGRI: u8 = 16;
const WPN_SWEETDEAL: u8 = 17;
const WPN_METEOR: u8 = 18;
const WPN_DUHONG: u8 = 19;
const WPN_BUZHIGUI: u8 = 20;
const WPN_KUNAN: u8 = 21;
const WPN_BAOPO: u8 = 22;
const WPN_GEN_COMBO_ATK: u8 = 23;
const WPN_GEN_PHY_STACK: u8 = 24;
const WPN_GEN_BATTLE_CRYST: u8 = 25;
const WPN_MISHIHUANGYE: u8 = 26;
const WPN_YAOWANG: u8 = 27;
const WPN_RERONG: u8 = 28;
const WPN_ZHULIN: u8 = 29;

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
const BK_SELF_CRIT_DMG: u8 = 10;

#[derive(Clone, Copy)]
struct TimedBuff {
    id: u16,
    kind: u8,
    owner: u8,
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
pub(super) struct StepCompact {
    pub(super) slot: u8,
    pub(super) kind: u8,
    pub(super) phase: u8,
    pub(super) round_idx: u8,
    pub(super) wait_tenths: u16,
}

pub(super) struct SimSummary {
    pub(super) total_damage: f64,
    pub(super) burst_damage: f64,
    pub(super) dps: f64,
    pub(super) duration_seconds: f64,
    pub(super) base_usp: [f64; 4],
    pub(super) ult_max: [f64; 4],
    pub(super) ult_casts: [u8; 4],
    pub(super) steps: Vec<StepCompact>,
}

fn arts_anomaly_enhance(em: f64) -> f64 {
    if em <= 0.0 {
        0.0
    } else {
        (2.0 * em) / (em + 300.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct FastSimState {
    pub(super) t: f64,
    pub(super) sp: f64,
    pub(super) ult_energy: [f64; 4],
    pub(super) ult_max: [f64; 4],
    pub(super) base_usp_in_charge: [f64; 4],
    pub(super) combo_ready_at: [f64; 4],
    pub(super) ult_cd_ready_at: [f64; 4],
    pub(super) ult_casts: [u8; 4],

    pub(super) sweetpie_hot_nature: u8,
    pub(super) sweetpie_weapons_held: u8,
    pub(super) sweetpie_weapons_field: u8,
    pub(super) sweetpie_food_field: u8,
    sweetpie_honey_cd: f64,

    pub(super) laevat_molten: u8,
    pub(super) laevat_ult_until: f64,
    laevat_ignore_fire_until: f64,
    laevat_ignore_fire_val: f64,

    typhoea_rev: u8,
    pub(super) typhoea_arrows: u8,
    typhoea_ult_rain_charges: u8,

    pub(super) avywen_lances: u8,
    avywen_strong_lance: bool,

    pub(super) zhuang_swords: u8,
    zhuang_first_battle_done: bool,
    pub(super) zhuang_ult_until: f64,
    pub(super) zhuang_free_battle_ready: bool,

    pub(super) tang_vortex: u8,
    pub(super) tang_graphic_until: f64,
    tang_natural_wave_pending: bool,

    pograni_oaths: u8,
    pograni_sp_bank: f64,
    pub(super) mifu_stage: u8,
    pub(super) mifu_stage_until: f64,
    pub(super) minghe_enhanced_until: f64,
    pub(super) minghe_yinlei_stacks: u8,
    pub(super) minghe_yinlei_until: f64,
    pub(super) minghe_omni_conduct_until: f64,
    pub(super) rossi_combo2_until: f64,
    pub(super) rossi_claw_until: f64,
    rossi_claw_ticked_until: f64,
    pub(super) purrche_counter_until: f64,
    dapan_prep_charges: u8,
    dapan_prep_until: f64,
    chen_slash_stacks: u8,
    chen_slash_until: f64,
    antal_last_trig: u8,
    pub(super) endmin_crystal: bool,

    pub(super) jue_prison_until: f64,
    pub(super) jue_array_until: f64,
    pub(super) jue_cluster_hits: u8,
    pub(super) jue_p2_ready: bool,

    pub(super) liino_singing_until: f64,
    pub(super) liino_high_song_until: f64,
    pub(super) liino_toggle_cd_until: f64,
    liino_refund_ready_until: f64,
    liino_yaoye_stacks: u8,

    pub(super) jsspsi_ink_until: f64,
    jsspsi_ink_rate: f64,
    pub(super) jsspsi_ink_pool: f64,
    pub(super) jsspsi_settled_true_dmg: f64,
    pub(super) jsspsi_stage: u8,
    pub(super) jsspsi_soul_active: bool,

    pub(super) bounda_bomb_until: f64,
    bounda_slow_until: f64,

    pub(super) camille_hunt_until: f64,
    camille_blood_stacks: u8,

    pub(super) mimino_unit_until: f64,
    lifeng_combo_buff: bool,
    pub(super) lastrite_infusion_until: f64,
    pub(super) xaihi_crystal_charges: u8,
    pub(super) yvonne_instant_heavy: bool,
    pub(super) yvonne_ult_until: f64,
    pub(super) yvonne_ult_stacks: u8,
    pub(super) yvonne_ult_stage: u8,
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
    pub(super) armor_break_stacks: u8,
    pub(super) fracture_until: f64,
    fracture_bonus: f64,
    pub(super) inflict_elem: u8,
    pub(super) inflict_stacks: u8,
    last_consumed_stacks: u8,
    pub(super) burning_until: f64,
    burning_bonus: f64,
    pub(super) conduct_until: f64,
    pub(super) conduct_level: u8,
    conduct_bonus: f64,
    pub(super) frozen_until: f64,
    pub(super) corrupt_until: f64,
    corrupt_res_shred: f64,

    recent_events: u32,
    buffs: [TimedBuff; MAX_TIMED_BUFFS],
    buff_len: usize,

    pub(super) total_damage: f64,
    pub(super) burst_damage: f64,
    burst_duration: f64,
    pub(super) heavy_count: u8,
}

struct StepCtx<'a> {
    slot_idx: usize,
    op: &'a OperatorSlotSpec,
    panel: &'a PanelSpec,
    req: &'a CombatSolveRequest,
    panels: &'a [PanelSpec; 4],
    zhuang_slot: Option<usize>,
    tang_slot: Option<usize>,
    lastrite_slot: Option<usize>,
    has_sweetpie: bool,
    in_charge_axis: bool,
    is_primary_carry: bool,
}

impl FastSimState {
    pub(super) fn new(req: &CombatSolveRequest, panels: &[PanelSpec; 4], hot: bool) -> Self {
        let mut ult_energy = [0.0; 4];
        let mut ult_max = [100.0; 4];
        for i in 0..req.slots.len().min(4) {
            let cap = panels[i]
                .effective_ult_cost
                .max(req.slots[i].skills.ult_base_cost)
                .max(60.0);
            ult_max[i] = if panels[i].effective_ult_cost > 1.0 {
                panels[i].effective_ult_cost
            } else {
                cap
            };
            ult_energy[i] = if hot { ult_max[i] } else { 0.0 };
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
            laevat_ignore_fire_val: 20.0,
            typhoea_rev: 4,
            typhoea_arrows: 0,
            typhoea_ult_rain_charges: 0,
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
            pograni_sp_bank: 0.0,
            mifu_stage: 1,
            mifu_stage_until: 0.0,
            minghe_enhanced_until: 0.0,
            minghe_yinlei_stacks: 0,
            minghe_yinlei_until: 0.0,
            minghe_omni_conduct_until: 0.0,
            rossi_combo2_until: 0.0,
            rossi_claw_until: 0.0,
            rossi_claw_ticked_until: 0.0,
            purrche_counter_until: 0.0,
            dapan_prep_charges: 0,
            dapan_prep_until: 0.0,
            chen_slash_stacks: 0,
            chen_slash_until: 0.0,
            antal_last_trig: 0,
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
            yvonne_ult_until: 0.0,
            yvonne_ult_stacks: 0,
            yvonne_ult_stage: 0,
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
        let n = req.slots.len().min(4);
        for (i, p) in panels.iter().take(n).enumerate() {
            let _ = i;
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
                    for ally in 0..n {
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
    pub(super) fn has_active_buff(&self, id: u16) -> bool {
        for i in 0..self.buff_len {
            let b = &self.buffs[i];
            if b.id == id && b.expires_at > self.t {
                return true;
            }
        }

        false
    }

    #[inline]
    pub(super) fn has_phys_vuln(&self) -> bool {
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
    pub(super) fn settle_expired_ink(&mut self, force: bool) -> f64 {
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
        if self.mifu_stage > 1 && self.mifu_stage_until > 0.0 && self.t >= self.mifu_stage_until {
            self.mifu_stage = 1;
            self.mifu_stage_until = 0.0;
        }
        if self.yvonne_ult_until > 0.0 && self.t >= self.yvonne_ult_until {
            self.yvonne_ult_until = 0.0;
            self.yvonne_ult_stacks = 0;
            self.yvonne_ult_stage = 0;
        }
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
            || (op_code == OP_YVONNE && self.yvonne_ult_until > self.t)
    }

    #[inline]
    fn record_pograni_sp_recovery(
        &mut self,
        sp_amount: f64,
        slot_idx: usize,
        op: &OperatorSlotSpec,
    ) {
        if sp_amount <= 0.0 || op.level < 20 {
            return;
        }
        let threshold = if op.potential >= 3 { 60.0 } else { 80.0 };
        let max_stacks = if op.potential >= 3 { 5 } else { 3 };
        self.pograni_sp_bank += sp_amount;
        let gained = (self.pograni_sp_bank / threshold).floor() as u8;
        if gained == 0 {
            return;
        }
        self.pograni_sp_bank -= (gained as f64) * threshold;
        let step_atk = if op.level >= 40 { 0.08 } else { 0.05 };
        let step_em = if op.level >= 40 { 8.0 } else { 5.0 };
        let prev = self.find_buff_val(885 + slot_idx as u16);
        let prev_stacks = (prev / step_atk).round() as u8;
        let next_stacks = (prev_stacks + gained).min(max_stacks);
        self.upsert_buff(TimedBuff {
            id: 885 + slot_idx as u16,
            kind: BK_SELF_ATK,
            owner: slot_idx as u8,
            elem: ELEM_ALL,
            value: step_atk * (next_stacks as f64),
            expires_at: self.t + 20.0,
        });
        self.upsert_buff(TimedBuff {
            id: 890 + slot_idx as u16,
            kind: BK_SELF_ARTS,
            owner: slot_idx as u8,
            elem: ELEM_ALL,
            value: step_em * (next_stacks as f64),
            expires_at: self.t + 20.0,
        });
    }

    #[inline]
    fn stack_chen_zhanfeng(&mut self, slot_idx: usize, op: &OperatorSlotSpec, force_max: bool) {
        if op.op_code != OP_CHEN || op.level < 20 {
            return;
        }
        let step_v = if op.level >= 40 { 0.08 } else { 0.05 };
        self.chen_slash_stacks = if force_max {
            5
        } else if self.chen_slash_until > self.t {
            (self.chen_slash_stacks + 1).min(5)
        } else {
            1
        };
        self.chen_slash_until = self.t + 10.0;
        self.upsert_buff(TimedBuff {
            id: 892 + slot_idx as u16,
            kind: BK_SELF_ATK,
            owner: slot_idx as u8,
            elem: ELEM_ALL,
            value: step_v * (self.chen_slash_stacks as f64),
            expires_at: self.chen_slash_until,
        });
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

    #[allow(clippy::too_many_arguments)]
    fn compute_damage(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        hit_elem: u8,
        skill_mult: f64,
        skill_kind: u8,
        is_reaction: bool,
        extra_crit_dmg: f64,
        extra_dmg_bonus: f64,
        consume_combo_buff: bool,
    ) -> f64 {
        let now = self.t;
        let is_spell = hit_elem != ELEM_PHYSICAL;

        let mut runtime_atk_pct = panel.permanent_atk_pct;
        let mut extra_crit_rate = 0.0;
        let mut c_dmg_extra = extra_crit_dmg;
        if op.op_code == OP_YVONNE {
            let cold_crit = op.skills.yvonne_cryst_crit_dmg;
            if cold_crit > 0.0 {
                if self.frozen_until > now {
                    c_dmg_extra += cold_crit * 2.0;
                } else if self.inflict_elem == ELEM_CRYST && self.inflict_stacks > 0 {
                    c_dmg_extra += cold_crit;
                }
            }
            if self.yvonne_ult_until > now {
                runtime_atk_pct += op.skills.yvonne_ult_p5_atk_up;
                extra_crit_rate += 0.06 * (self.yvonne_ult_stacks as f64);
                if self.yvonne_ult_stacks >= 10 {
                    c_dmg_extra += 0.30;
                }
                c_dmg_extra += op.skills.yvonne_ult_p5_crit_dmg;
            }
        }
        let mut dmg_bonus =
            panel.elem_dmg_bonus[hit_elem as usize] + panel.all_dmg_bonus + extra_dmg_bonus;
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
                if op.op_code == OP_YVONNE
                    && self.yvonne_ult_until > now
                    && self.yvonne_ult_stacks > 0
                {
                    dmg_bonus += 0.03 * (self.yvonne_ult_stacks as f64);
                }
            } else if skill_kind != 4 {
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
            let elem_match =
                b.elem == ELEM_ALL || (b.elem == ELEM_SPELL && is_spell) || b.elem == hit_elem;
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
                BK_SELF_CRIT_DMG => {
                    if b.owner == slot_idx as u8 {
                        c_dmg_extra += b.value;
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

        if op.op_code == OP_LASTRITE
            && skill_kind == 3
            && hit_elem == ELEM_CRYST
            && cryst_vuln > 0.0
        {
            vuln += cryst_vuln * 0.5;
        }

        let mut status_taken = 0.0;
        if hit_elem == ELEM_PHYSICAL && self.endmin_crystal {
            vuln += 0.2;
        }
        if hit_elem == ELEM_PHYSICAL && self.fracture_until > now {
            status_taken += self.fracture_bonus;
        }
        if (is_spell || self.minghe_omni_conduct_until > now) && self.conduct_until > now {
            status_taken += self.conduct_bonus;
        }
        if hit_elem == ELEM_FIRE && self.burning_until > now {
            status_taken += self.burning_bonus;
        }

        if self.corrupt_until > now && self.corrupt_res_shred > 0.0 {
            shred += self.corrupt_res_shred;
        }
        if op.op_code == OP_LAEVAT && hit_elem == ELEM_FIRE && self.laevat_ignore_fire_until > now {
            shred += self.laevat_ignore_fire_val.max(10.0);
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
        let crit_mult = 1.0 + c_rate * (panel.crit_dmg + c_dmg_extra);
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
                    self.next_battle_stacks[slot_idx] =
                        (self.next_battle_stacks[slot_idx] + 1).min(2);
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

    #[allow(clippy::too_many_arguments)]
    fn trigger_forced_anomaly(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        anomaly: u8,
        dur_sec: f64,
        enh_rate: f64,
        extra_levels: u8,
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
                if op.op_code == OP_WULFGARD && op.level >= 20 {
                    self.upsert_buff(TimedBuff {
                        id: 615 + s as u16,
                        kind: BK_SELF_DMG,
                        owner: s,
                        elem: ELEM_FIRE,
                        value: if op.level >= 40 { 0.3 } else { 0.2 },
                        expires_at: now + 10.0,
                    });
                }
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
                self.compute_damage(
                    slot_idx,
                    op,
                    panel,
                    req,
                    ELEM_FIRE,
                    2.2 * enh_rate,
                    4,
                    true,
                    0.0,
                    0.0,
                    false,
                )
            }
            1 => {
                let step_lv = (1 + extra_levels).max(1);
                self.conduct_level = if self.conduct_until > now {
                    (self.conduct_level + step_lv).min(4)
                } else {
                    step_lv.min(4)
                };
                let eff_dur = if op.op_code == OP_MINGHE {
                    op.skills.minghe_conduct_dur.max(dur_sec)
                } else {
                    dur_sec
                };
                self.conduct_until = self.conduct_until.max(now + eff_dur);
                self.conduct_bonus =
                    (0.12 + 0.04 * (self.conduct_level as f64 - 1.0)) * (1.0 + enh);
                self.recent_events |= EV_CONDUCT;
                if op.op_code == OP_MINGHE && op.level >= 20 {
                    self.minghe_omni_conduct_until =
                        self.minghe_omni_conduct_until.max(self.conduct_until);
                    let prev_yl = if self.minghe_yinlei_until > now {
                        self.minghe_yinlei_stacks
                    } else {
                        0
                    };
                    self.minghe_yinlei_stacks = (prev_yl + self.conduct_level).min(12);
                    self.minghe_yinlei_until = now + 60.0;
                }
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
                self.compute_damage(
                    slot_idx, op, panel, req, ELEM_PULSE, 1.4, 4, true, 0.0, 0.0, false,
                )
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
                self.compute_damage(
                    slot_idx, op, panel, req, ELEM_CRYST, 1.5, 4, true, 0.0, 0.0, false,
                )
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
        self.antal_last_trig = 1;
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
            return self.compute_damage(
                slot_idx, op, panel, req, elem, 1.6, 4, true, 0.0, 0.0, false,
            );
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
            ELEM_FIRE => self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 10.0, 1.0, 0),
            ELEM_PULSE => self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0),
            ELEM_CRYST => self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0, 0),
            _ => self.trigger_forced_anomaly(slot_idx, op, panel, req, 3, 12.0, 1.0, 0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_phys_anomaly(
        &mut self,
        slot_idx: usize,
        op: &OperatorSlotSpec,
        panel: &PanelSpec,
        req: &CombatSolveRequest,
        panels: &[PanelSpec; 4],
        kind: u8,
        applied_cc: bool,
    ) -> f64 {
        let now = self.t;
        let s = slot_idx as u8;
        let enh = arts_anomaly_enhance(self.runtime_arts_intensity(slot_idx, panel));
        self.antal_last_trig = 2;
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

        let mut extra_dmg = 0.0;
        if self.endmin_crystal {
            self.endmin_crystal = false;
            self.recent_events |= EV_CONSUME;
            if let Some(es) = req.slots.iter().position(|x| x.op_code == OP_ENDMIN) {
                self.upsert_buff(TimedBuff {
                    id: 895 + es as u16,
                    kind: BK_SELF_ATK,
                    owner: es as u8,
                    elem: ELEM_ALL,
                    value: 0.3,
                    expires_at: now + 15.0,
                });
                if op.op_code != OP_ENDMIN {
                    extra_dmg += self.compute_damage(
                        es,
                        &req.slots[es],
                        &panels[es],
                        req,
                        ELEM_PHYSICAL,
                        4.0,
                        2,
                        false,
                        0.0,
                        0.0,
                        false,
                    );
                }
            }
        }

        if self.pograni_oaths > 0 && op.op_code != OP_POGRANI {
            self.pograni_oaths -= 1;
            let is_final = self.pograni_oaths == 0;
            let oath_sp = if is_final { 40.0 } else { 10.0 };
            if let Some(ps) = req.slots.iter().position(|x| x.op_code == OP_POGRANI) {
                self.add_sp(oath_sp, ps, &panels[ps]);
                self.record_pograni_sp_recovery(oath_sp, ps, &req.slots[ps]);
                extra_dmg += self.compute_damage(
                    ps,
                    &req.slots[ps],
                    &panels[ps],
                    req,
                    ELEM_PHYSICAL,
                    if is_final { 4.5 } else { 1.0 },
                    3,
                    false,
                    0.0,
                    0.0,
                    false,
                );
                if req.slots[ps].level >= 60 {
                    self.upsert_buff(TimedBuff {
                        id: 900 + s as u16,
                        kind: BK_SELF_ATK,
                        owner: s,
                        elem: ELEM_ALL,
                        value: 0.08,
                        expires_at: now + 10.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 904 + s as u16,
                        kind: BK_SELF_ARTS,
                        owner: s,
                        elem: ELEM_ALL,
                        value: 8.0,
                        expires_at: now + 10.0,
                    });
                }
            } else {
                self.add_sp(oath_sp, slot_idx, panel);
            }
        }

        // Official Endfield rule: 0-Break enemy hit by any physical anomaly enters 1 stack Break
        if kind == 0 || self.armor_break_stacks == 0 {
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
            return shatter + extra_dmg;
        }

        let consumed = self.armor_break_stacks.max(1);
        self.armor_break_stacks = 0;
        self.recent_events |= EV_CONSUME_NOGUARD | EV_CONSUME;

        if op.op_code == OP_DAPAN && op.level >= 20 {
            let step_v = if op.level >= 40 { 0.06 } else { 0.04 };
            self.upsert_buff(TimedBuff {
                id: 685 + s as u16,
                kind: BK_SELF_DMG,
                owner: s,
                elem: ELEM_PHYSICAL,
                value: step_v * (consumed.min(4) as f64),
                expires_at: now + 10.0,
            });
        }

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
                + extra_dmg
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

        let mut crush_amp = 1.0;
        let mut yinlei_dmg = 0.0;
        if self.minghe_yinlei_stacks > 0 && self.minghe_yinlei_until > now {
            let yl_cnt = self.minghe_yinlei_stacks;
            self.minghe_yinlei_stacks = 0;
            self.minghe_yinlei_until = 0.0;
            if let Some(ms) = req.slots.iter().position(|x| x.op_code == OP_MINGHE) {
                let m_op = &req.slots[ms];
                let m_panel = &panels[ms];
                crush_amp = 1.0 + m_op.skills.minghe_crush_amp;
                let m_em = self.runtime_arts_intensity(ms, m_panel);
                let yl_mult = (yl_cnt as f64)
                    * m_op.skills.minghe_yinlei_mult
                    * (1.0 + m_em * m_op.skills.minghe_arts_yinlei_rate);
                if yl_mult > 0.0 {
                    yinlei_dmg = self.compute_damage(
                        ms, m_op, m_panel, req, ELEM_PULSE, yl_mult, 4, false, 0.0, 0.0, false,
                    );
                }
            }
        }

        let crush_m = 1.5
            * (1.0 + consumed as f64)
            * if op.op_code == OP_DAPAN { 1.2 } else { 1.0 }
            * crush_amp;

        shatter
            + extra_dmg
            + yinlei_dmg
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

    pub(super) fn check_combo_ready(
        &self,
        slot_idx: usize,
        req: &CombatSolveRequest,
        panels: &[PanelSpec; 4],
    ) -> bool {
        let op = &req.slots[slot_idx];
        if op.op_code == OP_ROSSI && self.rossi_combo2_until > self.t + 0.01 {
            return true;
        }
        if self.combo_ready_at[slot_idx] > self.t + 0.01 {
            return false;
        }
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
                (ev & EV_LAST_COMBO) != 0
                    && self.armor_break_stacks == 0
                    && self.inflict_stacks == 0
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
            OP_MIFU => self.armor_break_stacks >= 3,
            OP_DAPAN => self.armor_break_stacks >= 4,
            OP_POGRANI => (ev & EV_CONSUME_NOGUARD) != 0,
            OP_LIFENG => {
                (ev & EV_LAST_COMBO) != 0 && (self.fracture_until > self.t || self.has_phys_vuln())
            }
            OP_ROSSI => self.armor_break_stacks >= 1 && self.inflict_stacks >= 1,
            OP_CAMILLE => (ev & EV_FIRE_CONSUMED) != 0,
            OP_JSSPSI => (ev & (EV_CRYST_CONSUMED | EV_FIRE_CONSUMED)) != 0,
            OP_ALESH => (ev & EV_CONSUME) != 0,
            OP_WULFGARD => (ev & EV_SPELL_INFLICT) != 0,
            OP_ANTAL => {
                (ev & EV_SPELL_INFLICT) != 0
                    || (ev & (EV_NOGUARD | EV_CONSUME_NOGUARD)) != 0
                    || self.antal_last_trig == 2
            }
            OP_MIMINO => {
                self.mimino_unit_until > self.t
                    && ((ev & EV_CC_CONTROL) != 0
                        || self.frozen_until > self.t
                        || self.immobilize_until > self.t)
            }
            OP_AKEKURI => self.stagger_until > self.t,
            OP_PURRCHE => (ev & EV_LAST_COMBO) != 0,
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
        let mult = j_op.skills.jue_cluster_mult;
        self.jue_cluster_hits += 1;
        if j_op.potential >= 5 && self.combo_ready_at[j_idx] > self.t {
            self.combo_ready_at[j_idx] = self.t + (self.combo_ready_at[j_idx] - self.t) * 0.7;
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

        self.compute_damage(
            j_idx,
            j_op,
            j_panel,
            req,
            ELEM_NATURAL,
            mult,
            3,
            false,
            0.0,
            0.0,
            false,
        )
    }

    fn exec_micro_or_stance(&mut self, kind: u8, ctx: &StepCtx<'_>) -> f64 {
        let StepCtx {
            slot_idx,
            op,
            panel,
            req,
            panels,
            zhuang_slot,
            tang_slot,
            has_sweetpie,
            in_charge_axis,
            ..
        } = *ctx;
        let sk = &op.skills;
        let mut step_dmg = 0.0;

        match kind {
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
                    value: sk.liino_atk_up,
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
                    sk.battle_mult,
                    1,
                    false,
                    0.0,
                    0.0,
                    false,
                );
                self.distribute_team_sp_charge(25.0, req, panels, true, in_charge_axis);
                self.advance_time(0.25, zhuang_slot);
                self.add_poise(sk.liino_toggle_poise, panel, has_sweetpie);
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
                        value: sk.mimino_cancel_amp,
                        expires_at: self.t + 15.0,
                    });
                    self.trigger_changxi(panel);
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
                    step_dmg += self.compute_damage(
                        slot_idx,
                        op,
                        panel,
                        req,
                        ELEM_PHYSICAL,
                        sk.mimino_cancel_mult,
                        1,
                        false,
                        0.0,
                        0.0,
                        false,
                    );
                    self.distribute_team_sp_charge(50.0, req, panels, true, in_charge_axis);
                    self.advance_time(0.65, zhuang_slot);
                    self.add_poise(sk.mimino_cancel_poise, panel, has_sweetpie);
                } else {
                    self.advance_time(0.3, zhuang_slot);
                }
            }
            ACT_PLUNGING_ATTACK => {
                let atk_elem = if sk.attack_phys {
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
                    sk.plunge_mult,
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
                        let t_sk = &t_op.skills;
                        let t_panel = &panels[ts];
                        let v_cnt = self.tang_vortex;
                        self.tang_vortex = 0;
                        let t_enh = if t_op.potential >= 5 { 2.4 } else { 1.6 };
                        let tornado_m = (1.0 + v_cnt as f64) * t_sk.tang_tornado_mult * t_enh;
                        if v_cnt >= 1 {
                            let v_val = if v_cnt >= 2 {
                                t_sk.tang_vuln_2
                            } else {
                                t_sk.tang_vuln_1
                            };
                            self.upsert_buff(TimedBuff {
                                id: BUFF_TANG_VULN,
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
                        step_dmg +=
                            self.apply_arts_infliction(ts, t_op, t_panel, req, ELEM_CRYST);
                        step_dmg += self.compute_damage(
                            ts,
                            t_op,
                            t_panel,
                            req,
                            ELEM_CRYST,
                            t_sk.tang_plunge_wave_mult + tornado_m,
                            3,
                            false,
                            0.0,
                            0.0,
                            false,
                        );
                        self.add_poise(t_sk.tang_plunge_poise, t_panel, has_sweetpie);
                    }
                }
                self.advance_time(0.85, zhuang_slot);
            }
            ACT_ULTIMATE_P2 => {
                self.jue_p2_ready = false;
                self.jue_array_until = 0.0;
                let mult = if !panel.stance_is_will {
                    sk.jue_p2_wisd_mult
                } else {
                    sk.jue_p2_will_mult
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
                self.add_poise(sk.jue_p2_poise, panel, has_sweetpie);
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
            _ => {}
        }

        step_dmg
    }

    fn exec_attack_chain(&mut self, ctx: &StepCtx<'_>) -> f64 {
        let StepCtx {
            slot_idx,
            op,
            panel,
            req,
            panels,
            zhuang_slot,
            lastrite_slot,
            has_sweetpie,
            ..
        } = *ctx;
        let sk = &op.skills;
        let mut step_dmg = 0.0;

        let in_laevat = op.op_code == OP_LAEVAT && self.laevat_ult_until > self.t;
        let in_zhuang = op.op_code == OP_ZHUANG && self.zhuang_ult_until > self.t;
        let in_yvonne = op.op_code == OP_YVONNE && self.yvonne_ult_until > self.t;
        let is_yv_finisher =
            in_yvonne && (self.yvonne_ult_stage >= 3 || self.yvonne_ult_until - self.t <= 2.3);

        if in_yvonne && !is_yv_finisher {
            self.yvonne_ult_stacks = (self.yvonne_ult_stacks + 5).min(10);
            self.yvonne_ult_stage += 1;
            step_dmg += self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_CRYST,
                sk.yvonne_ult_shot_mult * 8.0,
                0,
                false,
                0.0,
                0.0,
                false,
            );
            self.advance_time(1.65, zhuang_slot);
            self.add_sp(12.0, slot_idx, panel);
            self.add_poise(8.0, panel, has_sweetpie);
            return step_dmg;
        }

        if is_yv_finisher {
            self.heavy_count = self.heavy_count.saturating_add(1);
            self.yvonne_ult_stacks = 10;
            let has_frz = self.frozen_until > self.t;
            step_dmg += self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_CRYST,
                sk.yvonne_ult_shot_mult * 4.0,
                0,
                false,
                0.0,
                0.0,
                false,
            );
            let fin_m = sk.yvonne_ult_finisher_mult
                + if has_frz {
                    sk.yvonne_frozen_bonus_mult
                } else {
                    0.0
                };
            step_dmg += self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_CRYST,
                fin_m,
                3,
                false,
                0.0,
                0.0,
                false,
            );
            step_dmg += self.try_trigger_jue_cluster(req, panels);
            self.recent_events |= EV_LAST_COMBO;
            if has_frz {
                self.recent_events |= EV_FROZEN | EV_CONSUME;
                self.frozen_until = 0.0;
            }
            self.yvonne_ult_until = 0.0;
            self.yvonne_ult_stacks = 0;
            self.yvonne_ult_stage = 0;
            self.advance_time(1.85, zhuang_slot);
            self.add_sp(17.0, slot_idx, panel);
            self.add_poise(20.0, panel, has_sweetpie);
            return step_dmg;
        }

        if !in_laevat && !in_zhuang {
            self.heavy_count = self.heavy_count.saturating_add(1);
        }
        let is_yv_quick = op.op_code == OP_YVONNE && self.yvonne_instant_heavy;
        if is_yv_quick {
            self.yvonne_instant_heavy = false;
        }
        let dur = if is_yv_quick {
            1.05
        } else if in_laevat {
            2.45
        } else if in_zhuang {
            2.25
        } else if sk.attack_dur > 0.5 {
            sk.attack_dur
        } else {
            2.85
        };
        let (mut total_m, mut poise, mut atb_gain) =
            (sk.attack_mult, sk.attack_poise, sk.attack_atb);
        if in_laevat {
            total_m = sk.laevat_ult_attack_mult;
            poise = 24.0;
            atb_gain = 22.0;
            self.laevat_ignore_fire_val = sk.laevat_ignore_fire_res;
            step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
        } else if in_zhuang {
            total_m = sk.zhuang_ult_attack_mult;
            poise = 18.0;
            atb_gain = 20.0;
        } else if is_yv_quick {
            total_m = (total_m * 0.75).max(2.2);
        }
        let atk_elem = if in_laevat || in_zhuang || !sk.attack_phys {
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
            if is_yv_quick && op.level >= 60 { 0.5 } else { 0.0 },
            false,
        );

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
                step_dmg += self.apply_arts_infliction(lrs, lr_op, lr_panel, req, ELEM_CRYST);
                let pm =
                    lr_op.skills.battle_mult + if lr_op.potential >= 1 { 0.2 } else { 0.0 };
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

        if self.xaihi_crystal_charges > 0 {
            self.xaihi_crystal_charges -= 1;
            self.upsert_buff(TimedBuff {
                id: BUFF_XAIHI_AMP,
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

        if let Some(ls) = req.slots.iter().position(|s| s.op_code == OP_LAEVAT) {
            if self.inflict_elem == ELEM_FIRE && self.inflict_stacks > 0 {
                self.laevat_ignore_fire_val = req.slots[ls].skills.laevat_ignore_fire_res;
                self.last_consumed_stacks = self.inflict_stacks;
                self.laevat_molten = (self.laevat_molten + self.inflict_stacks).min(4);
                if self.laevat_molten >= 4 {
                    self.laevat_ignore_fire_until = self.t + 20.0;
                }
                self.inflict_elem = ELEM_NONE;
                self.inflict_stacks = 0;
                self.recent_events |= EV_CONSUME | EV_FIRE_CONSUMED;
            }
        }

        step_dmg += self.try_trigger_jue_cluster(req, panels);
        self.advance_time(dur, zhuang_slot);
        self.add_sp(atb_gain, slot_idx, panel);
        self.add_poise(poise, panel, has_sweetpie);
        self.recent_events |= EV_LAST_COMBO;

        step_dmg
    }

    fn exec_battle_skill(&mut self, ctx: &StepCtx<'_>) -> f64 {
        let StepCtx {
            slot_idx,
            op,
            panel,
            req,
            panels,
            zhuang_slot,
            has_sweetpie,
            in_charge_axis,
            is_primary_carry,
            ..
        } = *ctx;
        let sk = &op.skills;
        let mut step_dmg = 0.0;

        if op.op_code == OP_CAMILLE
            && self.camille_hunt_until > self.t
            && req.micro.early_bomb_and_derived_tech
        {
            self.camille_hunt_until = 0.0;
            let mult = sk.camille_hunt_mult;
            let sp_gain = sk.camille_hunt_atb;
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
                slot_idx, op, panel, req, ELEM_FIRE, mult, 2, false, 0.0, 0.0, false,
            );
            self.add_ult_energy(
                slot_idx,
                op.op_code,
                sk.camille_hunt_usp,
                panel,
                in_charge_axis,
                is_primary_carry,
            );
            self.advance_time(0.65, zhuang_slot);
            self.add_sp(sp_gain, slot_idx, panel);
            self.add_poise(sk.camille_hunt_poise, panel, has_sweetpie);
            self.recent_events |= EV_OTHER_COMBO;
            return step_dmg;
        }

        if op.op_code == OP_JSSPSI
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
            return 0.0;
        }

        if op.op_code == OP_PURRCHE && self.purrche_counter_until > self.t {
            self.purrche_counter_until = 0.0;
            self.apply_weapon_and_suit_on_cast(slot_idx, panel, 1);
            step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
            step_dmg += self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_NATURAL,
                sk.purrche_counter_mult,
                1,
                false,
                0.0,
                0.0,
                true,
            );
            self.advance_time(0.85, zhuang_slot);
            self.add_poise(20.0, panel, has_sweetpie);
            return step_dmg;
        }

        if op.op_code == OP_MIMINO && self.mimino_unit_until > self.t {
            self.mimino_unit_until = 0.0;
            if self.sp < 50.0 {
                self.advance_time(
                    ((50.0 - self.sp) / SP_NATURAL_REGEN_PER_SEC).min(4.0),
                    zhuang_slot,
                );
            }
            self.sp = (self.sp - 50.0).max(0.0);
            self.apply_weapon_and_suit_on_cast(slot_idx, panel, 1);
            self.upsert_buff(TimedBuff {
                id: 720,
                kind: BK_TEAM_AMP,
                owner: 255,
                elem: ELEM_PHYSICAL,
                value: sk.mimino_cancel_amp,
                expires_at: self.t + 15.0,
            });
            self.trigger_changxi(panel);
            step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
            step_dmg += self.compute_damage(
                slot_idx,
                op,
                panel,
                req,
                ELEM_PHYSICAL,
                sk.mimino_cancel_mult,
                1,
                false,
                0.0,
                0.0,
                true,
            );
            self.distribute_team_sp_charge(50.0, req, panels, true, in_charge_axis);
            self.advance_time(0.75, zhuang_slot);
            self.add_poise(sk.mimino_cancel_poise, panel, has_sweetpie);
            return step_dmg;
        }

        if op.op_code == OP_MIFU && self.mifu_stage > 1 && self.mifu_stage_until <= self.t {
            self.mifu_stage = 1;
            self.mifu_stage_until = 0.0;
        }

        let mut dur = 1.1;
        let mut raw_cost = sk.battle_sp_cost;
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
        let mut mult = sk.battle_mult;
        let mut hit_elem = if sk.battle_phys {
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
        let mut primary_skill_kind = 1u8;
        let mut battle_poise = sk.battle_poise;
        let mut follow_up_dmg = 0.0;

        self.stack_chen_zhanfeng(slot_idx, op, false);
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
                mult = sk.sweetpie_base_mult + sk.sweetpie_per_weapon_mult * (w_cnt as f64);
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
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                if w_cnt >= 3 {
                    step_dmg += self.trigger_forced_anomaly(
                        slot_idx,
                        op,
                        panel,
                        req,
                        0,
                        sk.sweetpie_burn_dur,
                        1.0,
                        0,
                    );
                }
            }
            OP_LAEVAT => {
                let in_ult = self.laevat_ult_until > self.t;
                self.laevat_ignore_fire_val = sk.laevat_ignore_fire_res;
                if in_ult {
                    self.laevat_ult_until += dur;
                }
                let had_four = self.laevat_molten >= 4;
                let base_m = if in_ult {
                    sk.laevat_ult_base_mult
                } else {
                    sk.laevat_base_mult
                };
                if had_four {
                    self.laevat_ignore_fire_until = self.t + 20.0;
                    if sk.laevat_sp_return > 0.0 {
                        refund_sp += sk.laevat_sp_return;
                    }
                    let extra_m = if in_ult {
                        sk.laevat_ult_molten_mult
                    } else {
                        sk.laevat_molten_mult
                    };
                    mult = base_m + extra_m;
                    self.laevat_molten = 0;
                    if !in_ult {
                        extra_self_usp += sk.laevat_molten_usp;
                    }
                    step_dmg += self.trigger_forced_anomaly(
                        slot_idx,
                        op,
                        panel,
                        req,
                        0,
                        sk.laevat_burn_dur,
                        sk.laevat_burn_extra_scaling,
                        0,
                    );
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
                if sk.typhoea_float_atk_up > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 755 + slot_idx as u16,
                        kind: BK_SELF_ATK,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.typhoea_float_atk_up,
                        expires_at: self.t + 4.0,
                    });
                }
                let arrows_used = self.typhoea_arrows.min(4);
                self.typhoea_arrows = self.typhoea_arrows.saturating_sub(arrows_used);
                let enh_shots = (arrows_used + 1).min(5);
                let norm_shots = 5 - enh_shots;
                let per_shot = (sk.typhoea_battle_mult - 0.5) / 5.0;
                mult = 0.5
                    + per_shot * (norm_shots as f64)
                    + per_shot * (enh_shots as f64) * sk.typhoea_arrow_enhance;
                if self.typhoea_ult_rain_charges > 0 {
                    mult += sk.typhoea_ult_rain_mult;
                    self.typhoea_ult_rain_charges = 0;
                }
                recover_sp += sk.typhoea_battle_atb;
                extra_self_usp += sk.typhoea_base_usp;
                let mut consumed_nat = false;
                if self.inflict_elem == ELEM_NATURAL && self.inflict_stacks > 0 {
                    let c = self.inflict_stacks.min(4);
                    self.inflict_stacks -= c;
                    if self.inflict_stacks == 0 {
                        self.inflict_elem = ELEM_NONE;
                    }
                    self.typhoea_rev = (self.typhoea_rev + c).min(8);
                    extra_self_usp += (c as f64) * sk.typhoea_per_stack_usp;
                    consumed_nat = true;
                }
                let rate = (if consumed_nat {
                    sk.typhoea_burst_rate
                } else {
                    1.0
                }) * sk.typhoea_arrow_enhance;
                for _ in 0..enh_shots {
                    step_dmg +=
                        self.trigger_forced_anomaly(slot_idx, op, panel, req, 4, 10.0, rate, 0);
                }
                step_dmg += self.try_trigger_jue_cluster(req, panels);
                self.recent_events |= EV_LAST_COMBO;
            }
            OP_JUE => {
                let is_wisd = !panel.stance_is_will;
                mult = if is_wisd {
                    sk.jue_wisd_battle_mult
                } else {
                    sk.jue_will_battle_mult
                };
                if is_wisd
                    && self.jue_prison_until > self.t
                    && req.micro.jue_prison_pull_and_detonate
                {
                    self.jue_prison_until = 0.0;
                    refund_sp += sk.jue_sp_return_wisd;
                    mult += sk.jue_prison_det_mult;
                    self.upsert_buff(TimedBuff {
                        id: 770,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: sk.jue_vuln_base,
                        expires_at: self.t + 6.0,
                    });
                }
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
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
                    if sk.zhuang_sp_return > 0.0 {
                        refund_sp += sk.zhuang_sp_return;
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
                    sk.zhuang_ult_per_hit
                } else {
                    sk.zhuang_per_hit
                };
                let c_bonus = if in_ult {
                    sk.zhuang_ult_conduct_bonus
                } else {
                    sk.zhuang_conduct_bonus
                };
                let c_mult = if had_conduct {
                    1.0 + c_bonus * (self.conduct_level.max(1) as f64)
                } else {
                    1.0
                };
                let per_hit = per_base * c_mult;
                mult = per_hit * ((self.zhuang_swords.saturating_sub(1)).max(1) as f64)
                    + per_hit * sk.zhuang_final_rate;
                if !in_ult {
                    extra_self_usp +=
                        ((self.zhuang_swords as f64) * sk.zhuang_usp_per_sword).min(54.0);
                } else {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                }
            }
            OP_AVYWENNA => {
                let recalled = self.avywen_lances + u8::from(self.avywen_strong_lance);
                if op.level >= 20 && recalled > 0 {
                    extra_self_usp += 4.0 * (recalled as f64);
                }
                let lances = self.avywen_lances.max(1) as f64;
                mult = sk.avywen_base_mult
                    + lances * sk.avywen_per_lance_mult
                    + if self.avywen_strong_lance {
                        sk.avywen_strong_lance_mult
                    } else {
                        0.0
                    };
                if self.avywen_strong_lance {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                }
                self.avywen_lances = 0;
                self.avywen_strong_lance = false;
            }
            OP_YVONNE => {
                if sk.yvonne_sp_return > 0.0 {
                    refund_sp += sk.yvonne_sp_return;
                }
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
                    if self.yvonne_ult_until <= self.t {
                        self.yvonne_instant_heavy = true;
                    }
                    mult = sk.yvonne_consume_base_mult + (l as f64) * sk.yvonne_per_layer_mult;
                    extra_self_usp += sk.yvonne_usp_base + (l as f64) * sk.yvonne_usp_per_layer;
                    step_dmg +=
                        self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0, 0);
                    if let Some(als) = req.slots.iter().position(|x| x.op_code == OP_ALESH) {
                        self.add_ult_energy(
                            als,
                            OP_ALESH,
                            4.0,
                            &panels[als],
                            in_charge_axis,
                            als == req.primary_carry_slot,
                        );
                    }
                } else {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
                }
            }
            OP_TANGTANG => {
                let v_cnt = self.tang_vortex;
                self.tang_vortex = 0;
                let p3 = if op.potential >= 3 { 1.1 } else { 1.0 };
                mult = (sk.tang_water_mult + (1.0 + v_cnt as f64) * sk.tang_tornado_mult) * p3;
                if v_cnt > 0 {
                    refund_sp += if v_cnt >= 2 {
                        sk.tang_sp_return_2 + if op.potential >= 1 { 10.0 } else { 0.0 }
                    } else {
                        sk.tang_sp_return_1
                    };
                    self.upsert_buff(TimedBuff {
                        id: BUFF_TANG_VULN,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_SPELL,
                        value: if v_cnt >= 2 {
                            sk.tang_vuln_2
                        } else {
                            sk.tang_vuln_1
                        },
                        expires_at: self.t + 15.0,
                    });
                    self.trigger_changxi(panel);
                }
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
            }
            OP_ARDELIA => {
                if self.corrupt_until > self.t {
                    self.corrupt_until = 0.0;
                    self.recent_events |= EV_CONSUME;
                    self.upsert_buff(TimedBuff {
                        id: BUFF_ARDELIA_VULN,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: sk.ardelia_vuln,
                        expires_at: self.t + 30.0,
                    });
                    self.trigger_changxi(panel);
                }
            }
            OP_GILBERTA => {
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
            }
            OP_ANTAL => {
                self.upsert_buff(TimedBuff {
                    id: BUFF_ANTAL_VULN,
                    kind: BK_ENEMY_VULN,
                    owner: 255,
                    elem: ELEM_PULSE,
                    value: sk.antal_vuln,
                    expires_at: self.t + 60.0,
                });
                self.upsert_buff(TimedBuff {
                    id: BUFF_ANTAL_VULN + 1,
                    kind: BK_ENEMY_VULN,
                    owner: 255,
                    elem: ELEM_FIRE,
                    value: sk.antal_vuln,
                    expires_at: self.t + 60.0,
                });
                self.trigger_changxi(panel);
            }
            OP_XAIHI => {
                mult = 0.0;
                dur = 0.7;
                self.xaihi_crystal_charges = 2;
                self.upsert_buff(TimedBuff {
                    id: BUFF_XAIHI_AMP,
                    kind: BK_TEAM_AMP,
                    owner: 255,
                    elem: ELEM_SPELL,
                    value: sk.xaihi_amp,
                    expires_at: self.t + 25.0,
                });
                self.trigger_changxi(panel);
            }
            OP_LIINO => {
                self.liino_singing_until = self.t + 60.0;
                self.upsert_buff(TimedBuff {
                    id: 710,
                    kind: BK_TEAM_ATK,
                    owner: 255,
                    elem: ELEM_ALL,
                    value: sk.liino_atk_up,
                    expires_at: self.t + 60.0,
                });
                self.trigger_changxi(panel);
            }
            OP_JSSPSI => {
                self.jsspsi_ink_until = self.t + sk.jsspsi_ink_dur;
                self.jsspsi_ink_rate = sk.jsspsi_ink_rate;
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
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, s1_elem);
            }
            OP_BOUNDA => {
                self.bounda_slow_until = self.t + 6.0;
                if req.micro.early_bomb_and_derived_tech {
                    self.bounda_bomb_until = self.t + sk.bounda_bomb_dur;
                    mult = 0.4;
                } else {
                    mult = sk.bounda_bomb_mult;
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                }
            }
            OP_LASTRITE => {
                dur = if req.main_control_slot == slot_idx {
                    0.35
                } else {
                    0.75
                };
                mult = 0.0;
                refund_sp += sk.lastrite_sp_return;
                extra_self_usp += sk.lastrite_usp;
                self.lastrite_infusion_until = self.t + sk.lastrite_infuse_dur;
            }
            OP_ALESH => {
                hit_elem = ELEM_PHYSICAL;
                if self.inflict_elem == ELEM_CRYST && self.inflict_stacks > 0 {
                    let l = self.inflict_stacks.min(4) as usize;
                    self.last_consumed_stacks = self.inflict_stacks;
                    self.inflict_elem = ELEM_NONE;
                    self.inflict_stacks = 0;
                    self.recent_events |= EV_CONSUME | EV_CRYST_CONSUMED;
                    recover_sp +=
                        [0.0, 15.0, 25.0, 35.0, 45.0][l] + if op.potential >= 1 { 10.0 } else { 0.0 };
                    if op.level >= 20 {
                        extra_self_usp += if op.level >= 40 { 12.0 } else { 9.0 };
                    }
                    step_dmg +=
                        self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0, 0);
                }
            }
            OP_ARCLIGHT => {
                if self.conduct_until > self.t {
                    self.conduct_until = 0.0;
                    self.recent_events |= EV_CONSUME | EV_CONDUCT_CONSUMED;
                    mult = sk.arclight_consume_mult;
                    hit_elem = ELEM_PULSE;
                    recover_sp += sk.arclight_consume_atb;
                } else {
                    mult = sk.battle_mult;
                    hit_elem = ELEM_PHYSICAL;
                }
            }
            OP_WULFGARD => {
                if self.burning_until > self.t || self.conduct_until > self.t {
                    self.burning_until = 0.0;
                    self.conduct_until = 0.0;
                    self.recent_events |= EV_CONSUME;
                    if op.level >= 40 {
                        refund_sp += 10.0;
                    }
                    mult = sk.wulfgard_consume_mult;
                } else {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                }
            }
            OP_POGRANI => {
                if sk.pograni_sp_return > 0.0 {
                    refund_sp += sk.pograni_sp_return;
                }
                if self.armor_break_stacks > 0 {
                    let l = self.armor_break_stacks.min(4) as usize;
                    let gained = [0.0, 5.0, 15.0, 25.0, 35.0][l];
                    recover_sp += gained;
                    self.record_pograni_sp_recovery(gained, slot_idx, op);
                }
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 2, false);
            }
            OP_ENDMIN => {
                if self.endmin_crystal {
                    mult += 4.0;
                    if op.potential >= 1 {
                        refund_sp += 50.0;
                    }
                }
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 1, false);
            }
            OP_LIFENG => {
                if (self.armor_break_stacks as f64) <= sk.lifeng_vuln_max_break + 1e-6 {
                    self.upsert_buff(TimedBuff {
                        id: BUFF_LIFENG_VULN,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_PHYSICAL,
                        value: sk.lifeng_vuln,
                        expires_at: self.t + 12.0,
                    });
                    self.trigger_changxi(panel);
                }
                mult += sk.lifeng_knockdown_proc_mult;
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_MIFU => {
                if self.mifu_stage == 1 {
                    mult = sk.mifu_s1_mult;
                    refund_sp += 50.0;
                    self.mifu_stage = 2;
                    self.mifu_stage_until = self.t + 12.0;
                } else if self.mifu_stage == 2 {
                    mult = sk.mifu_s2_mult;
                    battle_poise = 5.0;
                    let can_sky = self.armor_break_stacks >= 3;
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 1, false);
                    self.mifu_stage = if can_sky { 3 } else { 1 };
                    self.mifu_stage_until = if can_sky { self.t + 12.0 } else { 0.0 };
                } else {
                    let has_v = self.stagger_until > self.t
                        || self.fracture_until > self.t
                        || self.has_phys_vuln();
                    mult = sk.mifu_s3_mult * if has_v { sk.mifu_s3_talent_mult } else { 1.0 };
                    primary_skill_kind = 4;
                    battle_poise = 10.0;
                    self.mifu_stage = 1;
                    self.mifu_stage_until = 0.0;
                }
            }
            OP_MINGHE => {
                if self.minghe_enhanced_until > self.t {
                    self.minghe_enhanced_until = 0.0;
                    mult = sk.minghe_enhanced_mult;
                    hit_elem = ELEM_PULSE;
                    if sk.minghe_team_arts > 0.0 {
                        let n = req.slots.len().min(4);
                        for ally in 0..n {
                            self.upsert_buff(TimedBuff {
                                id: 920 + ally as u16,
                                kind: BK_SELF_ARTS,
                                owner: ally as u8,
                                elem: ELEM_ALL,
                                value: sk.minghe_team_arts,
                                expires_at: self.t + 20.0,
                            });
                        }
                    }
                    let consumed_p = if self.inflict_elem == ELEM_PULSE {
                        self.inflict_stacks
                    } else {
                        0
                    };
                    if consumed_p > 0 {
                        self.last_consumed_stacks = consumed_p;
                        self.inflict_elem = ELEM_NONE;
                        self.inflict_stacks = 0;
                        self.recent_events |= EV_CONSUME;
                        if op.potential >= 3 {
                            let prev = self.find_buff_val(930 + slot_idx as u16);
                            self.upsert_buff(TimedBuff {
                                id: 930 + slot_idx as u16,
                                kind: BK_SELF_DMG,
                                owner: slot_idx as u8,
                                elem: ELEM_PULSE,
                                value: (prev + 0.06 * (consumed_p as f64)).min(0.36),
                                expires_at: self.t + 25.0,
                            });
                        }
                    }
                    step_dmg += self.trigger_forced_anomaly(
                        slot_idx, op, panel, req, 1, 10.0, 1.0, consumed_p,
                    );
                    if consumed_p > 0 {
                        step_dmg +=
                            self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
                    }
                } else {
                    hit_elem = ELEM_PHYSICAL;
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
                }
            }
            OP_ROSSI => {
                let hb = self.armor_break_stacks > 0;
                mult = sk.rossi_base_mult;
                hit_elem = ELEM_PHYSICAL;
                extra_self_usp += sk.rossi_base_usp;
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
                if hb {
                    extra_self_usp += sk.rossi_break_usp;
                    if sk.rossi_sp_return > 0.0 {
                        refund_sp += sk.rossi_sp_return;
                    }
                    battle_poise += 15.0;
                    if sk.rossi_claw_vuln > 0.0 {
                        let claw_end = self.t + sk.rossi_claw_dur;
                        self.rossi_claw_until = claw_end;
                        self.upsert_buff(TimedBuff {
                            id: 940,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_PHYSICAL,
                            value: sk.rossi_claw_vuln,
                            expires_at: claw_end,
                        });
                        self.upsert_buff(TimedBuff {
                            id: 941,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_FIRE,
                            value: sk.rossi_claw_vuln,
                            expires_at: claw_end,
                        });
                        self.trigger_changxi(panel);
                        let bleed_start = self.t.max(self.rossi_claw_ticked_until);
                        let bleed_sec = (claw_end - bleed_start).clamp(0.0, 8.0);
                        if bleed_sec > 0.0 && sk.rossi_claw_dot_mult > 0.0 {
                            self.rossi_claw_ticked_until = bleed_start + bleed_sec;
                            follow_up_dmg += self.compute_damage(
                                slot_idx,
                                op,
                                panel,
                                req,
                                ELEM_PHYSICAL,
                                sk.rossi_claw_dot_mult * bleed_sec,
                                1,
                                false,
                                0.0,
                                0.0,
                                false,
                            );
                        }
                    }
                    let mut wolf_m = sk.rossi_break_bonus_mult;
                    if self.rossi_claw_until > self.t && sk.rossi_boil_mult > 0.0 {
                        let eff_c =
                            (panel.crit_rate + self.find_buff_val(835 + slot_idx as u16)).clamp(0.0, 1.0);
                        wolf_m += eff_c
                            * sk.rossi_boil_mult
                            * if self.burning_until > self.t {
                                1.5
                            } else {
                                1.0
                            };
                    }
                    follow_up_dmg += self.compute_damage(
                        slot_idx, op, panel, req, ELEM_FIRE, wolf_m, 1, false, 0.0, 0.0, false,
                    );
                }
            }
            OP_PURRCHE => {
                mult = 0.0;
                refund_sp += 40.0;
                if op.level >= 20 {
                    extra_self_usp += if op.level >= 40 { 10.0 } else { 6.0 };
                }
                self.purrche_counter_until = self.t + 10.0;
            }
            OP_MIMINO => {
                refund_sp += 50.0;
                self.mimino_unit_until = self.t + 15.0;
            }
            _ => {
                if (op.battle_tags_mask & TAG_RETURN) != 0 {
                    refund_sp += sk.generic_sp_return;
                }
                if (op.battle_tags_mask & (TAG_AIRBORNE | TAG_KNOCKDOWN | TAG_NOGUARD)) != 0 {
                    step_dmg += self.apply_phys_anomaly(
                        slot_idx,
                        op,
                        panel,
                        req,
                        panels,
                        0,
                        (op.battle_tags_mask & (TAG_AIRBORNE | TAG_KNOCKDOWN)) != 0,
                    );
                } else if (op.battle_tags_mask & TAG_FIRE_INFLICT) != 0 {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                    if op.op_code == OP_CAMILLE {
                        self.upsert_buff(TimedBuff {
                            id: BUFF_CAMILLE_VULN,
                            kind: BK_ENEMY_VULN,
                            owner: 255,
                            elem: ELEM_FIRE,
                            value: sk.camille_vuln,
                            expires_at: self.t + 45.0,
                        });
                        self.trigger_changxi(panel);
                    }
                } else if (op.battle_tags_mask & TAG_PULSE_INFLICT) != 0 {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                } else if (op.battle_tags_mask & TAG_CRYST_INFLICT) != 0 {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
                } else if (op.battle_tags_mask & TAG_NATURAL_INFLICT) != 0 {
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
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
                primary_skill_kind,
                false,
                0.0,
                0.0,
                primary_skill_kind == 1,
            );
        }
        step_dmg += follow_up_dmg;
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
        self.add_poise(battle_poise, panel, has_sweetpie);

        step_dmg
    }

    fn exec_combo_skill(&mut self, ctx: &StepCtx<'_>) -> f64 {
        let StepCtx {
            slot_idx,
            op,
            panel,
            req,
            panels,
            zhuang_slot,
            has_sweetpie,
            in_charge_axis,
            is_primary_carry,
            ..
        } = *ctx;
        let sk = &op.skills;
        let mut step_dmg = 0.0;

        let is_rossi_p2 = op.op_code == OP_ROSSI && self.rossi_combo2_until > self.t;
        let mut base_cd = sk.combo_base_cd.max(1.5);
        if op.op_code == OP_JUE && !panel.stance_is_will {
            base_cd = (base_cd - 6.0).max(6.0);
        }
        let mut eff_cd = (base_cd * (1.0 - panel.combo_cd_reduction)).max(1.5);
        if !is_rossi_p2 {
            if op.op_code == OP_DAPAN
                && self.dapan_prep_charges > 0
                && self.dapan_prep_until > self.t
            {
                self.dapan_prep_charges -= 1;
                eff_cd *= 0.6;
            }
            self.combo_ready_at[slot_idx] = self.t + eff_cd;
        }
        self.stack_chen_zhanfeng(slot_idx, op, false);
        self.apply_weapon_and_suit_on_cast(slot_idx, panel, 2);

        let mut mult = sk.combo_mult;
        let mut hit_elem = if sk.combo_phys {
            ELEM_PHYSICAL
        } else {
            op.element
        };
        let mut usp_gain = sk.combo_usp;
        let mut sp_gain = sk.combo_atb;
        let mut combo_poise = sk.combo_poise;
        let mut follow_up_dmg = 0.0;

        match op.op_code {
            OP_SWEETPIE => {
                self.sweetpie_weapons_held = self.sweetpie_weapons_held.saturating_sub(1);
                self.sweetpie_weapons_field = (self.sweetpie_weapons_field + 1).min(3);
                if !req.micro.sweetpie_field_pickup {
                    self.sweetpie_hot_nature = (self.sweetpie_hot_nature + 1).min(3);
                    self.sweetpie_weapons_held = self.sweetpie_weapons_held.max(1);
                    self.sweetpie_weapons_field = 0;
                }
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 4, 10.0, 1.0, 0);
            }
            OP_TYPHOEA => {
                let gain = (self.typhoea_rev / 2).max(1);
                self.typhoea_arrows = (self.typhoea_arrows + gain).min(4);
                self.typhoea_rev = 0;
            }
            OP_JUE => {
                let is_will = panel.stance_is_will;
                hit_elem = ELEM_NATURAL;
                self.jue_prison_until = self.t
                    + if is_will {
                        sk.jue_dur_will
                    } else {
                        sk.jue_dur_wisd
                    };
                let vul = if is_will {
                    sk.jue_vuln_base + (panel.will * sk.jue_vuln_per_will).min(sk.jue_vuln_will_cap)
                } else {
                    sk.jue_vuln_base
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
                if is_will {
                    mult = sk.jue_touch_mult + sk.jue_boom_mult;
                    let elem_apply = if self.inflict_elem != ELEM_NONE {
                        self.inflict_elem
                    } else if self.last_applied_spell_elem != ELEM_NONE {
                        self.last_applied_spell_elem
                    } else {
                        ELEM_NATURAL
                    };
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, elem_apply);
                } else {
                    mult = if req.micro.jue_prison_pull_and_detonate {
                        sk.jue_touch_mult
                    } else {
                        sk.jue_touch_mult + sk.jue_boom_mult
                    };
                }
            }
            OP_LIINO => {
                self.liino_refund_ready_until = self.t + 30.0;
            }
            OP_JSSPSI => {
                let base_l = self.last_consumed_stacks.clamp(1, 4);
                let eff_l = (base_l + if op.potential >= 5 { 1 } else { 0 }).min(5);
                mult =
                    sk.jsspsi_combo_base_mult + sk.jsspsi_combo_per_layer_mult * (eff_l as f64);
                if sk.jsspsi_p2_base_atk > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 815 + slot_idx as u16,
                        kind: BK_SELF_ATK,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.jsspsi_p2_base_atk
                            + sk.jsspsi_p2_per_layer_atk * (eff_l as f64),
                        expires_at: self.t + sk.jsspsi_p2_dur,
                    });
                }
            }
            OP_MIMINO => {
                if self.mimino_unit_until > self.t && req.micro.early_bomb_and_derived_tech {
                    self.mimino_unit_until = 0.0;
                    mult += sk.mimino_combo_det_mult;
                    self.upsert_buff(TimedBuff {
                        id: 720,
                        kind: BK_TEAM_AMP,
                        owner: 255,
                        elem: ELEM_PHYSICAL,
                        value: sk.mimino_combo_amp,
                        expires_at: self.t + 15.0,
                    });
                    self.trigger_changxi(panel);
                    step_dmg +=
                        self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
                }
            }
            OP_MIFU => {
                self.mifu_stage = 2;
                self.mifu_stage_until = self.t + 12.0;
                self.upsert_buff(TimedBuff {
                    id: 820,
                    kind: BK_ENEMY_VULN,
                    owner: 255,
                    elem: ELEM_PHYSICAL,
                    value: sk.mifu_vuln,
                    expires_at: self.t + sk.mifu_vuln_dur,
                });
                self.trigger_changxi(panel);
                if sk.mifu_p3_atk_up > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 822 + slot_idx as u16,
                        kind: BK_SELF_ATK,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.mifu_p3_atk_up,
                        expires_at: self.t + 20.0,
                    });
                }
            }
            OP_CAMILLE => {
                let p3 = if op.potential >= 3 { 1.3 } else { 1.0 };
                mult = sk.combo_mult;
                if self.has_active_buff(BUFF_CAMILLE_VULN) {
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
                    self.upsert_buff(TimedBuff {
                        id: 765,
                        kind: BK_TEAM_DMG,
                        owner: 255,
                        elem: ELEM_FIRE,
                        value: bps * 0.25 * (self.camille_blood_stacks as f64),
                        expires_at: self.t + 40.0,
                    });
                }
            }
            OP_LAEVAT => {
                if self.laevat_ult_until > self.t {
                    self.laevat_ult_until += 0.55;
                }
                self.laevat_ignore_fire_val = sk.laevat_ignore_fire_res;
                self.laevat_molten = (self.laevat_molten + 1).min(4);
                if self.laevat_molten >= 4 {
                    self.laevat_ignore_fire_until = self.t + 20.0;
                }
            }
            OP_ENDMIN => {
                self.endmin_crystal = true;
                if let Some(als) = req.slots.iter().position(|x| x.op_code == OP_ALESH) {
                    self.add_ult_energy(
                        als,
                        OP_ALESH,
                        4.0,
                        &panels[als],
                        in_charge_axis,
                        als == req.primary_carry_slot,
                    );
                }
            }
            OP_GILBERTA => {
                hit_elem = ELEM_NATURAL;
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_PERLICA => {
                if self.armor_break_stacks > 0 && op.level >= 40 {
                    mult *= 1.5;
                }
                step_dmg += self.trigger_forced_anomaly(
                    slot_idx,
                    op,
                    panel,
                    req,
                    1,
                    sk.perlica_conduct_dur,
                    1.0,
                    0,
                );
            }
            OP_ARDELIA => {
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 3, 7.0, 1.0, 0);
            }
            OP_AVYWENNA => {
                self.avywen_lances = (self.avywen_lances + 3).min(6);
                if op.level >= 20 {
                    usp_gain += 12.0;
                }
            }
            OP_ZHUANG => {
                let in_ult = self.zhuang_ult_until > self.t;
                mult = if in_ult {
                    sk.zhuang_ult_combo_mult
                } else {
                    sk.combo_mult
                };
                if self.inflict_elem == ELEM_PULSE && self.inflict_stacks > 0 {
                    usp_gain += (self.inflict_stacks as f64) * sk.zhuang_usp_per_pulse;
                    self.inflict_elem = ELEM_NONE;
                    self.inflict_stacks = 0;
                    self.recent_events |= EV_CONSUME;
                }
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0);
            }
            OP_TANGTANG => {
                self.tang_vortex = (self.tang_vortex + 1).min(2);
            }
            OP_YVONNE => {
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0, 0);
                if let Some(als) = req.slots.iter().position(|x| x.op_code == OP_ALESH) {
                    self.add_ult_energy(
                        als,
                        OP_ALESH,
                        4.0,
                        &panels[als],
                        in_charge_axis,
                        als == req.primary_carry_slot,
                    );
                }
            }
            OP_XAIHI => {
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
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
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
                mult = sk.lastrite_combo_base_mult
                    + sk.lastrite_combo_per_layer_mult * (layers as f64);
                usp_gain = sk.lastrite_combo_usp_base
                    + ((layers.saturating_sub(2)) as f64) * sk.lastrite_combo_usp_per_layer;
            }
            OP_DAPAN => {
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 1, false);
            }
            OP_POGRANI => {
                if self.pograni_oaths > 0 {
                    self.pograni_oaths -= 1;
                    mult += if self.pograni_oaths == 0 { 4.5 } else { 1.0 };
                    sp_gain += if self.pograni_oaths == 0 { 40.0 } else { 10.0 };
                }
                self.record_pograni_sp_recovery(sp_gain, slot_idx, op);
            }
            OP_LIFENG => {
                self.lifeng_combo_buff = true;
            }
            OP_ROSSI => {
                if is_rossi_p2 {
                    self.rossi_combo2_until = 0.0;
                    let prev_e = self.inflict_elem;
                    let layers = self.inflict_stacks.max(1);
                    if self.inflict_stacks > 0 {
                        self.last_consumed_stacks = self.inflict_stacks;
                        self.inflict_elem = ELEM_NONE;
                        self.inflict_stacks = 0;
                        self.recent_events |= EV_CONSUME;
                        if prev_e == ELEM_FIRE {
                            self.recent_events |= EV_FIRE_CONSUMED;
                        }
                        if prev_e == ELEM_CRYST {
                            self.recent_events |= EV_CRYST_CONSUMED;
                        }
                    }
                    mult = sk.rossi_combo2_base_mult
                        + (layers as f64) * sk.rossi_combo2_per_layer_mult;
                    usp_gain = 10.0;
                    combo_poise = 10.0;
                    self.upsert_buff(TimedBuff {
                        id: 835 + slot_idx as u16,
                        kind: BK_SELF_CRIT,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.rossi_combo2_crit_rate,
                        expires_at: self.t + 15.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 839 + slot_idx as u16,
                        kind: BK_SELF_CRIT_DMG,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.rossi_combo2_crit_dmg,
                        expires_at: self.t + 15.0,
                    });
                    step_dmg +=
                        self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
                    self.armor_break_stacks = (self.armor_break_stacks + 1).min(4);
                    self.recent_events |= EV_NOGUARD;
                    if self.rossi_claw_until > self.t && sk.rossi_boil_mult > 0.0 {
                        let eff_c = (panel.crit_rate + sk.rossi_combo2_crit_rate).clamp(0.0, 1.0);
                        let bm = eff_c
                            * sk.rossi_boil_mult
                            * if self.burning_until > self.t {
                                1.5
                            } else {
                                1.0
                            };
                        follow_up_dmg += self.compute_damage(
                            slot_idx, op, panel, req, ELEM_FIRE, bm, 2, false, 0.0, 0.0, false,
                        );
                    }
                } else {
                    self.rossi_combo2_until = self.t + 4.5;
                    mult = sk.rossi_combo1_mult;
                    usp_gain = 10.0;
                    combo_poise = 0.0;
                }
            }
            OP_MINGHE => {
                hit_elem = ELEM_PULSE;
                self.minghe_enhanced_until = self.t + 15.0;
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
            }
            OP_ESTELLA => {
                mult = sk.combo_mult
                    + if self.frozen_until > self.t {
                        sk.estella_frozen_bonus_mult
                    } else {
                        0.0
                    };
                self.upsert_buff(TimedBuff {
                    id: 840,
                    kind: BK_ENEMY_VULN,
                    owner: 255,
                    elem: ELEM_PHYSICAL,
                    value: sk.estella_vuln,
                    expires_at: self.t + 6.0,
                });
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_CHEN => {
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_WULFGARD => {
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
            }
            OP_BOUNDA => {
                let elem_apply = if self.inflict_elem == ELEM_CRYST {
                    ELEM_CRYST
                } else {
                    ELEM_NATURAL
                };
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, elem_apply);
            }
            OP_AKEKURI => {
                if op.level >= 20 {
                    let cap = if op.level >= 40 { 0.75 } else { 0.50 };
                    let per10 = if op.level >= 40 { 0.015 } else { 0.01 };
                    let ratio = ((panel.wisd / 10.0).floor() * per10).min(cap);
                    sp_gain = (sp_gain * (1.0 + ratio) * 10.0).round() / 10.0;
                }
            }
            OP_ANTAL => {
                if self.antal_last_trig == 2 && self.inflict_elem == ELEM_NONE {
                    step_dmg +=
                        self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
                } else {
                    let copy_e = if self.inflict_elem != ELEM_NONE {
                        self.inflict_elem
                    } else if self.last_applied_spell_elem != ELEM_NONE {
                        self.last_applied_spell_elem
                    } else {
                        ELEM_PULSE
                    };
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, copy_e);
                }
            }
            _ => {}
        }

        if mult > 0.0 {
            step_dmg += self.compute_damage(
                slot_idx, op, panel, req, hit_elem, mult, 2, false, 0.0, 0.0, false,
            );
        }
        step_dmg += follow_up_dmg;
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
        self.add_poise(combo_poise, panel, has_sweetpie);
        self.recent_events |= EV_OTHER_COMBO;

        step_dmg
    }

    fn exec_ultimate_skill(&mut self, ctx: &StepCtx<'_>) -> f64 {
        let StepCtx {
            slot_idx,
            op,
            panel,
            req,
            panels,
            zhuang_slot,
            has_sweetpie,
            ..
        } = *ctx;
        let sk = &op.skills;
        let mut step_dmg = 0.0;

        let mut dur = 1.4;
        self.ult_energy[slot_idx] = 0.0;
        self.ult_cd_ready_at[slot_idx] = self.t + sk.ult_cd.max(15.0);
        self.ult_casts[slot_idx] = self.ult_casts[slot_idx].saturating_add(1);
        self.stack_chen_zhanfeng(slot_idx, op, true);
        self.apply_weapon_and_suit_on_cast(slot_idx, panel, 3);

        let mut mult = sk.ult_mult;
        let mut hit_elem = if sk.ult_phys {
            ELEM_PHYSICAL
        } else {
            op.element
        };
        let mut sp_gain = sk.ult_atb;
        let mut extra_crit_dmg = 0.0;
        let mut follow_up_dmg = 0.0;

        match op.op_code {
            OP_SWEETPIE => {
                if req.micro.sweetpie_field_pickup {
                    self.sweetpie_food_field += 2;
                } else {
                    sp_gain += sk.sweetpie_food_atb;
                }
                hit_elem = ELEM_NATURAL;
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
            }
            OP_TYPHOEA => {
                let given = (sk.typhoea_arrows_given.round() as u8).max(1);
                self.typhoea_arrows = (self.typhoea_arrows + given).min(4);
                self.typhoea_ult_rain_charges = 5;
                if sk.typhoea_float_atk_up > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 755 + slot_idx as u16,
                        kind: BK_SELF_ATK,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.typhoea_float_atk_up,
                        expires_at: self.t + 8.0,
                    });
                }
            }
            OP_LAEVAT => {
                dur = 1.1;
                self.laevat_ult_until = self.t + dur + sk.laevat_ult_dur;
                self.laevat_ignore_fire_val = sk.laevat_ignore_fire_res;
                mult = 0.0;
            }
            OP_ENDMIN => {
                if self.endmin_crystal {
                    self.endmin_crystal = false;
                    self.recent_events |= EV_CONSUME;
                    self.upsert_buff(TimedBuff {
                        id: 895 + slot_idx as u16,
                        kind: BK_SELF_ATK,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: 0.3,
                        expires_at: self.t + 15.0,
                    });
                    mult += sk.endmin_crystal_break_mult;
                    if op.potential >= 3 {
                        self.ult_energy[slot_idx] =
                            (self.ult_energy[slot_idx] + 15.0).min(self.ult_max[slot_idx]);
                    }
                }
            }
            OP_GILBERTA => {
                let vul = sk.aglina_vuln_base
                    + (self.armor_break_stacks as f64) * sk.aglina_vuln_per_break;
                self.upsert_buff(TimedBuff {
                    id: 845,
                    kind: BK_ENEMY_VULN,
                    owner: 255,
                    elem: ELEM_SPELL,
                    value: vul,
                    expires_at: self.t + 8.0,
                });
                self.trigger_changxi(panel);
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
            }
            OP_JUE => {
                self.jue_array_until = self.t + sk.jue_array_dur;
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
                    step_dmg += self.trigger_forced_anomaly(
                        slot_idx,
                        op,
                        panel,
                        req,
                        3,
                        sk.jue_corrupt_dur,
                        1.0,
                        0,
                    );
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
                        step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, copy_e);
                    }
                }
                if !req.micro.jue_prison_pull_and_detonate {
                    mult += sk.jue_cluster_mult * 2.0;
                    self.jue_array_until = 0.0;
                }
            }
            OP_TANGTANG => {
                mult = sk.tang_field_mult;
                self.immobilize_until = self.immobilize_until.max(self.t + 3.0);
                self.recent_events |= EV_CC_CONTROL;
                if req.micro.tang_plunge_detonate {
                    self.tang_graphic_until = self.t + sk.tang_graphic_dur;
                    self.tang_natural_wave_pending = true;
                } else {
                    mult += sk.tang_natural_wave_mult;
                }
            }
            OP_BOUNDA => {
                if self.bounda_bomb_until > self.t {
                    self.bounda_bomb_until = 0.0;
                    mult += sk.bounda_bomb_mult * (1.0 + sk.bounda_boom_bonus);
                    step_dmg +=
                        self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
                }
                if (self.inflict_elem == ELEM_CRYST || self.inflict_elem == ELEM_NATURAL)
                    && self.inflict_stacks >= 2
                {
                    let e = self.inflict_elem;
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, e);
                }
            }
            OP_CAMILLE => {
                self.camille_hunt_until = self.t + sk.camille_hunt_dur;
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
            }
            OP_MIFU => {
                self.mifu_stage = 2;
                self.mifu_stage_until = self.t + 12.0;
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_MINGHE => {
                hit_elem = ELEM_PULSE;
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 1, false);
            }
            OP_XAIHI => {
                mult = 0.0;
                let amp_v =
                    (sk.xaihi_amp_base + panel.wisd * sk.xaihi_amp_per_wisd).min(sk.xaihi_amp_cap);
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
                let amp_v = (0.12 + panel.will * sk.liino_amp_per_will).min(0.32);
                self.liino_high_song_until = self.t + sk.liino_high_song_dur;
                self.upsert_buff(TimedBuff {
                    id: 710,
                    kind: BK_TEAM_ATK,
                    owner: 255,
                    elem: ELEM_ALL,
                    value: sk.liino_ult_atk_up,
                    expires_at: self.t + sk.liino_high_song_dur,
                });
                self.upsert_buff(TimedBuff {
                    id: 860,
                    kind: BK_TEAM_AMP,
                    owner: 255,
                    elem: ELEM_ALL,
                    value: amp_v,
                    expires_at: self.t + sk.liino_high_song_dur,
                });
                self.trigger_changxi(panel);
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0);
            }
            OP_ANTAL => {
                mult = 0.0;
                self.upsert_buff(TimedBuff {
                    id: 865,
                    kind: BK_TEAM_AMP,
                    owner: 255,
                    elem: ELEM_ALL,
                    value: sk.antal_amp,
                    expires_at: self.t + 12.0,
                });
                self.trigger_changxi(panel);
            }
            OP_JSSPSI => {
                let amp_v = sk.jsspsi_amp;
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
                self.add_ult_energy(
                    slot_idx,
                    op.op_code,
                    sk.lastrite_ult_refund_usp,
                    panel,
                    false,
                    true,
                );
            }
            OP_ZHUANG => {
                dur = 1.0;
                mult = 0.0;
                self.zhuang_ult_until = self.t + dur + sk.zhuang_ult_dur;
                self.zhuang_free_battle_ready = true;
            }
            OP_ARCLIGHT => {
                let _ = self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_PULSE);
                if self.inflict_elem == ELEM_PULSE {
                    self.inflict_elem = ELEM_NONE;
                    self.inflict_stacks = 0;
                    self.recent_events |= EV_CONSUME;
                }
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0);
            }
            OP_AVYWENNA => {
                self.avywen_strong_lance = true;
                if op.level >= 20 {
                    self.add_ult_energy(slot_idx, op.op_code, 4.0, panel, false, false);
                }
                if op.level >= 40 {
                    self.upsert_buff(TimedBuff {
                        id: 874,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_PULSE,
                        value: 0.1,
                        expires_at: self.t + 10.0,
                    });
                    self.trigger_changxi(panel);
                }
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
                dur = 0.75;
                mult = 0.0;
                self.yvonne_ult_until = self.t + dur + sk.yvonne_ult_dur;
                self.yvonne_ult_stacks = 0;
                self.yvonne_ult_stage = 1;
            }
            OP_LIFENG => {
                mult = sk.ult_mult
                    + if self.lifeng_combo_buff {
                        sk.lifeng_combo_bonus_mult
                    } else {
                        0.0
                    }
                    + sk.lifeng_knockdown_proc_mult * 2.0;
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_DAPAN => {
                self.dapan_prep_charges = 1;
                self.dapan_prep_until = self.t + 20.0;
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_POGRANI => {
                self.pograni_oaths = 5;
            }
            OP_ALESH => {
                hit_elem = ELEM_CRYST;
                sp_gain = sk.ult_atb;
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_CRYST);
            }
            OP_ROSSI => {
                extra_crit_dmg = sk.rossi_ult_crit_dmg;
                step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_FIRE);
                if self.rossi_claw_until > self.t && sk.rossi_boil_mult > 0.0 {
                    let eff_c =
                        (panel.crit_rate + self.find_buff_val(835 + slot_idx as u16)).clamp(0.0, 1.0);
                    let bm = eff_c
                        * sk.rossi_boil_mult
                        * if self.burning_until > self.t {
                            1.5
                        } else {
                            1.0
                        };
                    follow_up_dmg += self.compute_damage(
                        slot_idx, op, panel, req, ELEM_FIRE, bm, 3, false, 0.0, 0.0, false,
                    );
                }
            }
            OP_AKEKURI => {
                mult = 0.0;
                sp_gain = sk.akekuri_ult_atb;
                if op.level >= 60 {
                    self.lifeng_combo_buff = true;
                }
                if op.potential >= 3 {
                    self.upsert_buff(TimedBuff {
                        id: 878,
                        kind: BK_TEAM_ATK,
                        owner: 255,
                        elem: ELEM_ALL,
                        value: 0.1,
                        expires_at: self.t + 8.0,
                    });
                }
            }
            OP_MIMINO => {
                let vul = (sk.mimino_vuln_base + panel.will * sk.mimino_vuln_per_will)
                    .min(sk.mimino_vuln_cap);
                self.upsert_buff(TimedBuff {
                    id: 880,
                    kind: BK_ENEMY_VULN,
                    owner: 255,
                    elem: ELEM_PHYSICAL,
                    value: vul,
                    expires_at: self.t + 12.0,
                });
                self.trigger_changxi(panel);
                step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
            }
            OP_WULFGARD => {
                step_dmg +=
                    self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 5.0, 1.0, 0);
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
        step_dmg += follow_up_dmg;
        self.advance_time(dur, zhuang_slot);
        if sp_gain > 0.0 {
            self.add_sp(sp_gain, slot_idx, panel);
        }
        self.add_poise(sk.ult_poise, panel, has_sweetpie);

        step_dmg
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn exec_step(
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

        if self.tang_natural_wave_pending
            && self.tang_graphic_until > 0.0
            && self.t >= self.tang_graphic_until
            && step.kind != ACT_PLUNGING_ATTACK
        {
            self.tang_natural_wave_pending = false;
            self.tang_graphic_until = 0.0;
            if let Some(ts) = tang_slot {
                let wave_m = req.slots[ts].skills.tang_natural_wave_mult;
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
                    && req.micro.jsspsi_ink_soul_detonate)
                || (op.op_code == OP_PURRCHE && self.purrche_counter_until > self.t)
                || (op.op_code == OP_MIMINO && self.mimino_unit_until > self.t));
        if step.kind == ACT_ATTACK_CHAIN || (step.kind == ACT_BATTLE_SKILL && !is_derived_battle) {
            self.recent_events = 0;
        }

        let ctx = StepCtx {
            slot_idx,
            op,
            panel,
            req,
            panels,
            zhuang_slot,
            tang_slot,
            lastrite_slot,
            has_sweetpie,
            in_charge_axis,
            is_primary_carry,
        };

        step_dmg += match step.kind {
            ACT_ATTACK_CHAIN => self.exec_attack_chain(&ctx),
            ACT_BATTLE_SKILL => self.exec_battle_skill(&ctx),
            ACT_COMBO_SKILL => self.exec_combo_skill(&ctx),
            ACT_ULTIMATE_SKILL => self.exec_ultimate_skill(&ctx),
            _ => self.exec_micro_or_stance(step.kind, &ctx),
        };

        self.total_damage += step_dmg;
        if !in_charge_axis {
            self.burst_damage += step_dmg;
            self.burst_duration += self.t - t_start;
        }
    }
}
