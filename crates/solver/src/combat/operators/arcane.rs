use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub prison_expires_ms: u64,
    pub array_expires_ms: u64,
    pub cluster_hits: u8,
    pub p2_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStrike,
    BattleDetonatePrison,
    ComboOpenPrison,
    ComboNaturalExpire(u64),
    UltP1OpenArray,
    UltP2Slash,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_detonate_label: &'static str,
    combo_pull_label: &'static str,
    combo_expire_label: &'static str,
    ult_p2_label: &'static str,
    ult_cluster_label: &'static str,
    attack_chain: AttackChainSpec,
    is_wisd_stance: bool,
    wisd_battle_mult: f64,
    will_battle_mult: f64,
    combo_cd_ms: u64,
    touch_mult: f64,
    boom_mult: f64,
    prison_det_mult: f64,
    wisd_sp_return: f64,
    prison_dur_ms: u64,
    vuln_base: f64,
    vuln_per_will: f64,
    vuln_will_cap: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_p1_mult: f64,
    cluster_mult: f64,
    array_dur_ms: u64,
    p2_wisd_mult: f64,
    p2_will_mult: f64,
    p2_poise: f64,
    wisd_ult_amp: f64,
    corrupt_add_ms: u64,
    corrupt_rate_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Arcane;
    type State = State;
    type Cue = Cue;

    fn stance_label(wisd: i32, will: i32) -> Option<&'static str> {
        Some(if wisd >= will {
            "阵诀 智"
        } else {
            "阵诀 意"
        })
    }

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let is_wisd = view.wisd >= view.will;
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let ubb2 = view.bb(SkillSlotKey::Ultimate, 1);

        let mut combo_cd_ms = view.combo_base_cd_ms();
        if is_wisd {
            combo_cd_ms = combo_cd_ms.saturating_sub(6000).max(6000);
        }

        let dur_sec = if is_wisd {
            bb_val(&cbb, "duration", 4.0)
        } else {
            bb_val(&cbb, "duration_will", 6.0)
        };
        let t2 = view.op.talent_bb(1, view.elite);
        let corrupt_add_sec = t2
            .and_then(|t| t.get("duration_add"))
            .copied()
            .unwrap_or(0.0);
        let corrupt_rate = t2
            .and_then(|t| t.get("corrupt_rate"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            battle_detonate_label: view.battle_sub("引爆囹圄"),
            combo_pull_label: view.combo_sub("牵引"),
            combo_expire_label: view.combo_sub("坍缩"),
            ult_p2_label: crate::combat::catalog::intern_label("破晦诀明"),
            ult_cluster_label: view.ult_sub("集束打击"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Natural,
            ),
            is_wisd_stance: is_wisd,
            wisd_battle_mult: bb_val(&bbb, "atk_scale_wisd", 5.0),
            will_battle_mult: bb_val(&bbb, "atk_scale_will", 3.0),
            combo_cd_ms,
            touch_mult: bb_val(&cbb, "atk_scale_touch", 0.8),
            boom_mult: bb_val(&cbb, "atk_scale_boom", 1.2),
            prison_det_mult: bb_val(&cbb, "atk_scale_boom", 1.2)
                + bb_val(&cbb, "display_atk_scale_laser_wisd", 5.0),
            wisd_sp_return: bb_val(&cbb, "atb_return_wisd", 30.0),
            prison_dur_ms: (dur_sec * 1000.0).round() as u64,
            vuln_base: bb_val(&cbb, "rate_pre", 0.04),
            vuln_per_will: bb_val(&cbb, "spell_vul_per_will", 0.00013),
            vuln_will_cap: bb_val(&cbb, "max_spell_vul_will", 0.08),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_p1_mult: bb_val(&ubb, "atk_scale", 1.8),
            cluster_mult: bb_val(
                &ubb,
                "display_atk_scale_laser",
                bb_val(&ubb, "atk_scale_laser", 0.45) * 8.0,
            ),
            array_dur_ms: (bb_val(&ubb, "duration", 20.0) * 1000.0).round() as u64,
            p2_wisd_mult: bb_val(&ubb2, "atk_scale", 14.4),
            p2_will_mult: bb_val(&ubb2, "atk_scale_will", 3.6),
            p2_poise: bb_val(&ubb2, "poise", 10.0),
            wisd_ult_amp: if view.potential >= 5 { 0.40 } else { 0.24 },
            corrupt_add_ms: (corrupt_add_sec.max(0.0) * 1000.0).round() as u64,
            corrupt_rate_mult: 1.0 + corrupt_rate.max(0.0),
            potential: view.potential,
        }
    }

    fn default_role_class(&self, view: TeamStaticView<'_>) -> DefaultRoleClass {
        if view.wisd >= view.will {
            DefaultRoleClass::PrimaryCore
        } else {
            DefaultRoleClass::PureSupport
        }
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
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
        let prison_open = self.is_wisd_stance && state.prison_expires_ms > view.combat_ms;
        if prison_open {
            let mut det = LocalMoveSpec::battle(
                "arcane_detonate",
                self.battle_detonate_label,
                100_000,
                280,
                880,
                Cue::BattleDetonatePrison,
                view.sp_block_reason(100_000),
            );
            det.short_label = "引爆";
            det.cue_hint = "引爆囹圄返技";
            det.derived_policy_key = Some("arcane_prison_detonate");
            det.ergonomics_cost = 12;
            out.push(det);
        } else {
            let mut battle = LocalMoveSpec::battle(
                "battle",
                self.skills.battle,
                100_000,
                300,
                880,
                Cue::BattleStrike,
                view.sp_block_reason(100_000),
            );
            battle.cue_hint = "满1格挂自然";
            out.push(battle);

            let det_block = if !self.is_wisd_stance {
                Some("需切换至阵诀 智姿态方可由战技引爆囹圄")
            } else {
                Some("需先施放应龙四式并在存续期内施放摧玉网格引爆")
            };
            let mut det = LocalMoveSpec::battle(
                "arcane_detonate",
                self.battle_detonate_label,
                100_000,
                280,
                880,
                Cue::BattleDetonatePrison,
                det_block,
            );
            det.short_label = "引爆";
            det.cue_hint = "引爆囹圄返技";
            det.derived_policy_key = Some("arcane_prison_detonate");
            det.ergonomics_cost = 12;
            out.push(det);
        }

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("应龙四式尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            if self.is_wisd_stance {
                Some("需自然附着或2层以上法术附着触发应龙四式")
            } else {
                Some("需施加法术附着触发应龙四式")
            }
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            280,
            780,
            Cue::ComboOpenPrison,
            combo_block,
        );
        combo.cue_hint = if self.is_wisd_stance {
            "立囹圄待爆"
        } else {
            "复制挂脆弱"
        };
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            780,
            [(240, Cue::UltP1OpenArray)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "开破晦阵";
        out.push(ult);

        let p2_block = if state.p2_expires_ms <= view.combat_ms {
            if state.array_expires_ms > view.combat_ms {
                Some("需破晦阵内完成2次主控重击方可解锁破晦诀明")
            } else {
                Some("未开启破晦阵，破晦诀明未解锁")
            }
        } else {
            None
        };
        let mut p2 = LocalMoveSpec::ultimate(
            "ult_p2",
            self.ult_p2_label,
            0,
            950,
            680,
            [(220, Cue::UltP2Slash)],
            p2_block,
        );
        p2.action = InstructionActionKind::UltimateP2;
        p2.icon_kind = "ult_sub";
        p2.spends_ult_energy = false;
        p2.starts_ult_cd_ms = None;
        p2.cue_hint = "2重击后按";
        out.push(p2);

        if view.is_controlled() {
            let mut plunge = LocalMoveSpec::battle(
                "plunge",
                "下落攻击",
                0,
                360,
                820,
                Cue::BattleStrike,
                None,
            );
            plunge.action = InstructionActionKind::Plunge;
            plunge.icon_kind = "plunge";
            plunge.cue_hint = "水阵内跳劈";
            plunge.can_off_field = false;
            plunge.cues.clear();
            out.push(plunge);
        }
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleStrike => {
                let mult = if self.is_wisd_stance {
                    self.wisd_battle_mult
                } else {
                    self.will_battle_mult
                };
                self.emit_natural_infliction_with_corrupt_talent(view, true, fx);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::BattleDetonatePrison => {
                let mut mult = self.wisd_battle_mult;
                if state.prison_expires_ms > view.combat_ms {
                    state.prison_expires_ms = 0;
                    mult += self.prison_det_mult;
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.wisd_sp_return * 1000.0).round() as i64,
                    });
                    self.emit_prison_vuln(view, fx);
                }
                self.emit_natural_infliction_with_corrupt_talent(view, true, fx);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Battle,
                    self.battle_detonate_label,
                    10.0,
                )));
            }
            Cue::ComboOpenPrison => {
                let exp = view.combat_ms + self.prison_dur_ms;
                state.prison_expires_ms = exp;
                self.emit_prison_vuln(view, fx);
                if !self.is_wisd_stance {
                    let copy_elem = view
                        .target_inflict_elem
                        .or(view.target_last_arts_elem)
                        .unwrap_or(Elem::Natural);
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: copy_elem,
                        from_battle: false,
                    });
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Natural,
                        self.touch_mult + self.boom_mult,
                        HitSkillKind::Combo,
                        self.combo_pull_label,
                        10.0,
                    )));
                } else {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Natural,
                        self.touch_mult,
                        HitSkillKind::Combo,
                        self.skills.combo,
                        5.0,
                    )));
                    fx.schedule_cue(self.prison_dur_ms, Cue::ComboNaturalExpire(exp));
                }
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboNaturalExpire(expected_exp) => {
                if self.is_wisd_stance && state.prison_expires_ms == expected_exp {
                    state.prison_expires_ms = 0;
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Natural,
                        self.boom_mult,
                        HitSkillKind::Combo,
                        self.combo_expire_label,
                        5.0,
                    )));
                }
            }
            Cue::UltP1OpenArray => {
                state.array_expires_ms = view.combat_ms + self.array_dur_ms;
                state.cluster_hits = 0;
                state.p2_expires_ms = 0;
                if self.is_wisd_stance {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "arcane_wisd_ult_amp",
                        label: "破晦法术增幅",
                        kind: BuffKind::TeamAmp,
                        elem_filter: ElemFilter::AllSpell,
                        value: self.wisd_ult_amp,
                        dur_combat_ms: 15_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                } else {
                    self.emit_will_ult_vuln(view, fx);
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.ult_p1_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    10.0,
                )));
            }
            Cue::UltP2Slash => {
                state.p2_expires_ms = 0;
                state.array_expires_ms = 0;
                if !self.is_wisd_stance {
                    self.emit_will_ult_vuln(view, fx);
                    if self.potential >= 5 {
                        fx.emit(WorldEffect::ScaleSelfComboCdRemaining { keep_ratio: 0.7 });
                    }
                }
                let mult = if self.is_wisd_stance {
                    self.p2_wisd_mult
                } else {
                    self.p2_will_mult
                };
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Ultimate,
                    self.ult_p2_label,
                    self.p2_poise,
                );
                hit.is_anchor_payoff = self.is_wisd_stance;
                fx.emit(WorldEffect::DealHit(hit));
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
        match *fact {
            CombatFact::ArtsInflictionApplied {
                elem, new_stacks, ..
            } => {
                let triggers = if self.is_wisd_stance {
                    elem == Elem::Natural || new_stacks >= 2
                } else {
                    true
                };
                if triggers {
                    fx.emit(WorldEffect::OpenComboOpportunity {
                        reason: "法术附着触发应龙四式",
                        dur_combat_ms: 4000,
                        consumed_stacks: new_stacks,
                        elem: Some(elem),
                    });
                }
            }
            CombatFact::FinalStrikeImpact { .. } => {
                if state.array_expires_ms > view.combat_ms && state.cluster_hits < 2 {
                    state.cluster_hits += 1;
                    if state.cluster_hits >= 2 {
                        state.p2_expires_ms = view.combat_ms + 15_000;
                    }
                    if !self.is_wisd_stance {
                        self.emit_will_ult_vuln(view, fx);
                    }
                    let mut hit = HitOrder::new(
                        Elem::Natural,
                        self.cluster_mult,
                        HitSkillKind::Ultimate,
                        self.ult_cluster_label,
                        0.0,
                    );
                    hit.hit_segments = 4;
                    fx.emit(WorldEffect::DealHit(hit));
                }
            }
            _ => {}
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.p2_expires_ms > view.combat_ms {
            let rem = (state.p2_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Natural,
                label: "诀明".to_string(),
                value_text: "可放".to_string(),
                icon_slot: "ult".to_string(),
                stacks: Some(2),
                max_stacks: Some(2),
                remain_sec: Some(rem),
                total_sec: Some(15.0),
            });
        } else if state.array_expires_ms > view.combat_ms {
            let rem = (state.array_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Natural,
                label: "破晦阵".to_string(),
                value_text: format!("{}/2", state.cluster_hits),
                icon_slot: "ult".to_string(),
                stacks: Some(state.cluster_hits),
                max_stacks: Some(2),
                remain_sec: Some(rem),
                total_sec: Some(self.array_dur_ms as f64 / 1000.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        if !self.is_wisd_stance {
            let copy_elem = if view.slot0_elem.is_spell() {
                view.slot0_elem
            } else {
                Elem::Cryst
            };
            out.push(TacticalContract::ComboTrigger {
                rule: ComboTriggerRule::OnArtsInflictionApplied {
                    elem_filter: ElemFilter::AllSpell,
                    min_stacks: 1,
                },
            });
            out.push(TacticalContract::ProducesInfliction {
                action: InstructionActionKind::Combo,
                elem: copy_elem,
                needs_final_strike_followup: false,
                copies_existing_arts: true,
            });
            out.push(TacticalContract::ProvidesTimedBuff {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem_filter: ElemFilter::AllSpell,
                dur_combat_ms: 10_000,
                is_damage_pool: false,
                value_weight: if matches!(view.slot0_elem, Elem::Cryst | Elem::Natural) {
                    180
                } else {
                    110
                },
            });
        } else {
            out.push(TacticalContract::ComboTrigger {
                rule: ComboTriggerRule::OnArtsInflictionApplied {
                    elem_filter: ElemFilter::Exact(Elem::Natural),
                    min_stacks: 1,
                },
            });
            out.push(TacticalContract::ProducesInfliction {
                action: InstructionActionKind::Battle,
                elem: Elem::Natural,
                needs_final_strike_followup: false,
                copies_existing_arts: false,
            });
            out.push(TacticalContract::DerivedFollowUp {
                trigger_action: InstructionActionKind::Combo,
                follow_action: InstructionActionKind::Battle,
                follow_form_id: "arcane_detonate",
                policy_key: "arcane_prison_detonate",
                ergonomics_cost: 12,
            });
            if role != ResolvedRole::PureSupport {
                out.push(TacticalContract::TwoStageUltimate {
                    final_strikes_needed: 2,
                    p2_elem: Elem::Natural,
                    is_primary_nuke: true,
                });
                out.push(TacticalContract::PayoffAnchor {
                    action: InstructionActionKind::UltimateP2,
                    form_id: "ult_p2",
                    elem: Elem::Natural,
                    first_hit_combat_ms: 220,
                    last_hit_combat_ms: 220,
                    is_takeover_window_ms: None,
                    requires_inflict_consume: None,
                    requires_anomaly_on_target: Some(
                        crate::combat::operators::ArtsAnomalyKind::Corrupt,
                    ),
                    requires_break_stacks: 0,
                    prefers_damage_pool: false,
                    priority: 950,
                });
            }
        }
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        if self.is_wisd_stance {
            out.push(DerivedPolicyMeta {
                key: "arcane_prison_detonate".to_string(),
                operator_id: Self::OP.as_char_id().to_string(),
                operator_name: Self::OP.zh_name().to_string(),
                title: format!("{} 阵诀 智战技提前引爆囹圄", Self::OP.zh_name()),
                detail: "应龙四式 4s 囹圄存续期内施放摧玉网格提前引爆并返还 0.3 格技力。".to_string(),
            });
        }
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::UltimateP2,
            form_id: "ult_p2",
            label: "二段",
        });
        if self.is_wisd_stance {
            out.push(PaletteExtraMove {
                action: InstructionActionKind::Battle,
                form_id: "arcane_detonate",
                label: "引爆",
            });
        }
    }
}

impl Kit {
    fn emit_natural_infliction_with_corrupt_talent(
        &self,
        view: WorldView<'_>,
        from_battle: bool,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let triggers_cross_corrupt = self.corrupt_add_ms > 0
            && view.target_inflict_stacks > 0
            && view
                .target_inflict_elem
                .is_some_and(|e| e.is_spell() && e != Elem::Natural);
        if triggers_cross_corrupt {
            fx.emit(WorldEffect::ConsumeArtsInfliction {
                filter: None,
                emit_consume_fact: true,
            });
            fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                kind: ArtsAnomalyKind::Corrupt,
                dur_ms: 12_000 + self.corrupt_add_ms,
                enh_rate: self.corrupt_rate_mult,
                extra_levels: 0,
                from_battle,
            });
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "法术附着触发应龙四式",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Natural),
            });
        } else {
            fx.emit(WorldEffect::ApplyArtsInfliction {
                elem: Elem::Natural,
                from_battle,
            });
        }
    }

    fn emit_prison_vuln(&self, view: WorldView<'_>, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let vul = if !self.is_wisd_stance {
            self.vuln_base
                + ((view.runtime_will as f64) * self.vuln_per_will).min(self.vuln_will_cap)
        } else {
            self.vuln_base
        };
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "arcane_prison_cryst_vuln",
            label: "囹圄寒冷脆弱",
            kind: BuffKind::EnemyVuln,
            elem_filter: ElemFilter::Exact(Elem::Cryst),
            value: vul,
            dur_combat_ms: 8_000,
            triggers_changxi: true,
            triggers_spell_vuln_wpn: true,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "arcane_prison_nat_vuln",
            label: "囹圄自然脆弱",
            kind: BuffKind::EnemyVuln,
            elem_filter: ElemFilter::Exact(Elem::Natural),
            value: vul,
            dur_combat_ms: 8_000,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
    }

    fn emit_will_ult_vuln(&self, view: WorldView<'_>, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let vul = ((view.runtime_will as f64) * 0.0002).min(0.128)
            + if self.potential >= 5 { 0.07 } else { 0.0 };
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "arcane_ult_cryst_vuln",
            label: "破晦寒冷脆弱",
            kind: BuffKind::EnemyVuln,
            elem_filter: ElemFilter::Exact(Elem::Cryst),
            value: vul,
            dur_combat_ms: 10_000,
            triggers_changxi: true,
            triggers_spell_vuln_wpn: true,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "arcane_ult_nat_vuln",
            label: "破晦自然脆弱",
            kind: BuffKind::EnemyVuln,
            elem_filter: ElemFilter::Exact(Elem::Natural),
            value: vul,
            dur_combat_ms: 10_000,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
    }
}
