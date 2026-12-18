use super::*;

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
                        step_dmg += self.apply_arts_infliction(ts, t_op, t_panel, req, ELEM_CRYST);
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
                slot_idx, op, panel, req, ELEM_CRYST, fin_m, 3, false, 0.0, 0.0, false,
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
            if is_yv_quick && op.level >= 60 {
                0.5
            } else {
                0.0
            },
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
                let pm = lr_op.skills.battle_mult + if lr_op.potential >= 1 { 0.2 } else { 0.0 };
                step_dmg += self.compute_damage(
                    lrs, lr_op, lr_panel, req, ELEM_CRYST, pm, 1, false, 0.0, 0.0, false,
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

        if panel.suit_code == SUIT_USP01 && !self.disaster_suit_used[slot_idx] && raw_cost >= 50.0 {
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
                        id: 810,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_CRYST,
                        value: sk.jue_vuln_base,
                        expires_at: self.t + 8.0,
                    });
                    self.upsert_buff(TimedBuff {
                        id: 811,
                        kind: BK_ENEMY_VULN,
                        owner: 255,
                        elem: ELEM_NATURAL,
                        value: sk.jue_vuln_base,
                        expires_at: self.t + 8.0,
                    });
                    if panel.wpn_code == WPN_SUZHEN && panel.wpn_vals[1] > 0.0 {
                        self.upsert_buff(TimedBuff {
                            id: 160 + slot_idx as u16,
                            kind: BK_SELF_ATK,
                            owner: slot_idx as u8,
                            elem: ELEM_ALL,
                            value: panel.wpn_vals[1],
                            expires_at: self.t + 20.0,
                        });
                    }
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
                    recover_sp += [0.0, 15.0, 25.0, 35.0, 45.0][l]
                        + if op.potential >= 1 { 10.0 } else { 0.0 };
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
                    step_dmg += self
                        .trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, consumed_p);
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
                        let eff_c = (panel.crit_rate + self.find_buff_val(835 + slot_idx as u16))
                            .clamp(0.0, 1.0);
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
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 4, 10.0, 1.0, 0);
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
                mult = sk.jsspsi_combo_base_mult + sk.jsspsi_combo_per_layer_mult * (eff_l as f64);
                if sk.jsspsi_p2_base_atk > 0.0 {
                    self.upsert_buff(TimedBuff {
                        id: 815 + slot_idx as u16,
                        kind: BK_SELF_ATK,
                        owner: slot_idx as u8,
                        elem: ELEM_ALL,
                        value: sk.jsspsi_p2_base_atk + sk.jsspsi_p2_per_layer_atk * (eff_l as f64),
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
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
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
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 3, 7.0, 1.0, 0);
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
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0);
            }
            OP_TANGTANG => {
                self.tang_vortex = (self.tang_vortex + 1).min(2);
            }
            OP_YVONNE => {
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 2, 6.0, 1.0, 0);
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
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, true);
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
                    step_dmg += self.apply_phys_anomaly(slot_idx, op, panel, req, panels, 0, false);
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
                    let amp_rate = if op.potential >= 5 { 0.40 } else { 0.24 };
                    self.upsert_buff(TimedBuff {
                        id: 850 + slot_idx as u16,
                        kind: BK_TEAM_AMP,
                        owner: slot_idx as u8,
                        elem: ELEM_SPELL,
                        value: amp_rate,
                        expires_at: self.t + 15.0,
                    });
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
                    step_dmg += self.apply_arts_infliction(slot_idx, op, panel, req, ELEM_NATURAL);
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
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0);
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
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 1, 10.0, 1.0, 0);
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
                    let eff_c = (panel.crit_rate + self.find_buff_val(835 + slot_idx as u16))
                        .clamp(0.0, 1.0);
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
                step_dmg += self.trigger_forced_anomaly(slot_idx, op, panel, req, 0, 5.0, 1.0, 0);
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
    pub(in super::super) fn exec_step(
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
