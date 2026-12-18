use super::sim::{
    BUFF_ANTAL_VULN, BUFF_ARDELIA_VULN, BUFF_CAMILLE_VULN, BUFF_LIFENG_VULN, BUFF_TANG_VULN,
    BUFF_XAIHI_AMP, FastSimState, SimSummary, StepCompact,
};
use super::{
    ACT_ATTACK_CHAIN, ACT_BATTLE_SKILL, ACT_COMBO_SKILL, ACT_FIELD_PICKUP, ACT_LIINO_TOGGLE,
    ACT_PLUNGING_ATTACK, ACT_STANCE_CANCEL, ACT_ULTIMATE_P2, ACT_ULTIMATE_SKILL, ACT_WAIT_SP,
    BATTLE_CONSERVE, BATTLE_MAX_STACK, CombatSolveRequest, ELEM_CRYST, ELEM_FIRE, ELEM_NATURAL,
    ELEM_NONE, ELEM_PHYSICAL, ELEM_PULSE, OP_ANTAL, OP_ARCLIGHT, OP_ARDELIA, OP_AVYWENNA,
    OP_BOUNDA, OP_CAMILLE, OP_CHEN, OP_DAPAN, OP_ENDMIN, OP_GILBERTA, OP_JSSPSI, OP_JUE, OP_LAEVAT,
    OP_LASTRITE, OP_LIFENG, OP_LIINO, OP_MIFU, OP_MIMINO, OP_MINGHE, OP_PERLICA, OP_POGRANI,
    OP_PURRCHE, OP_ROSSI, OP_SWEETPIE, OP_TANGTANG, OP_TYPHOEA, OP_WULFGARD, OP_XAIHI, OP_YVONNE,
    OP_ZHUANG, PH_BURST, PH_CHARGE, PH_READY, PH_SETUP, PanelSpec, ROLE_BATTERY, ROLE_MAIN_DPS,
    ROLE_SUB_DPS, ROLE_SUPPORT, SP_NATURAL_REGEN_PER_SEC, SUIT_FIRE_NATR01, SUIT_USP01, TAG_CRUSH,
    TAG_CRYST_INFLICT, TAG_FIRE_INFLICT, TAG_FRACTURE, TAG_NATURAL_INFLICT, TAG_NOGUARD,
    TAG_PULSE_INFLICT, ULT_ALIGN_BURST, ULT_ASAP,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TeamContract {
    CrystStack,
    CrystFreeze,
    FireMolten,
    PulseConduct,
    JueWisdCorrupt,
    NaturalBurst,
    PhysicalBreak,
    General,
}

pub(super) fn detect_contract(req: &CombatSolveRequest, panels: &[PanelSpec; 4]) -> TeamContract {
    let pc_code = req.slots[req.primary_carry_slot].op_code;
    let has = |c: u8| req.slots.iter().any(|s| s.op_code == c);
    if pc_code == OP_JUE && !panels[req.primary_carry_slot].stance_is_will {
        return TeamContract::JueWisdCorrupt;
    }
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
    if pc_code == OP_TYPHOEA {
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

enum AxisStepResult {
    Stepped,
    Break,
    Fallthrough,
}

struct StandardPlanner<'a> {
    req: &'a CombatSolveRequest,
    panels: &'a [PanelSpec; 4],
    n: usize,
    rt: FastSimState,
    contract: TeamContract,
    record_steps: bool,

    jsspsi_slot: Option<usize>,
    lastrite_slot: Option<usize>,
    tang_slot: Option<usize>,
    jue_slot: Option<usize>,
    liino_slot: Option<usize>,
    sweetpie_slot: Option<usize>,
    camille_slot: Option<usize>,
    bounda_slot: Option<usize>,
    laevat_slot: Option<usize>,
    zhuang_slot: Option<usize>,
    perlica_slot: Option<usize>,
    arclight_slot: Option<usize>,
    yvonne_slot: Option<usize>,
    ardelia_slot: Option<usize>,
    lifeng_slot: Option<usize>,
    mifu_slot: Option<usize>,
    minghe_slot: Option<usize>,
    rossi_slot: Option<usize>,
    purrche_slot: Option<usize>,

    is_jue_will: bool,
    jsspsi_battle_elem: u8,

    steps: Vec<StepCompact>,
    recent_steps: [StepCompact; 64],
    step_len: usize,
    current_charge_round: u8,
    completed_charge_rounds: u8,
    round_milestone_pending: bool,
    steps_in_round: usize,
    round_start_time: f64,

    burst_cycle_armed: bool,
    primary_ult_fired: bool,
    jsspsi_ink_setup_in_burst: bool,
    completed_bursts: usize,
    align_wait_since: Option<f64>,

    target_charge_rounds: u8,
    single_cycle_auto: bool,
    max_time_limit: f64,
}

impl<'a> StandardPlanner<'a> {
    fn new(
        req: &'a CombatSolveRequest,
        panels: &'a [PanelSpec; 4],
        hot: bool,
        record_steps: bool,
    ) -> Self {
        let n = req.slots.len().min(4);
        let rt = FastSimState::new(req, panels, hot);
        let contract = detect_contract(req, panels);
        let find_slot = |code: u8| req.slots.iter().position(|s| s.op_code == code);
        let jue_slot = find_slot(OP_JUE);
        let single_cycle_auto = req.horizon_seconds <= 0.0;

        Self {
            req,
            panels,
            n,
            rt,
            contract,
            record_steps,
            jsspsi_slot: find_slot(OP_JSSPSI),
            lastrite_slot: find_slot(OP_LASTRITE),
            tang_slot: find_slot(OP_TANGTANG),
            jue_slot,
            liino_slot: find_slot(OP_LIINO),
            sweetpie_slot: find_slot(OP_SWEETPIE),
            camille_slot: find_slot(OP_CAMILLE),
            bounda_slot: find_slot(OP_BOUNDA),
            laevat_slot: find_slot(OP_LAEVAT),
            zhuang_slot: find_slot(OP_ZHUANG),
            perlica_slot: find_slot(OP_PERLICA),
            arclight_slot: find_slot(OP_ARCLIGHT),
            yvonne_slot: find_slot(OP_YVONNE),
            ardelia_slot: find_slot(OP_ARDELIA),
            lifeng_slot: find_slot(OP_LIFENG),
            mifu_slot: find_slot(OP_MIFU),
            minghe_slot: find_slot(OP_MINGHE),
            rossi_slot: find_slot(OP_ROSSI),
            purrche_slot: find_slot(OP_PURRCHE),
            is_jue_will: jue_slot.map(|j| panels[j].stance_is_will).unwrap_or(false),
            jsspsi_battle_elem: if req.slots[0].element == ELEM_FIRE {
                ELEM_FIRE
            } else {
                ELEM_CRYST
            },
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
            burst_cycle_armed: hot,
            primary_ult_fired: false,
            jsspsi_ink_setup_in_burst: false,
            completed_bursts: 0,
            align_wait_since: None,
            target_charge_rounds: if hot { 0 } else { req.charge_rounds },
            single_cycle_auto,
            max_time_limit: if single_cycle_auto {
                88.0
            } else {
                req.horizon_seconds
            },
        }
    }

    #[inline]
    fn is_ult_ready(&self, slot: usize) -> bool {
        self.rt.ult_energy[slot] >= self.rt.ult_max[slot] - 1e-6
            && self.rt.ult_cd_ready_at[slot] <= self.rt.t
    }

    #[inline]
    fn current_driver(&self) -> usize {
        if let Some(ls) = self
            .laevat_slot
            .filter(|_| self.rt.laevat_ult_until > self.rt.t)
        {
            ls
        } else if let Some(zs) = self
            .zhuang_slot
            .filter(|_| self.rt.zhuang_ult_until > self.rt.t)
        {
            zs
        } else if let Some(ys) = self
            .yvonne_slot
            .filter(|_| self.rt.yvonne_ult_until > self.rt.t || self.rt.yvonne_instant_heavy)
        {
            ys
        } else {
            self.req.main_control_slot.min(self.n - 1)
        }
    }

    fn push_exec(&mut self, slot: usize, kind: u8, phase: u8, wait_sec: Option<f64>) {
        let is_burst = phase == PH_SETUP || phase == PH_BURST;
        let round_idx = if is_burst {
            0
        } else {
            self.current_charge_round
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
        let prev_swords = self.rt.zhuang_swords;
        let prev_molten = self.rt.laevat_molten;
        let prev_prison_active = self.rt.jue_prison_until > self.rt.t;
        self.rt.exec_step(
            sc,
            self.req,
            self.panels,
            self.zhuang_slot,
            self.tang_slot,
            self.lastrite_slot,
            self.sweetpie_slot.is_some(),
        );
        if self.step_len < 64 {
            self.recent_steps[self.step_len] = sc;
        }
        self.step_len += 1;
        if self.record_steps {
            self.steps.push(sc);
        }

        if !is_burst {
            self.steps_in_round += 1;
            let opc = self.req.slots[slot].op_code;
            match self.contract {
                TeamContract::CrystStack => {
                    if opc == OP_LASTRITE && kind == ACT_COMBO_SKILL {
                        self.round_milestone_pending = true;
                    }
                }
                TeamContract::FireMolten => {
                    if opc == OP_LAEVAT
                        && kind == ACT_BATTLE_SKILL
                        && prev_molten >= 4
                        && self.rt.laevat_molten == 0
                    {
                        self.round_milestone_pending = true;
                    }
                }
                TeamContract::PulseConduct => {
                    if opc == OP_ZHUANG
                        && kind == ACT_BATTLE_SKILL
                        && self.rt.zhuang_swords > prev_swords
                    {
                        let per_cool = self
                            .perlica_slot
                            .map(|ps| self.rt.combo_ready_at[ps] > self.rt.t + 2.0)
                            .unwrap_or(true);
                        let zh_cool = self.rt.combo_ready_at[slot] > self.rt.t + 2.0;
                        if (self.current_charge_round == 1
                            && self.rt.zhuang_swords >= 4
                            && per_cool
                            && zh_cool)
                            || self.rt.zhuang_swords >= 9
                        {
                            self.round_milestone_pending = true;
                        }
                    }
                }
                TeamContract::CrystFreeze => {
                    if opc == OP_YVONNE && kind == ACT_COMBO_SKILL {
                        self.round_milestone_pending = true;
                    }
                }
                TeamContract::JueWisdCorrupt => {
                    if opc == OP_JUE
                        && kind == ACT_BATTLE_SKILL
                        && ((prev_prison_active
                            && self.rt.jue_prison_until == 0.0
                            && self.steps_in_round >= 4)
                            || (self.steps_in_round >= 7
                                && self.rt.t - self.round_start_time >= 7.5))
                    {
                        self.round_milestone_pending = true;
                    }
                }
                _ => {
                    if self.steps_in_round >= 6
                        && self.rt.t - self.round_start_time >= 7.5
                        && ((opc == OP_TYPHOEA && kind == ACT_BATTLE_SKILL)
                            || (opc == OP_JUE && kind == ACT_BATTLE_SKILL)
                            || (opc == OP_SWEETPIE && kind == ACT_BATTLE_SKILL)
                            || (opc == OP_POGRANI && kind == ACT_COMBO_SKILL)
                            || (opc == OP_ENDMIN && kind == ACT_BATTLE_SKILL)
                            || self.steps_in_round >= 9)
                    {
                        self.round_milestone_pending = true;
                    }
                }
            }
        }
    }

    fn try_micro_priority(&mut self, driver: usize) -> bool {
        let hold_plunge = self.burst_cycle_armed
            && self.contract == TeamContract::CrystStack
            && self.is_jue_will
            && self.rt.tang_graphic_until > self.rt.t + 1.45
            && self
                .jue_slot
                .map(|j| {
                    self.is_ult_ready(j) || self.rt.check_combo_ready(j, self.req, self.panels)
                })
                .unwrap_or(false);
        if self.req.micro.tang_plunge_detonate
            && self.rt.tang_graphic_until > self.rt.t
            && !hold_plunge
        {
            let ph = if self.burst_cycle_armed {
                PH_BURST
            } else {
                PH_CHARGE
            };
            self.push_exec(driver, ACT_PLUNGING_ATTACK, ph, None);
            return true;
        }

        if let Some(js) = self.jue_slot {
            if self.req.micro.jue_prison_pull_and_detonate && self.rt.jue_p2_ready {
                self.push_exec(js, ACT_ULTIMATE_P2, PH_BURST, None);
                return true;
            }
        }

        if let Some(cs) = self.camille_slot {
            if self.req.micro.early_bomb_and_derived_tech && self.rt.camille_hunt_until > self.rt.t
            {
                let ph = if self.burst_cycle_armed {
                    PH_BURST
                } else {
                    PH_CHARGE
                };
                self.push_exec(cs, ACT_BATTLE_SKILL, ph, None);
                return true;
            }
        }

        if let Some(js) = self.jsspsi_slot {
            if self.req.micro.jsspsi_ink_soul_detonate
                && self.rt.jsspsi_stage == 1
                && self.rt.jsspsi_ink_until > self.rt.t
                && self.rt.sp >= 15.0
            {
                let ph = if self.burst_cycle_armed {
                    PH_SETUP
                } else {
                    PH_CHARGE
                };
                self.push_exec(js, ACT_BATTLE_SKILL, ph, None);
                return true;
            }
        }

        if let Some(ms) = self.mifu_slot {
            if self.rt.mifu_stage == 3 && self.rt.mifu_stage_until > self.rt.t && self.rt.sp >= 50.0
            {
                let ph = if self.burst_cycle_armed {
                    PH_BURST
                } else {
                    PH_CHARGE
                };
                self.push_exec(ms, ACT_BATTLE_SKILL, ph, None);
                return true;
            }
        }

        if let Some(rs) = self.rossi_slot {
            if self.rt.rossi_combo2_until > self.rt.t
                && self.rt.rossi_combo2_until - self.rt.t <= 1.6
            {
                let ph = if self.burst_cycle_armed {
                    PH_BURST
                } else {
                    PH_CHARGE
                };
                self.push_exec(rs, ACT_COMBO_SKILL, ph, None);
                return true;
            }
        }

        if let Some(ps) = self.purrche_slot {
            if self.rt.purrche_counter_until > self.rt.t
                && (self.rt.inflict_elem == ELEM_NONE
                    || self.rt.inflict_elem == ELEM_NATURAL
                    || self.rt.inflict_stacks < 2)
            {
                let ph = if self.burst_cycle_armed {
                    PH_SETUP
                } else {
                    PH_CHARGE
                };
                self.push_exec(ps, ACT_BATTLE_SKILL, ph, None);
                return true;
            }
        }

        false
    }

    fn try_ready_combo(&mut self) -> bool {
        let mut best_combo: Option<(usize, i32)> = None;
        for i in 0..self.n {
            if !self.rt.check_combo_ready(i, self.req, self.panels) {
                continue;
            }
            if self.req.slots[i].op_code == OP_ROSSI
                && self.rt.rossi_combo2_until > self.rt.t + 1.8
                && self.rt.inflict_stacks > 0
                && self.rt.inflict_stacks < 4
            {
                let ally_can_pad = (0..self.n).any(|a| {
                    if a == i || !self.rt.check_combo_ready(a, self.req, self.panels) {
                        return false;
                    }
                    let ac = self.req.slots[a].op_code;
                    ac == OP_WULFGARD
                        || (ac == OP_JUE && self.is_jue_will)
                        || ac == OP_BOUNDA
                        || ac == OP_ANTAL
                        || ac == OP_XAIHI
                });
                if ally_can_pad {
                    continue;
                }
            }
            if self.req.slots[i].op_code == OP_LASTRITE
                && !self.burst_cycle_armed
                && self.rt.inflict_elem == ELEM_CRYST
                && self.rt.inflict_stacks == 3
            {
                let hold = self.rt.lastrite_infusion_until > self.rt.t
                    || (self.req.micro.tang_plunge_detonate
                        && self.rt.tang_graphic_until > self.rt.t)
                    || (self.rt.sp >= 85.0
                        && (self.tang_slot.is_some()
                            || self.rt.lastrite_infusion_until <= self.rt.t
                            || (self.jsspsi_slot.is_some()
                                && self.jsspsi_battle_elem == ELEM_CRYST
                                && self.rt.jsspsi_ink_until <= self.rt.t)));
                if hold {
                    continue;
                }
            }
            let pr = combo_order_prio(self.req.slots[i].op_code, self.panels[i].stance_is_will);
            if best_combo.map(|(_, bp)| pr > bp).unwrap_or(true) {
                best_combo = Some((i, pr));
            }
        }

        if let Some((cs, _)) = best_combo {
            let ph = if self.burst_cycle_armed {
                PH_SETUP
            } else {
                PH_CHARGE
            };
            self.push_exec(cs, ACT_COMBO_SKILL, ph, None);
            return true;
        }

        false
    }

    fn try_transition_or_next_round(&mut self, driver: usize) -> bool {
        let carry_ready = self.is_ult_ready(self.req.primary_carry_slot);
        let next_completed = self.completed_charge_rounds + u8::from(self.round_milestone_pending);
        let rounds_ok =
            self.target_charge_rounds == 0 || next_completed >= self.target_charge_rounds;
        let zhuang_ok = !(self.contract == TeamContract::PulseConduct
            && self.req.slots[self.req.primary_carry_slot].op_code == OP_ZHUANG
            && (self.perlica_slot.is_some() || self.arclight_slot.is_some())
            && self.target_charge_rounds == 0)
            || self.rt.zhuang_swords >= 9
            || self.rt.t >= 38.0;
        let cryst_clean = self.contract != TeamContract::CrystStack
            || self.round_milestone_pending
            || self.rt.inflict_elem != ELEM_CRYST
            || self.rt.t >= 48.0;

        if carry_ready && rounds_ok && zhuang_ok && cryst_clean && !self.burst_cycle_armed {
            let cryst_top_off = self.contract == TeamContract::CrystStack
                && self.tang_slot.is_some()
                && (0..self.n).all(|i| {
                    i == self.req.primary_carry_slot
                        || self.req.slots[i].ult_rule != ULT_ALIGN_BURST
                        || self.rt.ult_energy[i] / self.rt.ult_max[i] >= 0.82
                });
            let nearly_ready = !cryst_top_off
                && (0..self.n).any(|i| {
                    if i == self.req.primary_carry_slot
                        || self.req.slots[i].ult_rule != ULT_ALIGN_BURST
                    {
                        return false;
                    }
                    let pct = self.rt.ult_energy[i] / self.rt.ult_max[i];
                    (0.78..1.0).contains(&pct)
                });
            if nearly_ready && self.align_wait_since.is_none() {
                self.align_wait_since = Some(self.rt.t);
            }
            let wait_briefly = nearly_ready
                && self
                    .align_wait_since
                    .map(|ws| self.rt.t - ws < 3.6)
                    .unwrap_or(false);
            if !wait_briefly {
                if self.contract == TeamContract::CrystStack
                    && self.tang_slot.is_some()
                    && self.rt.inflict_elem == ELEM_NONE
                    && self.rt.t + 6.0 < self.max_time_limit
                {
                    let sp_w = ((100.0 - self.rt.sp) / SP_NATURAL_REGEN_PER_SEC).max(0.0);
                    let raw_t_rem = if self.rt.tang_vortex == 0 {
                        self.tang_slot
                            .map(|ts| (self.rt.combo_ready_at[ts] - self.rt.t - 1.05).max(0.0))
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let t_cd_w = if raw_t_rem <= 3.5 { raw_t_rem } else { 0.0 };
                    let pre_w = sp_w.max(t_cd_w);
                    if pre_w > 0.2 {
                        self.push_exec(driver, ACT_WAIT_SP, PH_READY, Some(pre_w + 0.05));
                        return true;
                    }
                }
                self.round_milestone_pending = false;
                self.burst_cycle_armed = true;
                self.primary_ult_fired = false;
                self.jsspsi_ink_setup_in_burst = false;
            }
        }

        if !self.burst_cycle_armed && self.round_milestone_pending && !carry_ready {
            if self.contract == TeamContract::CrystStack {
                let lr_rem = self
                    .lastrite_slot
                    .map(|lrs| (self.rt.combo_ready_at[lrs] - self.rt.t - 2.5).max(0.0))
                    .unwrap_or(0.0);
                let tang_rem = self
                    .tang_slot
                    .map(|ts| (self.rt.combo_ready_at[ts] - self.rt.t - 2.5).max(0.0))
                    .unwrap_or(0.0);
                let target_sp = if self.jsspsi_slot.is_some()
                    && self.jsspsi_battle_elem == ELEM_CRYST
                    && self.rt.jsspsi_ink_until <= self.rt.t + 1.5
                {
                    175.0
                } else {
                    100.0
                };
                let sp_rem = ((target_sp - self.rt.sp) / SP_NATURAL_REGEN_PER_SEC).max(0.0);
                let wait_next = lr_rem.max(tang_rem).max(sp_rem);
                if wait_next > 0.25 && self.rt.t + wait_next < self.max_time_limit - 4.0 {
                    self.push_exec(driver, ACT_WAIT_SP, PH_CHARGE, Some(wait_next + 0.12));
                    return true;
                }
            }
            self.round_milestone_pending = false;
            self.completed_charge_rounds += 1;
            self.current_charge_round += 1;
            self.steps_in_round = 0;
            self.round_start_time = self.rt.t;
        }

        false
    }

    fn try_pre_battle_weave(&mut self, driver: usize) -> bool {
        let ph = if self.burst_cycle_armed {
            PH_SETUP
        } else {
            PH_CHARGE
        };

        if let Some(ss) = self.sweetpie_slot {
            if self.req.micro.sweetpie_field_pickup
                && (self.rt.sweetpie_food_field > 0
                    || (self.rt.sweetpie_weapons_field >= 2 && self.rt.sweetpie_hot_nature < 3)
                    || (self.rt.sweetpie_weapons_held == 0 && self.rt.sweetpie_weapons_field > 0))
            {
                self.push_exec(ss, ACT_FIELD_PICKUP, ph, None);
                return true;
            }
        }

        let in_jue_cluster = self.rt.jue_array_until > self.rt.t && self.rt.jue_cluster_hits < 2;
        if let Some(js) = self.jue_slot {
            if !self.is_jue_will
                && self.req.micro.jue_prison_pull_and_detonate
                && !in_jue_cluster
                && self.rt.jue_prison_until > self.rt.t + 0.02
            {
                if self.rt.sp >= 100.0 {
                    self.push_exec(js, ACT_BATTLE_SKILL, ph, None);
                    return true;
                }
                let sp_w = (100.0 - self.rt.sp) / SP_NATURAL_REGEN_PER_SEC;
                if self.contract == TeamContract::JueWisdCorrupt
                    && self.rt.sp >= 45.0
                    && sp_w + 0.08 <= self.rt.jue_prison_until - self.rt.t
                {
                    self.push_exec(driver, ACT_WAIT_SP, ph, Some(sp_w + 0.04));
                    return true;
                }
            }
        }
        if self.contract == TeamContract::JueWisdCorrupt
            && !self.burst_cycle_armed
            && self.rt.jue_prison_until <= self.rt.t
            && self.rt.inflict_elem != ELEM_NONE
            && self.rt.inflict_elem != ELEM_NATURAL
            && (self.rt.sp < 145.0
                || self
                    .perlica_slot
                    .map(|ps| {
                        self.rt.combo_ready_at[ps] <= self.rt.t
                            && self.rt.conduct_until <= self.rt.t + 1.5
                            && self.rt.sp < 165.0
                    })
                    .unwrap_or(false))
        {
            self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
            return true;
        }

        if let Some(ys) = self.yvonne_slot {
            if self.rt.yvonne_ult_until > self.rt.t {
                let is_final =
                    self.rt.yvonne_ult_stage >= 3 || self.rt.yvonne_ult_until - self.rt.t <= 2.3;
                if is_final
                    && self.rt.frozen_until <= self.rt.t
                    && (self.rt.inflict_elem == ELEM_CRYST || self.rt.inflict_elem == ELEM_NATURAL)
                    && self.rt.inflict_stacks >= 1
                    && self.rt.sp >= 100.0
                {
                    self.push_exec(ys, ACT_BATTLE_SKILL, PH_BURST, None);
                    return true;
                }
                self.push_exec(ys, ACT_ATTACK_CHAIN, PH_BURST, None);
                return true;
            }
        }
        if self.rt.lastrite_infusion_until > self.rt.t {
            self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
            return true;
        }
        if let Some(ys) = self.yvonne_slot {
            if self.rt.yvonne_instant_heavy
                || (self.rt.frozen_until > self.rt.t && self.rt.combo_ready_at[ys] <= self.rt.t)
            {
                self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
                return true;
            }
        }
        if self.contract == TeamContract::FireMolten
            && self.laevat_slot.is_some()
            && self.rt.inflict_elem == ELEM_FIRE
            && (self.rt.inflict_stacks >= 2
                || (self.rt.laevat_molten == 3 && self.rt.inflict_stacks >= 1))
            && self.rt.laevat_molten < 4
        {
            self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
            return true;
        }
        if let Some(zs) = self.zhuang_slot {
            if self.contract == TeamContract::PulseConduct
                && self.rt.conduct_until <= self.rt.t
                && ((self.rt.inflict_elem == ELEM_PULSE
                    && self.rt.inflict_stacks >= 1
                    && self.rt.combo_ready_at[zs] <= self.rt.t)
                    || self
                        .perlica_slot
                        .map(|ps| {
                            self.rt.combo_ready_at[ps] <= self.rt.t
                                && self.rt.combo_ready_at[zs] > self.rt.t + 1.5
                        })
                        .unwrap_or(false))
            {
                self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
                return true;
            }
            if self.contract == TeamContract::PulseConduct
                && !self.burst_cycle_armed
                && self.rt.zhuang_swords >= 6
                && self.rt.zhuang_swords < 9
                && self.rt.conduct_until > self.rt.t
                && self.rt.conduct_level == 1
                && self
                    .perlica_slot
                    .map(|ps| self.rt.combo_ready_at[ps] <= self.rt.t)
                    .unwrap_or(false)
            {
                self.push_exec(driver, ACT_ATTACK_CHAIN, PH_CHARGE, None);
                return true;
            }
        }
        if self.rt.xaihi_crystal_charges > 0 {
            self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
            return true;
        }
        if let Some(lfs) = self.lifeng_slot {
            if self.contract == TeamContract::PhysicalBreak
                && self.rt.combo_ready_at[lfs] <= self.rt.t
                && (self.rt.fracture_until > self.rt.t || self.rt.has_phys_vuln())
            {
                self.push_exec(driver, ACT_ATTACK_CHAIN, ph, None);
                return true;
            }
        }

        if let Some(lns) = self.liino_slot {
            if self.req.micro.liino_toggle_charge
                && !self.burst_cycle_armed
                && self.rt.sp >= 25.0
                && self.rt.liino_toggle_cd_until <= self.rt.t
                && self.rt.t > 4.0
                && self.req.slots[self.req.primary_carry_slot].op_code != OP_LASTRITE
            {
                let cap = self.rt.ult_max[self.req.primary_carry_slot];
                let cur = self.rt.ult_energy[self.req.primary_carry_slot];
                let one_g = 1.625 * self.panels[self.req.primary_carry_slot].ult_charge_eff;
                if cur < cap && cap - cur <= one_g * 2.5 {
                    self.push_exec(lns, ACT_LIINO_TOGGLE, PH_READY, None);
                    return true;
                }
            }
        }

        false
    }

    fn run_burst_axis(&mut self, driver: usize) -> AxisStepResult {
        if let Some(js) = self.jsspsi_slot {
            if !self.primary_ult_fired
                && !self.jsspsi_ink_setup_in_burst
                && self.rt.jsspsi_ink_until <= self.rt.t
                && self.rt.sp >= 100.0
                && (self.contract != TeamContract::FireMolten
                    || self.jsspsi_battle_elem == ELEM_FIRE)
                && (self.contract != TeamContract::CrystStack
                    || self.jsspsi_battle_elem == ELEM_CRYST)
            {
                self.jsspsi_ink_setup_in_burst = true;
                self.push_exec(js, ACT_BATTLE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }

        if self.contract == TeamContract::CrystStack && !self.primary_ult_fired {
            if let Some(ts) = self.tang_slot {
                let tang_need_ult =
                    !self.is_ult_ready(ts) && self.rt.ult_cd_ready_at[ts] <= self.rt.t;
                let jsspsi_need_ult = self
                    .jsspsi_slot
                    .map(|j| !self.is_ult_ready(j) && self.rt.ult_cd_ready_at[j] <= self.rt.t)
                    .unwrap_or(false);
                if self.rt.inflict_elem == ELEM_NONE || tang_need_ult || jsspsi_need_ult {
                    let already_cast = (0..self.step_len.min(64)).rev().any(|k| {
                        let st = self.recent_steps[k];
                        st.round_idx == 0 && st.slot == ts as u8 && st.kind == ACT_BATTLE_SKILL
                    });
                    if !already_cast {
                        let sp_w = ((100.0 - self.rt.sp) / SP_NATURAL_REGEN_PER_SEC).max(0.0);
                        let raw_cd_w = if self.rt.tang_vortex == 0 {
                            (self.rt.combo_ready_at[ts] - self.rt.t - 1.05).max(0.0)
                        } else {
                            0.0
                        };
                        let cd_w = if raw_cd_w <= 3.5 { raw_cd_w } else { 0.0 };
                        let nw = sp_w.max(cd_w);
                        if nw > 0.15 {
                            self.push_exec(driver, ACT_WAIT_SP, PH_SETUP, Some(nw + 0.05));
                        } else {
                            self.push_exec(ts, ACT_BATTLE_SKILL, PH_SETUP, None);
                        }
                        return AxisStepResult::Stepped;
                    }
                }
            }
        }

        if self.contract == TeamContract::CrystStack {
            if let Some(js) = self.jsspsi_slot {
                if (self.req.slots[js].role == ROLE_SUPPORT
                    || self.req.slots[js].role == ROLE_BATTERY)
                    && self.is_ult_ready(js)
                {
                    self.push_exec(js, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                    return AxisStepResult::Stepped;
                }
            }
            if let Some(ts) = self.tang_slot {
                if self.req.primary_carry_slot != ts && self.is_ult_ready(ts) {
                    self.push_exec(ts, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                    return AxisStepResult::Stepped;
                }
            }
        }

        let mut best_sup_ult: Option<(usize, i32)> = None;
        for i in 0..self.n {
            let r = self.req.slots[i].role;
            if (r != ROLE_SUPPORT && r != ROLE_BATTERY) || !self.is_ult_ready(i) {
                continue;
            }
            if self.contract == TeamContract::JueWisdCorrupt
                && !self.primary_ult_fired
                && self.req.slots[i].op_code == OP_GILBERTA
            {
                continue;
            }
            let pr = match self.req.slots[i].op_code {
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
            self.push_exec(su, ACT_ULTIMATE_SKILL, PH_SETUP, None);
            return AxisStepResult::Stepped;
        }

        if let Some(ts) = self.tang_slot {
            if self.req.primary_carry_slot != ts && self.is_ult_ready(ts) {
                self.push_exec(ts, ACT_ULTIMATE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }

        if self.contract == TeamContract::JueWisdCorrupt
            && !self.primary_ult_fired
            && self.is_ult_ready(self.req.primary_carry_slot)
        {
            if let Some(js) = self.jue_slot {
                let wears_donghuo = self.panels[js].suit_code == SUIT_FIRE_NATR01;
                let donghuo_ready = !wears_donghuo || self.rt.buff_rem(620 + js as u16) > 6.2;
                let need_corrupt = self.rt.corrupt_until <= self.rt.t + 6.5 || !donghuo_ready;
                if need_corrupt {
                    if self.rt.inflict_elem != ELEM_NONE
                        && self.rt.inflict_elem != ELEM_NATURAL
                        && self.rt.sp >= 100.0
                    {
                        self.push_exec(js, ACT_BATTLE_SKILL, PH_SETUP, None);
                        return AxisStepResult::Stepped;
                    }
                    if self.rt.inflict_elem == ELEM_NONE && self.rt.sp >= 175.0 {
                        let off_slot = (0..self.n).find(|&k| {
                            let kop = &self.req.slots[k];
                            if kop.op_code == OP_JUE || kop.op_code == OP_LIINO {
                                return false;
                            }
                            if kop.op_code == OP_JSSPSI {
                                return self.rt.jsspsi_ink_until <= self.rt.t;
                            }
                            kop.op_code == OP_TANGTANG
                                || (kop.battle_tags_mask
                                    & (TAG_PULSE_INFLICT | TAG_CRYST_INFLICT | TAG_FIRE_INFLICT))
                                    != 0
                        });
                        if let Some(os) = off_slot {
                            let already_primed = (0..self.step_len.min(64)).rev().any(|k| {
                                let st = self.recent_steps[k];
                                st.round_idx == 0
                                    && st.slot == os as u8
                                    && st.kind == ACT_BATTLE_SKILL
                            });
                            if !already_primed {
                                self.push_exec(os, ACT_BATTLE_SKILL, PH_SETUP, None);
                                return AxisStepResult::Stepped;
                            }
                        }
                    }
                }
            }
        }

        if self.req.slots[self.req.primary_carry_slot].op_code == OP_YVONNE
            && self.is_ult_ready(self.req.primary_carry_slot)
            && self.rt.inflict_elem == ELEM_NONE
            && self.rt.frozen_until <= self.rt.t
            && self.rt.sp >= 180.0
        {
            let starter = self.tang_slot.unwrap_or(self.req.primary_carry_slot);
            self.push_exec(starter, ACT_BATTLE_SKILL, PH_SETUP, None);
            return AxisStepResult::Stepped;
        }
        if let Some(mhs) = self.minghe_slot {
            if self.rt.minghe_enhanced_until > self.rt.t && self.rt.sp >= 100.0 {
                self.push_exec(mhs, ACT_BATTLE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }
        if let (Some(lrs), Some(ts)) = (self.lastrite_slot, self.tang_slot) {
            if self.req.primary_carry_slot == lrs
                && self.is_ult_ready(lrs)
                && self.rt.inflict_elem == ELEM_CRYST
                && self.rt.inflict_stacks == 2
                && self.rt.combo_ready_at[lrs] <= self.rt.t
                && self.rt.sp >= 100.0
            {
                self.push_exec(ts, ACT_BATTLE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }
        if let Some(ss) = self.sweetpie_slot {
            if self.rt.sweetpie_hot_nature >= 3 && self.rt.sp >= 100.0 {
                self.push_exec(ss, ACT_BATTLE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }
        if let Some(bs) = self.bounda_slot {
            if self.req.micro.early_bomb_and_derived_tech
                && self.rt.bounda_bomb_until <= self.rt.t
                && self.is_ult_ready(bs)
                && self.rt.sp >= 100.0
            {
                self.push_exec(bs, ACT_BATTLE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }
        if let Some(ads) = self.ardelia_slot {
            if self.rt.corrupt_until > self.rt.t
                && self.rt.sp >= 100.0
                && !self.rt.has_active_buff(BUFF_ARDELIA_VULN)
            {
                self.push_exec(ads, ACT_BATTLE_SKILL, PH_SETUP, None);
                return AxisStepResult::Stepped;
            }
        }

        let mut ready_dps: Option<usize> = None;
        for i in 0..self.n {
            let r = self.req.slots[i].role;
            if i != self.req.primary_carry_slot
                && (r == ROLE_MAIN_DPS || r == ROLE_SUB_DPS)
                && self.is_ult_ready(i)
            {
                ready_dps = Some(i);
                break;
            }
        }
        if ready_dps.is_none() && self.is_ult_ready(self.req.primary_carry_slot) {
            ready_dps = Some(self.req.primary_carry_slot);
        }
        if let Some(du) = ready_dps {
            if du == self.req.primary_carry_slot {
                self.primary_ult_fired = true;
            }
            self.push_exec(du, ACT_ULTIMATE_SKILL, PH_BURST, None);
            return AxisStepResult::Stepped;
        }

        if let Some(zs) = self.zhuang_slot {
            if self.rt.zhuang_ult_until > self.rt.t
                && (self.rt.zhuang_free_battle_ready || self.rt.sp >= 100.0)
            {
                let casts = (0..self.step_len.min(64))
                    .filter(|&k| {
                        let st = self.recent_steps[k];
                        st.phase == PH_BURST && st.slot == zs as u8 && st.kind == ACT_BATTLE_SKILL
                    })
                    .count();
                if self.rt.zhuang_free_battle_ready || casts < 2 {
                    self.push_exec(zs, ACT_BATTLE_SKILL, PH_BURST, None);
                    return AxisStepResult::Stepped;
                }
            }
        }
        if let Some(ys) = self.yvonne_slot {
            if self.rt.yvonne_ult_until > self.rt.t {
                let is_final =
                    self.rt.yvonne_ult_stage >= 3 || self.rt.yvonne_ult_until - self.rt.t <= 2.3;
                if is_final
                    && self.rt.frozen_until <= self.rt.t
                    && (self.rt.inflict_elem == ELEM_CRYST || self.rt.inflict_elem == ELEM_NATURAL)
                    && self.rt.inflict_stacks >= 1
                    && self.rt.sp >= 100.0
                {
                    self.push_exec(ys, ACT_BATTLE_SKILL, PH_BURST, None);
                    return AxisStepResult::Stepped;
                }
                self.push_exec(ys, ACT_ATTACK_CHAIN, PH_BURST, None);
                return AxisStepResult::Stepped;
            }
        }
        if let Some(ls) = self.laevat_slot {
            if self.rt.laevat_ult_until > self.rt.t + 0.25 {
                let l_steps = (0..self.step_len.min(64))
                    .filter(|&k| {
                        let st = self.recent_steps[k];
                        st.phase == PH_BURST && st.slot == ls as u8
                    })
                    .count();
                if l_steps < 12 {
                    let rem_ult = self.rt.laevat_ult_until - self.rt.t;
                    let kind = if self.rt.sp >= 100.0
                        && (self.rt.laevat_molten >= 4
                            || (rem_ult <= 2.5 && self.rt.laevat_molten >= 2))
                    {
                        ACT_BATTLE_SKILL
                    } else {
                        ACT_ATTACK_CHAIN
                    };
                    self.push_exec(ls, kind, PH_BURST, None);
                    return AxisStepResult::Stepped;
                }
            }
        }
        if let Some(mhs) = self.minghe_slot {
            if self.rt.minghe_enhanced_until > self.rt.t && self.rt.sp >= 100.0 {
                self.push_exec(mhs, ACT_BATTLE_SKILL, PH_BURST, None);
                return AxisStepResult::Stepped;
            }
        }
        if let Some(mfs) = self.mifu_slot {
            if self.rt.mifu_stage == 2
                && self.rt.mifu_stage_until > self.rt.t
                && self.rt.sp >= 50.0
                && (self.rt.armor_break_stacks >= 3 || self.rt.mifu_stage_until - self.rt.t <= 3.0)
            {
                self.push_exec(mfs, ACT_BATTLE_SKILL, PH_BURST, None);
                return AxisStepResult::Stepped;
            }
        }
        if self.req.slots[self.req.primary_carry_slot].op_code == OP_TYPHOEA
            && self.primary_ult_fired
            && self.rt.typhoea_arrows >= 2
            && self.rt.sp >= 100.0
        {
            let casts = (0..self.step_len.min(64))
                .filter(|&k| {
                    let st = self.recent_steps[k];
                    st.phase == PH_BURST
                        && st.slot == self.req.primary_carry_slot as u8
                        && st.kind == ACT_BATTLE_SKILL
                })
                .count();
            if casts < 2 {
                self.push_exec(
                    self.req.primary_carry_slot,
                    ACT_BATTLE_SKILL,
                    PH_BURST,
                    None,
                );
                return AxisStepResult::Stepped;
            }
        }
        if self.jue_slot.is_some()
            && self.req.micro.jue_prison_pull_and_detonate
            && self.rt.jue_array_until > self.rt.t
            && self.rt.jue_cluster_hits < 2
        {
            self.push_exec(driver, ACT_ATTACK_CHAIN, PH_BURST, None);
            return AxisStepResult::Stepped;
        }
        if let Some(js) = self.jsspsi_slot {
            if self.req.micro.jsspsi_ink_soul_detonate
                && self.rt.jsspsi_soul_active
                && self.rt.jsspsi_ink_pool > 0.0
            {
                self.push_exec(js, ACT_STANCE_CANCEL, PH_BURST, None);
                return AxisStepResult::Stepped;
            }
        }
        if let Some(lns) = self.liino_slot {
            if self.req.micro.liino_toggle_charge
                && self.rt.liino_high_song_until > self.rt.t + 2.5
                && self.rt.sp >= 25.0
            {
                self.push_exec(lns, ACT_LIINO_TOGGLE, PH_BURST, None);
                return AxisStepResult::Stepped;
            }
        }

        self.burst_cycle_armed = false;
        self.primary_ult_fired = false;
        self.jsspsi_ink_setup_in_burst = false;
        self.align_wait_since = None;
        self.completed_bursts += 1;

        if self.single_cycle_auto {
            AxisStepResult::Break
        } else {
            AxisStepResult::Fallthrough
        }
    }

    fn score_battle_candidate(&self, slot_idx: usize) -> Option<i32> {
        let op = &self.req.slots[slot_idx];
        let opc = op.op_code;
        if opc == OP_LIINO {
            return None;
        }
        let mifu_active =
            if opc == OP_MIFU && self.rt.mifu_stage > 1 && self.rt.mifu_stage_until > self.rt.t {
                self.rt.mifu_stage
            } else {
                1
            };
        let needed = if opc == OP_MIFU && mifu_active > 1 {
            50.0
        } else {
            100.0
        };
        if self.rt.sp < needed {
            return None;
        }
        if opc == OP_MIMINO && self.rt.mimino_unit_until > self.rt.t {
            return None;
        }

        if opc == OP_JUE && self.is_jue_will {
            if self.contract != TeamContract::NaturalBurst && self.contract != TeamContract::General
            {
                return None;
            }
            let kick =
                self.contract == TeamContract::NaturalBurst && self.rt.inflict_elem == ELEM_NONE;
            if !kick && op.battle_rule == BATTLE_CONSERVE && self.rt.sp < 260.0 {
                return None;
            }
        } else if op.battle_rule == BATTLE_CONSERVE && self.rt.sp < 240.0 {
            return None;
        }

        if opc == OP_JSSPSI && self.rt.jsspsi_ink_until > self.rt.t {
            return None;
        }
        if opc == OP_JSSPSI
            && ((self.contract == TeamContract::CrystStack
                && self.jsspsi_battle_elem != ELEM_CRYST)
                || (self.contract == TeamContract::FireMolten
                    && self.jsspsi_battle_elem != ELEM_FIRE
                    && self.rt.inflict_elem == ELEM_FIRE))
        {
            return None;
        }
        if self.contract == TeamContract::CrystStack && self.rt.inflict_elem == ELEM_CRYST {
            let non_cryst = if opc == OP_JSSPSI {
                self.jsspsi_battle_elem != ELEM_CRYST
            } else {
                (op.battle_tags_mask & (TAG_FIRE_INFLICT | TAG_PULSE_INFLICT | TAG_NATURAL_INFLICT))
                    != 0
                    || opc == OP_JUE
            };
            if non_cryst {
                return None;
            }
        }
        if self.contract == TeamContract::CrystFreeze
            && self.rt.frozen_until > self.rt.t
            && (op.battle_tags_mask & (TAG_NOGUARD | TAG_CRUSH | TAG_FRACTURE)) != 0
        {
            return None;
        }
        if opc == OP_SWEETPIE
            && op.battle_rule == BATTLE_MAX_STACK
            && self.rt.sweetpie_hot_nature + self.rt.sweetpie_weapons_field < 3
        {
            return None;
        }
        if opc == OP_LAEVAT
            && op.battle_rule == BATTLE_MAX_STACK
            && self.rt.laevat_molten < 4
            && self.rt.sp < 255.0
        {
            return None;
        }
        if opc == OP_WULFGARD
            && (self.contract == TeamContract::FireMolten
                || op.role == ROLE_SUPPORT
                || op.role == ROLE_BATTERY)
            && (self.rt.burning_until > self.rt.t || self.rt.conduct_until > self.rt.t)
        {
            return None;
        }

        let mut sc: i32 = -1;
        match self.contract {
            TeamContract::CrystStack => {
                let has_tv = self.rt.has_active_buff(BUFF_TANG_VULN);
                let lr_in_round = (0..self.step_len.min(64)).any(|k| {
                    let st = self.recent_steps[k];
                    st.round_idx == self.current_charge_round
                        && self.req.slots[st.slot as usize].op_code == OP_LASTRITE
                        && st.kind == ACT_BATTLE_SKILL
                });
                if opc == OP_TANGTANG
                    && self.rt.inflict_elem == ELEM_CRYST
                    && self.rt.inflict_stacks == 3
                {
                    sc = 98;
                } else if opc == OP_JSSPSI && self.rt.jsspsi_ink_until <= self.rt.t {
                    sc = 97;
                } else if opc == OP_LASTRITE
                    && self.rt.lastrite_infusion_until <= self.rt.t
                    && (!lr_in_round
                        || (self.rt.inflict_elem == ELEM_CRYST
                            && self.rt.inflict_stacks == 2
                            && self.rt.tang_vortex == 0
                            && self.rt.jsspsi_ink_until > self.rt.t + 1.5))
                    && (self.rt.inflict_elem == ELEM_NONE
                        || (self.rt.inflict_elem == ELEM_CRYST && self.rt.inflict_stacks <= 2))
                    && self.rt.ult_energy[slot_idx] < self.rt.ult_max[slot_idx]
                {
                    sc = 95;
                } else if opc == OP_TANGTANG
                    && (self.rt.tang_vortex >= 1
                        || self.rt.inflict_elem == ELEM_NONE
                        || (self.rt.inflict_elem == ELEM_CRYST && self.rt.inflict_stacks < 4)
                        || !has_tv)
                {
                    sc = 94;
                } else if opc == OP_XAIHI
                    && self.rt.xaihi_crystal_charges == 0
                    && !self.rt.has_active_buff(BUFF_XAIHI_AMP)
                {
                    sc = 88;
                } else if opc == OP_LASTRITE
                    && self.rt.lastrite_infusion_until <= self.rt.t
                    && (self.tang_slot.is_none() || self.rt.sp >= 190.0)
                    && (self.rt.ult_energy[slot_idx] < self.rt.ult_max[slot_idx]
                        || (self.rt.inflict_elem == ELEM_CRYST && self.rt.inflict_stacks < 4))
                {
                    sc = 84;
                }
            }
            TeamContract::CrystFreeze => {
                if opc == OP_YVONNE
                    && (self.rt.inflict_elem == ELEM_CRYST || self.rt.inflict_elem == ELEM_NATURAL)
                    && self.rt.inflict_stacks >= 2
                {
                    sc = 96;
                } else if opc == OP_JSSPSI && self.rt.jsspsi_ink_until <= self.rt.t {
                    sc = 92;
                } else if opc == OP_XAIHI
                    && self.rt.xaihi_crystal_charges == 0
                    && !self.rt.has_active_buff(BUFF_XAIHI_AMP)
                {
                    sc = 90;
                } else if opc == OP_TANGTANG
                    && (self.rt.tang_vortex >= 1
                        || self.rt.inflict_elem == ELEM_NONE
                        || (self.rt.inflict_elem == ELEM_CRYST && self.rt.inflict_stacks < 3))
                {
                    sc = 89;
                } else if opc == OP_YVONNE
                    && self.rt.inflict_elem == ELEM_CRYST
                    && self.rt.inflict_stacks >= 1
                    && self.rt.sp >= 180.0
                {
                    sc = 83;
                } else if opc == OP_YVONNE
                    && self.rt.inflict_elem == ELEM_NONE
                    && self.rt.sp >= 210.0
                {
                    sc = 75;
                }
            }
            TeamContract::FireMolten => {
                if opc == OP_LAEVAT && self.rt.laevat_molten >= 4 {
                    sc = 98;
                } else if opc == OP_SWEETPIE
                    && self.rt.sweetpie_hot_nature + self.rt.sweetpie_weapons_field >= 3
                {
                    sc = 95;
                } else if opc == OP_JSSPSI
                    && self.jsspsi_battle_elem == ELEM_FIRE
                    && self.rt.jsspsi_ink_until <= self.rt.t
                {
                    sc = 93;
                } else if opc == OP_CAMILLE
                    && (self.rt.inflict_elem == ELEM_NONE
                        || !self.rt.has_active_buff(BUFF_CAMILLE_VULN))
                {
                    sc = 90;
                } else if opc == OP_WULFGARD
                    && self.rt.burning_until <= self.rt.t
                    && self.rt.conduct_until <= self.rt.t
                    && (self.rt.inflict_elem == ELEM_NONE
                        || (self.rt.inflict_elem == ELEM_FIRE
                            && self.rt.inflict_stacks < 2
                            && self.rt.sp >= 190.0
                            && op.battle_rule != BATTLE_CONSERVE))
                {
                    sc = if self.rt.inflict_elem == ELEM_NONE {
                        if op.battle_rule == BATTLE_CONSERVE && self.camille_slot.is_some() {
                            78
                        } else {
                            89
                        }
                    } else {
                        84
                    };
                } else if opc == OP_CAMILLE
                    && self.rt.inflict_elem == ELEM_FIRE
                    && self.rt.inflict_stacks < 2
                {
                    sc = 86;
                } else if opc == OP_ARDELIA
                    && self.rt.corrupt_until > self.rt.t
                    && !self.rt.has_active_buff(BUFF_ARDELIA_VULN)
                {
                    sc = 88;
                } else if opc == OP_LAEVAT
                    && self.rt.laevat_molten == 3
                    && self.rt.inflict_elem == ELEM_NONE
                    && self.rt.sp >= 255.0
                {
                    sc = 85;
                }
            }
            TeamContract::PulseConduct => {
                let zh_pot = self
                    .zhuang_slot
                    .map(|z| self.req.slots[z].potential)
                    .unwrap_or(0);
                if opc == OP_ZHUANG
                    && self.rt.conduct_until > self.rt.t
                    && (self.rt.zhuang_swords < 9
                        || self.rt.ult_energy[slot_idx] < self.rt.ult_max[slot_idx])
                {
                    let wait_p = self
                        .perlica_slot
                        .map(|ps| {
                            self.rt.zhuang_swords >= 6
                                && self.rt.zhuang_swords < 9
                                && self.rt.conduct_level == 1
                                && self.rt.combo_ready_at[ps] <= self.rt.t + 0.5
                        })
                        .unwrap_or(false);
                    sc = if wait_p { -1 } else { 96 };
                } else if opc == OP_ZHUANG
                    && zh_pot == 0
                    && self.rt.zhuang_swords == 0
                    && self.rt.conduct_until <= self.rt.t
                    && self.rt.inflict_elem == ELEM_NONE
                {
                    sc = 94;
                } else if opc == OP_ZHUANG
                    && self.rt.conduct_until <= self.rt.t
                    && self.rt.zhuang_swords >= 3
                    && self.rt.zhuang_swords < 9
                {
                    return None;
                } else if opc == OP_ARCLIGHT
                    && self.rt.conduct_until > self.rt.t
                    && self
                        .zhuang_slot
                        .map(|z| self.rt.zhuang_swords >= 9 && self.is_ult_ready(z))
                        .unwrap_or(true)
                {
                    sc = 92;
                } else if opc == OP_ARCLIGHT
                    && self.zhuang_slot.is_some()
                    && self.rt.conduct_until <= self.rt.t
                {
                    return None;
                } else if opc == OP_MINGHE && self.rt.minghe_enhanced_until > self.rt.t {
                    sc = if self.rt.inflict_elem == ELEM_PULSE {
                        95
                    } else {
                        91
                    };
                } else if opc == OP_AVYWENNA && self.rt.avywen_lances >= 3 {
                    sc = 89;
                } else if (opc == OP_PERLICA || (op.battle_tags_mask & TAG_PULSE_INFLICT) != 0)
                    && self.rt.conduct_until <= self.rt.t
                    && (self.rt.inflict_elem != ELEM_PULSE
                        || (self
                            .zhuang_slot
                            .map(|z| self.rt.combo_ready_at[z] > self.rt.t + 3.0)
                            .unwrap_or(true)
                            && self.rt.sp >= 160.0))
                {
                    sc = 90;
                } else if opc == OP_ZHUANG
                    && self.rt.zhuang_swords >= 9
                    && !self.is_ult_ready(slot_idx)
                    && self.rt.sp >= 160.0
                {
                    sc = 84;
                }
            }
            TeamContract::JueWisdCorrupt => {
                let js = self.jue_slot.unwrap_or(self.req.primary_carry_slot);
                let wears_donghuo = self.panels[js].suit_code == SUIT_FIRE_NATR01;
                let donghuo_active = !wears_donghuo || self.rt.buff_rem(620 + js as u16) > 1.8;
                let need_corrupt = self.rt.corrupt_until <= self.rt.t + 3.5 || !donghuo_active;
                let has_off_elem = self.rt.inflict_elem != ELEM_NONE
                    && self.rt.inflict_elem != ELEM_NATURAL
                    && self.rt.inflict_stacks > 0;
                let is_off_starter = opc != OP_JUE
                    && opc != OP_LIINO
                    && (opc == OP_JSSPSI
                        || opc == OP_TANGTANG
                        || (op.battle_tags_mask
                            & (TAG_PULSE_INFLICT | TAG_CRYST_INFLICT | TAG_FIRE_INFLICT))
                            != 0);
                let squad_has_off = (0..self.n).any(|k| {
                    let kop = &self.req.slots[k];
                    if kop.op_code == OP_JUE || kop.op_code == OP_LIINO {
                        return false;
                    }
                    if kop.op_code == OP_JSSPSI {
                        return self.rt.jsspsi_ink_until <= self.rt.t;
                    }
                    kop.op_code == OP_TANGTANG
                        || (kop.battle_tags_mask
                            & (TAG_PULSE_INFLICT | TAG_CRYST_INFLICT | TAG_FIRE_INFLICT))
                            != 0
                });

                if opc == OP_JUE
                    && self.rt.jue_prison_until > self.rt.t
                    && self.req.micro.jue_prison_pull_and_detonate
                {
                    sc = 99;
                } else if opc == OP_JUE && has_off_elem {
                    sc = 98;
                } else if has_off_elem && is_off_starter {
                    return None;
                } else if opc == OP_JSSPSI && self.rt.jsspsi_ink_until <= self.rt.t {
                    sc = 96;
                } else if opc == OP_TANGTANG
                    && self.rt.tang_vortex >= 1
                    && (need_corrupt
                        || self.rt.tang_vortex >= 2
                        || self.rt.inflict_elem == ELEM_NATURAL)
                {
                    sc = 95;
                } else if is_off_starter
                    && need_corrupt
                    && (self.rt.inflict_elem == ELEM_NONE || self.rt.inflict_elem == ELEM_NATURAL)
                {
                    sc = if self.rt.inflict_elem == ELEM_NONE {
                        94
                    } else {
                        93
                    };
                } else if opc == OP_GILBERTA
                    && self.panels[slot_idx].suit_code == SUIT_USP01
                    && !self.rt.disaster_suit_used[slot_idx]
                    && !has_off_elem
                {
                    sc = 91;
                } else if opc == OP_JUE
                    && self.rt.combo_ready_at[js] <= self.rt.t + 1.5
                    && (!need_corrupt || !squad_has_off || self.rt.sp >= 180.0)
                {
                    sc = 92;
                } else if opc == OP_JUE && (!need_corrupt || !squad_has_off || self.rt.sp >= 165.0)
                {
                    sc = 86;
                } else if self.rt.sp >= 230.0 && opc != OP_GILBERTA {
                    sc = 76;
                } else {
                    return None;
                }
            }
            TeamContract::PhysicalBreak => {
                if opc == OP_MINGHE && self.rt.minghe_enhanced_until > self.rt.t {
                    sc = if self.rt.inflict_elem == ELEM_PULSE {
                        96
                    } else {
                        93
                    };
                } else if opc == OP_MIFU && mifu_active == 3 {
                    sc = 99;
                } else if opc == OP_MIFU && mifu_active == 2 {
                    if self.rt.armor_break_stacks >= 3 {
                        sc = 97;
                    } else if self.rt.mifu_stage_until - self.rt.t <= 2.8
                        && self.rt.armor_break_stacks >= 1
                    {
                        sc = 85;
                    } else {
                        return None;
                    }
                } else if opc == OP_MIMINO && self.rt.mimino_unit_until <= self.rt.t {
                    sc = 91;
                } else if opc == OP_LIFENG
                    && (self.rt.armor_break_stacks == 0
                        || !self.rt.has_active_buff(BUFF_LIFENG_VULN))
                {
                    sc = 92;
                } else if (opc == OP_POGRANI
                    && self.rt.armor_break_stacks >= 3
                    && self.rt.fracture_until <= self.rt.t + 2.0)
                    || (opc == OP_ROSSI
                        && self.rt.armor_break_stacks >= 1
                        && self.rt.rossi_claw_until <= self.rt.t + 3.0)
                {
                    sc = 93;
                } else if (opc == OP_CHEN || opc == OP_MINGHE) && self.rt.armor_break_stacks < 3 {
                    sc = 86;
                } else if opc == OP_LIFENG && self.rt.armor_break_stacks < 3 {
                    sc = 84;
                } else if opc == OP_ENDMIN
                    && (self.rt.armor_break_stacks >= 3 || self.rt.minghe_yinlei_stacks >= 2)
                    && (!self.is_ult_ready(slot_idx) || !self.rt.endmin_crystal)
                {
                    sc = if self.rt.minghe_yinlei_stacks >= 2 {
                        95
                    } else {
                        88
                    };
                } else if opc == OP_POGRANI && self.rt.armor_break_stacks >= 2 {
                    sc = 82;
                } else if opc == OP_ROSSI {
                    sc = 83;
                }
            }
            _ => {}
        }

        if sc < 0 {
            if opc == OP_MINGHE && self.rt.minghe_enhanced_until > self.rt.t {
                sc = if self.rt.inflict_elem == ELEM_PULSE {
                    95
                } else {
                    91
                };
            } else if opc == OP_MIFU && mifu_active == 3 {
                sc = 99;
            } else if opc == OP_MIFU && mifu_active == 2 {
                if self.rt.armor_break_stacks >= 3 {
                    sc = 97;
                } else if self.rt.mifu_stage_until - self.rt.t <= 2.8
                    && self.rt.armor_break_stacks >= 1
                {
                    sc = 85;
                } else {
                    return None;
                }
            } else if opc == OP_ROSSI
                && self.rt.armor_break_stacks >= 1
                && self.rt.rossi_claw_until <= self.rt.t + 3.0
            {
                sc = 92;
            } else if opc == OP_SWEETPIE
                && self.rt.sweetpie_hot_nature + self.rt.sweetpie_weapons_field >= 3
            {
                sc = 95;
            } else if opc == OP_JUE
                && !self.is_jue_will
                && (self.rt.inflict_elem == ELEM_NONE || self.rt.jue_prison_until > self.rt.t)
            {
                sc = 91;
            } else if opc == OP_GILBERTA
                && (self.rt.inflict_elem == ELEM_NONE
                    || (self.contract == TeamContract::NaturalBurst
                        && self.rt.inflict_elem == ELEM_NATURAL
                        && self.rt.inflict_stacks < 2))
            {
                sc = 88;
            } else if opc == OP_TYPHOEA
                && (self.rt.inflict_elem == ELEM_NATURAL || self.rt.typhoea_arrows > 0)
            {
                sc = if self.rt.inflict_elem == ELEM_NATURAL {
                    90
                } else {
                    81
                };
            } else if opc == OP_BOUNDA
                && self.rt.bounda_bomb_until <= self.rt.t
                && self.contract == TeamContract::NaturalBurst
            {
                sc = 83;
            } else if opc == OP_JSSPSI && self.rt.jsspsi_ink_until <= self.rt.t {
                sc = 86;
            } else if opc == OP_ANTAL && !self.rt.has_active_buff(BUFF_ANTAL_VULN) {
                sc = 84;
            } else if opc == OP_JUE
                && self.is_jue_will
                && self.contract == TeamContract::NaturalBurst
                && self.rt.inflict_elem == ELEM_NONE
            {
                sc = 87;
            } else if slot_idx == self.req.primary_carry_slot {
                sc = 62;
            } else if op.role == ROLE_SUB_DPS {
                sc = 54;
            }
        }

        Some(sc)
    }

    fn pick_charge_battle_skill(&self) -> Option<usize> {
        let mifu_50 = self.mifu_slot.is_some()
            && self.rt.mifu_stage > 1
            && self.rt.mifu_stage_until > self.rt.t
            && self.rt.sp >= 50.0;
        if self.rt.sp < 100.0 && !mifu_50 {
            return None;
        }

        let mut chosen: Option<usize> = None;
        let mut best_sc: i32 = -1;
        for i in 0..self.n {
            if let Some(sc) = self.score_battle_candidate(i) {
                if sc > best_sc {
                    best_sc = sc;
                    chosen = Some(i);
                }
            }
        }

        if let Some(cb) = chosen {
            if best_sc >= 72 || (best_sc >= 50 && self.rt.sp >= 210.0) {
                return Some(cb);
            }
        }

        None
    }

    fn run_charge_or_wait(&mut self, driver: usize) -> AxisStepResult {
        if let Some(asap) =
            (0..self.n).find(|&i| self.req.slots[i].ult_rule == ULT_ASAP && self.is_ult_ready(i))
        {
            self.push_exec(asap, ACT_ULTIMATE_SKILL, PH_CHARGE, None);
            return AxisStepResult::Stepped;
        }

        if let Some(lns) = self.liino_slot {
            if self.rt.liino_singing_until <= self.rt.t
                && self.rt.liino_high_song_until <= self.rt.t
                && self.rt.sp >= 25.0
            {
                self.push_exec(lns, ACT_BATTLE_SKILL, PH_CHARGE, None);
                return AxisStepResult::Stepped;
            }
            if self.req.micro.liino_toggle_charge
                && self.rt.liino_toggle_cd_until <= self.rt.t
                && self.rt.sp >= 175.0
                && self.lastrite_slot.is_none()
            {
                self.push_exec(lns, ACT_LIINO_TOGGLE, PH_CHARGE, None);
                return AxisStepResult::Stepped;
            }
        }

        if let Some(cb) = self.pick_charge_battle_skill() {
            self.push_exec(cb, ACT_BATTLE_SKILL, PH_CHARGE, None);
            return AxisStepResult::Stepped;
        }

        if let Some(js) = self.jsspsi_slot {
            if self.req.micro.jsspsi_ink_soul_detonate
                && self.rt.jsspsi_soul_active
                && self.rt.jsspsi_ink_pool > 0.0
                && self.rt.t + 2.6 >= self.max_time_limit
            {
                self.push_exec(js, ACT_STANCE_CANCEL, PH_BURST, None);
                return AxisStepResult::Stepped;
            }
        }

        if self.contract == TeamContract::CrystStack
            && !self.burst_cycle_armed
            && self
                .lastrite_slot
                .map(|lrs| self.rt.combo_ready_at[lrs] <= self.rt.t)
                .unwrap_or(false)
            && self.tang_slot.is_some()
            && self.rt.inflict_elem == ELEM_CRYST
            && self.rt.inflict_stacks == 3
            && self.rt.lastrite_infusion_until <= self.rt.t
            && (80.0..100.0).contains(&self.rt.sp)
        {
            let w = ((100.0 - self.rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.05).max(0.4);
            self.push_exec(driver, ACT_WAIT_SP, PH_CHARGE, Some(w));
            return AxisStepResult::Stepped;
        }

        let prev_heavy_or_wait = self.step_len > 0 && {
            let pk = self.recent_steps[(self.step_len - 1).min(63)].kind;
            pk == ACT_ATTACK_CHAIN || pk == ACT_WAIT_SP
        };
        if self.contract != TeamContract::CrystStack && !prev_heavy_or_wait && self.rt.sp < 85.0 {
            self.push_exec(driver, ACT_ATTACK_CHAIN, PH_CHARGE, None);
            return AxisStepResult::Stepped;
        }

        let sp_def_w = if self.rt.sp < 100.0 {
            (100.0 - self.rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.08
        } else {
            0.0
        };
        let mut cd_w = 0.0;
        if self.rt.sp >= 100.0 {
            let mut min_cd = f64::INFINITY;
            for i in 0..self.n {
                let rem = self.rt.combo_ready_at[i] - self.rt.t;
                if rem > 0.15 && rem <= 9.5 && rem < min_cd {
                    min_cd = rem;
                }
            }
            if self.jsspsi_slot.is_some() && self.rt.jsspsi_ink_until > self.rt.t {
                let ir = self.rt.jsspsi_ink_until - self.rt.t;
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
        if self.rt.t + 0.6 < self.max_time_limit {
            let max_rem = (self.max_time_limit - self.rt.t).max(0.5);
            self.push_exec(driver, ACT_WAIT_SP, PH_CHARGE, Some(wait_dur.min(max_rem)));
            AxisStepResult::Stepped
        } else {
            AxisStepResult::Break
        }
    }

    fn run(mut self) -> SimSummary {
        while self.rt.t < self.max_time_limit && self.step_len < 80 {
            if self.single_cycle_auto && self.completed_bursts >= 1 && !self.burst_cycle_armed {
                break;
            }
            let driver = self.current_driver();

            if self.try_micro_priority(driver) {
                continue;
            }
            if self.try_ready_combo() {
                continue;
            }
            if self.try_transition_or_next_round(driver) {
                continue;
            }
            if self.try_pre_battle_weave(driver) {
                continue;
            }

            if self.burst_cycle_armed {
                match self.run_burst_axis(driver) {
                    AxisStepResult::Stepped => continue,
                    AxisStepResult::Break => break,
                    AxisStepResult::Fallthrough => {}
                }
            }

            if matches!(self.run_charge_or_wait(driver), AxisStepResult::Break) {
                break;
            }
        }

        let rem_ink = self.rt.settle_expired_ink(true) + self.rt.jsspsi_settled_true_dmg;
        if rem_ink > 0.0 && self.step_len > 0 {
            self.rt.total_damage += rem_ink;
            let last_ph = self.recent_steps[(self.step_len - 1).min(63)].phase;
            if last_ph == PH_SETUP || last_ph == PH_BURST {
                self.rt.burst_damage += rem_ink;
            }
        }

        let dur = self.rt.t.max(1.0);

        SimSummary {
            total_damage: self.rt.total_damage,
            burst_damage: self.rt.burst_damage,
            dps: self.rt.total_damage / dur,
            duration_seconds: dur,
            base_usp: self.rt.base_usp_in_charge,
            ult_max: self.rt.ult_max,
            ult_casts: self.rt.ult_casts,
            steps: self.steps,
        }
    }
}

pub(super) fn plan_and_simulate_standard(
    req: &CombatSolveRequest,
    panels: &[PanelSpec; 4],
    hot: bool,
    record_steps: bool,
) -> SimSummary {
    StandardPlanner::new(req, panels, hot, record_steps).run()
}
