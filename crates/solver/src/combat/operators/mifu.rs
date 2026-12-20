use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, ComboTriggerRule, CompileView, CompiledSkillLabels,
    ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    /// 1 = 断云 (100 SP, refunds 50), 2 = 追形 (50 SP Crush), 3 = 开天 (50 SP Finisher)
    pub stage: u8,
    pub stage_expires_ms: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            stage: 1,
            stage_expires_ms: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStage1,
    BattleStage2,
    BattleStage3,
    ComboPunch,
    UltStrike1,
    UltStrike2,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    s1_label: &'static str,
    s2_label: &'static str,
    s3_label: &'static str,
    ult_hit1_label: &'static str,
    ult_hit2_label: &'static str,
    attack_chain: AttackChainSpec,
    s1_mult: f64,
    s2_mult: f64,
    s3_mult: f64,
    s3_vuln_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    vuln_rate: f64,
    vuln_dur_ms: u64,
    p3_atk_up: f64,
    ult_cd_ms: u64,
    ult_hit1_mult: f64,
    ult_hit2_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Mifu;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let b3 = view.bb(SkillSlotKey::Battle, 2);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let crush_add = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("crushmultiadd_talent"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            s1_label: view.battle_sub("断云"),
            s2_label: view.battle_sub("追形"),
            s3_label: view.battle_sub("开天"),
            ult_hit1_label: view.ult_sub("冲刺"),
            ult_hit2_label: view.ult_sub("砸地"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            s1_mult: bb_val(&b1, "atk_scale", 1.5),
            s2_mult: bb_val(&b2, "display_atk_scale", 2.0)
                * if view.potential >= 5 { 1.1 } else { 1.0 },
            s3_mult: bb_val(&b3, "atk_scale", 6.0),
            s3_vuln_mult: 1.0 + crush_add,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 2.5),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            vuln_rate: bb_val(&cbb, "rate", 0.05) + bb_val(&cbb, "extra_effect", 0.0),
            vuln_dur_ms: ((bb_val(&cbb, "duration", 16.0) + bb_val(&cbb, "extra_time", 0.0))
                * 1000.0)
                .round() as u64,
            p3_atk_up: bb_val(
                &cbb,
                "potential_addattack_effect",
                if view.potential >= 3 { 0.06 } else { 0.0 },
            ),
            ult_cd_ms: view.ult_cd_ms(),
            ult_hit1_mult: bb_val(&ubb, "atk_scale", 2.03),
            ult_hit2_mult: bb_val(&ubb, "atk_scale2", 4.97),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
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
        let eff_stage = if state.stage > 1 && state.stage_expires_ms > view.combat_ms {
            state.stage
        } else {
            1
        };

        let mut s1 = LocalMoveSpec::battle(
            "battle",
            self.s1_label,
            100_000,
            260,
            720,
            Cue::BattleStage1,
            if eff_stage != 1 {
                Some("当前处于多段派生窗口，请先施放追形或开天")
            } else {
                view.sp_block_reason(100_000)
            },
        );
        s1.cue_hint = "返半格接追形";
        out.push(s1);

        let mut s2 = LocalMoveSpec::battle(
            "mifu_s2",
            self.s2_label,
            50_000,
            280,
            760,
            Cue::BattleStage2,
            if eff_stage != 2 {
                Some("需先施放断云或绝心进入追形二段")
            } else {
                view.sp_block_reason(50_000)
            },
        );
        s2.short_label = "追形";
        s2.icon_kind = "battle_sub1";
        s2.cue_hint = if view.target_break_stacks >= 3 {
            "消3破开天"
        } else {
            "半格猛击"
        };
        out.push(s2);

        let mut s3 = LocalMoveSpec::battle(
            "mifu_s3",
            self.s3_label,
            50_000,
            340,
            880,
            Cue::BattleStage3,
            if eff_stage != 3 {
                Some("需在目标3层破防下施放追形解锁三段开天")
            } else {
                view.sp_block_reason(50_000)
            },
        );
        s3.short_label = "开天";
        s3.icon_kind = "battle_sub2";
        s3.cue_hint = "半格开天斩";
        out.push(s3);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("拳出无悔尚在冷却中")
        } else if view.target_break_stacks < 3 {
            Some("目标破防不足3层，拳出无悔未解锁")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            false,
            260,
            720,
            Cue::ComboPunch,
            combo_block,
        );
        combo.cue_hint = "3层破防按";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            920,
            [(240, Cue::UltStrike1), (660, Cue::UltStrike2)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "破防进追形";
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
            Cue::BattleStage1 => {
                state.stage = 2;
                state.stage_expires_ms = view.combat_ms + 12_000;
                fx.emit(WorldEffect::RefundCastSp { sp_milli: 50_000 });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.s1_mult,
                    HitSkillKind::Battle,
                    self.s1_label,
                    10.0,
                )));
            }
            Cue::BattleStage2 => {
                let can_open_sky = view.target_break_stacks >= 3;
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.s2_mult,
                    HitSkillKind::Battle,
                    self.s2_label,
                    5.0,
                )));
                if can_open_sky {
                    state.stage = 3;
                    state.stage_expires_ms = view.combat_ms + 12_000;
                } else {
                    state.stage = 1;
                    state.stage_expires_ms = 0;
                }
            }
            Cue::BattleStage3 => {
                state.stage = 1;
                state.stage_expires_ms = 0;
                let has_vuln =
                    view.target_staggered || view.target_fracture || view.target_has_phys_vuln;
                let mult = self.s3_mult * if has_vuln { self.s3_vuln_mult } else { 1.0 };
                // Classified as Other/Crush damage per official Mifu talent!
                let hit = HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Other,
                    self.s3_label,
                    10.0,
                );
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboPunch => {
                state.stage = 2;
                state.stage_expires_ms = view.combat_ms + 12_000;
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "mifu_phys_vuln",
                    label: "弭弗物理脆弱",
                    kind: BuffKind::EnemyVuln,
                    elem_filter: ElemFilter::Exact(Elem::Physical),
                    value: self.vuln_rate,
                    dur_combat_ms: self.vuln_dur_ms,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: Some(false),
                }));
                if self.p3_atk_up > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "mifu_p3_atk",
                        label: "弭弗潜能攻刃",
                        kind: BuffKind::SelfAtk,
                        elem_filter: ElemFilter::All,
                        value: self.p3_atk_up,
                        dur_combat_ms: 20_000,
                        triggers_changxi: false,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltStrike1 => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.ult_hit1_mult,
                    HitSkillKind::Ultimate,
                    self.ult_hit1_label,
                    0.0,
                )));
            }
            Cue::UltStrike2 => {
                state.stage = 2;
                state.stage_expires_ms = view.combat_ms + 12_000;
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_hit2_mult,
                    HitSkillKind::Ultimate,
                    self.ult_hit2_label,
                    20.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.stage > 1 && state.stage_expires_ms > view.combat_ms {
            let rem = (state.stage_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: if state.stage == 3 { "开天" } else { "追形" }.to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "battle".to_string(),
                stacks: Some(state.stage),
                max_stacks: Some(3),
                remain_sec: Some(rem),
                total_sec: Some(12.0),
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
            rule: ComboTriggerRule::OnPhysBreakApplied { min_stacks: 3 },
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Battle,
            net_sp_gain_milli: 50_000,
        });
        out.push(TacticalContract::ConsumesPhysBreak {
            action: InstructionActionKind::Battle,
            form_id: "mifu_s2",
            min_stacks: 3,
            kind: PhysAnomalyKind::Crush,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Battle,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mifu_s2",
            policy_key: "mifu_battle_chain",
            ergonomics_cost: 6,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Battle,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mifu_s3",
            policy_key: "mifu_battle_chain",
            ergonomics_cost: 6,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Combo,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mifu_s2",
            policy_key: "mifu_combo_chain",
            ergonomics_cost: 12,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Combo,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mifu_s3",
            policy_key: "mifu_combo_chain",
            ergonomics_cost: 12,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Ultimate,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mifu_s2",
            policy_key: "mifu_ult_chain",
            ergonomics_cost: 12,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Ultimate,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mifu_s3",
            policy_key: "mifu_ult_chain",
            ergonomics_cost: 12,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Physical,
                first_hit_combat_ms: 240,
                last_hit_combat_ms: 660,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 3,
                prefers_damage_pool: false,
                priority: 960,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "mifu_battle_chain".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 清波三艺完整衔接追形与开天", Self::OP.zh_name()),
            detail: "施放断云返还 0.5 格技力后自动衔接追形（猛击）与开天（3层破防终结）。".to_string(),
        });
        out.push(DerivedPolicyMeta {
            key: "mifu_combo_chain".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 拳出无悔后直连追形与开天", Self::OP.zh_name()),
            detail: "连携技拳出无悔挂物理脆弱并直入二段窗口后，衔接追形猛击与开天终结。".to_string(),
        });
        out.push(DerivedPolicyMeta {
            key: "mifu_ult_chain".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 绝心大招后衔接追形与开天", Self::OP.zh_name()),
            detail: "终结技绝心施加破防并开启二段窗口后，在爆发期内衔接追形与开天。".to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "mifu_s2",
            label: "追形",
        });
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "mifu_s3",
            label: "开天",
        });
    }
}
