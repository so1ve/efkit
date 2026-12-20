use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, BuffKind, BuffRequest, CombatFact,
    ComboTriggerRule, CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter,
    EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub swords: u8,
    pub first_paid_battle_done: bool,
    pub ult_expires_ms: u64,
    pub free_battle_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSwords(bool),
    ComboConvert,
    UltEnterForm,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_free_label: &'static str,
    battle_ult_label: &'static str,
    battle_hit_label: &'static str,
    base_chain: AttackChainSpec,
    ult_chain: AttackChainSpec,
    per_hit_mult: f64,
    ult_per_hit_mult: f64,
    conduct_bonus: f64,
    ult_conduct_bonus: f64,
    final_rate: f64,
    usp_per_sword: f64,
    amp_base: f64,
    amp_per_sword: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    ult_combo_mult: f64,
    combo_base_usp: f64,
    usp_per_pulse: f64,
    ult_cd_ms: u64,
    ult_dur_ms: u64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ZhuangFangyi;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let b_ult = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let c_ult = view.bb(SkillSlotKey::Combo, 1);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let mut u_stages = [AttackStageSpec {
            duration_combat_ms: 700,
            hit_offset_combat_ms: 420,
            elem: Elem::Pulse,
            mult: 2.0,
            poise: 0.0,
            sp_gain_milli: 0,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
        }; 6];
        let durs = [680u32, 740, 830];
        for i in 1..=3 {
            let sub = view.bb(SkillSlotKey::Ultimate, i);
            let is_last = i == 3;
            u_stages[i - 1] = AttackStageSpec {
                duration_combat_ms: durs[i - 1],
                hit_offset_combat_ms: (durs[i - 1] * 60) / 100,
                elem: Elem::Pulse,
                mult: bb_val(&sub, "display_atk_scale", bb_val(&sub, "atk_scale", 2.0)),
                poise: if is_last {
                    bb_val(&sub, "poise", 18.0)
                } else {
                    0.0
                },
                sp_gain_milli: if is_last {
                    (bb_val(&sub, "atb", 20.0) * 1000.0).round() as i64
                } else {
                    0
                },
                is_final_strike: is_last,
                extra_dmg_bonus: 0.0,
                hit_segments: 1,
            };
        }

        let amp_base = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("base_rate"))
            .copied()
            .unwrap_or(0.09);
        let amp_per_sword = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("enhance_rate"))
            .copied()
            .unwrap_or(0.01);

        Self {
            skills: view.skill_labels(),
            battle_free_label: view.battle_sub("免费"),
            battle_ult_label: view.battle_sub("天理合真"),
            battle_hit_label: view.battle_sub("青霆剑"),
            base_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Pulse,
            ),
            ult_chain: AttackChainSpec {
                stages: u_stages,
                stage_count: 3,
                is_enhanced_form: true,
            },
            per_hit_mult: bb_val(&bbb, "atk_scale", 0.45),
            ult_per_hit_mult: bb_val(&b_ult, "atk_scale", 0.81),
            conduct_bonus: bb_val(&bbb, "atk_up_per_conduct", 0.09),
            ult_conduct_bonus: bb_val(&b_ult, "atk_up_per_conduct", 0.18),
            final_rate: bb_val(&bbb, "final_rate", 6.0),
            usp_per_sword: bb_val(&bbb, "usp_extra", 6.0),
            amp_base,
            amp_per_sword,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.6),
            ult_combo_mult: bb_val(&c_ult, "atk_scale", 5.4),
            combo_base_usp: bb_val(&cbb, "usp", 10.0),
            usp_per_pulse: bb_val(&cbb, "usp_extra", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dur_ms: (bb_val(&ubb, "duration", 25.0) * 1000.0).round() as u64,
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn attack_chain_spec(&self, state: &Self::State, view: WorldView<'_>) -> AttackChainSpec {
        if state.ult_expires_ms > view.combat_ms {
            self.ult_chain
        } else {
            self.base_chain
        }
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let in_ult = state.ult_expires_ms > view.combat_ms;
        let is_free = in_ult && state.free_battle_ready;
        let cost = if is_free { 0 } else { 100_000 };
        let mut battle = LocalMoveSpec::battle(
            if is_free { "battle_free" } else { "battle" },
            if is_free {
                self.battle_free_label
            } else if in_ult {
                self.battle_ult_label
            } else {
                self.skills.battle
            },
            cost,
            320,
            920,
            Cue::BattleSwords(is_free),
            view.sp_block_reason(cost),
        );
        if in_ult {
            battle.icon_kind = "battle_sub1";
        }
        battle.cue_hint = if is_free {
            "免费铸3剑"
        } else if view.target_conduct_level > 0 {
            "消导电铸剑"
        } else {
            "唤剑落雷"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("一息万变尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需目标带电磁附着时打出重击触发一息万变")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            720,
            Cue::ComboConvert,
            combo_block,
        );
        combo.cue_hint = "挂电重击按";
        out.push(combo);

        let ult_block = if in_ult {
            Some("天理合真状态持续中")
        } else {
            view.ult_block_reason()
        };
        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1450,
            550,
            [(180, Cue::UltEnterForm)],
            ult_block,
        );
        ult.can_off_field = false;
        ult.cue_hint = "开天理接管";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleSwords(was_free) => {
                let in_ult = state.ult_expires_ms > view.combat_ms;
                if was_free {
                    state.free_battle_ready = false;
                }
                let c_lv = view.target_conduct_level;
                let had_conduct = c_lv > 0;
                let is_first_paid = !state.first_paid_battle_done && !was_free;
                if !was_free {
                    state.first_paid_battle_done = true;
                }
                let p1_extra = u8::from(is_first_paid && self.potential >= 1);
                let base_gen = if was_free {
                    3
                } else if had_conduct {
                    (c_lv + 1).min(3)
                } else if state.swords < 3 {
                    1
                } else {
                    0
                };
                // Paid battle consumes Conduct; free first battle during Ultimate preserves Conduct!
                if had_conduct && !was_free {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        burning: false,
                        conduct: true,
                        frozen: false,
                        corrupt: false,
                        from_battle: true,
                    });
                }
                state.swords = (state.swords + base_gen + p1_extra).min(9);

                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "zhuang_self_pulse_amp",
                    label: "天地造化电磁增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Pulse),
                    value: self.amp_base + self.amp_per_sword * (state.swords as f64),
                    dur_combat_ms: 5_000,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));

                let per_base = if in_ult {
                    self.ult_per_hit_mult
                } else {
                    self.per_hit_mult
                };
                let c_bonus = if in_ult {
                    self.ult_conduct_bonus
                } else {
                    self.conduct_bonus
                };
                let c_mult = if had_conduct {
                    1.0 + c_bonus * (c_lv.max(1) as f64)
                } else {
                    1.0
                };
                let per_hit = per_base * c_mult;
                let swords = state.swords.max(1);
                let mult = per_hit * (swords.saturating_sub(1) as f64) + per_hit * self.final_rate;

                if !in_ult {
                    let usp = ((swords as f64) * self.usp_per_sword).min(54.0);
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                } else {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Pulse,
                        from_battle: true,
                    });
                }

                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    mult,
                    HitSkillKind::Battle,
                    self.battle_hit_label,
                    15.0,
                );
                hit.hit_segments = swords.min(6);
                hit.is_anchor_payoff = in_ult;
                if in_ult && self.potential >= 5 {
                    hit.ignore_res = 15.0;
                }
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboConvert => {
                let in_ult = state.ult_expires_ms > view.combat_ms;
                let mut usp = self.combo_base_usp;
                if view.target_inflict_elem == Some(Elem::Pulse) && view.target_inflict_stacks > 0 {
                    usp += (view.target_inflict_stacks as f64) * self.usp_per_pulse;
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                    });
                }
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    dur_ms: 10_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                });
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    if in_ult {
                        self.ult_combo_mult
                    } else {
                        self.combo_mult
                    },
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                );
                if in_ult && self.potential >= 5 {
                    hit.ignore_res = 15.0;
                }
                fx.emit(WorldEffect::DealHit(hit));
                if !in_ult {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Combo,
                    });
                }
            }
            Cue::UltEnterForm => {
                let until = view.combat_ms + self.ult_dur_ms;
                state.ult_expires_ms = until;
                state.free_battle_ready = true;
                fx.emit(WorldEffect::SetForcedController {
                    until_combat_ms: until,
                });
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
                // Official 4x combo CD recovery rate integrated across the 25s form!
                fx.emit(WorldEffect::SetSelfComboCdRate {
                    rate_x100: 400,
                    until_combat_ms: until,
                });
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::FinalStrikeImpact { controller_slot, .. } = *fact {
            let in_ult = state.ult_expires_ms > view.combat_ms;
            if in_ult && controller_slot == view.my_slot {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: false,
                });
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "雷体终结一击挂电触发一息万变",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Pulse),
                });
            } else if view.target_inflict_elem == Some(Elem::Pulse) && view.target_inflict_stacks > 0
            {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "电磁附着下重击触发一息万变",
                    dur_combat_ms: 4000,
                    consumed_stacks: view.target_inflict_stacks,
                    elem: Some(Elem::Pulse),
                });
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.swords > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Pulse,
                label: "青霆剑".to_string(),
                value_text: format!("{}/9", state.swords),
                icon_slot: "battle".to_string(),
                stacks: Some(state.swords),
                max_stacks: Some(9),
                remain_sec: None,
                total_sec: None,
            });
        }
        if state.ult_expires_ms > view.combat_ms {
            let rem = (state.ult_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Pulse,
                label: "天理合真".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "ult".to_string(),
                stacks: None,
                max_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnFinalStrike {
                final_strikes_needed: 1,
                requires_battle_arm: false,
            },
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Pulse,
                first_hit_combat_ms: 350,
                last_hit_combat_ms: self.ult_dur_ms as u32,
                is_takeover_window_ms: Some(self.ult_dur_ms),
                requires_inflict_consume: None,
                requires_anomaly_on_target: Some(ArtsAnomalyKind::Conduct),
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: 1000,
            });
        }
    }
}
