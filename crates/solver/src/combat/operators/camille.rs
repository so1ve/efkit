use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub hunt_expires_ms: u64,
    pub blood_stacks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleBatMark,
    BattleFreeHunt,
    ComboSiphon,
    UltCrimsonJudgment,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    hunt_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    fire_vuln: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_mark_bonus_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    hunt_mult: f64,
    hunt_atb: f64,
    hunt_usp: f64,
    hunt_poise: f64,
    blood_self_per_stack: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_atb: f64,
    hunt_dur_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Camille;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let c1 = view.bb(SkillSlotKey::Combo, 0);
        let c2 = view.bb(SkillSlotKey::Combo, 1);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let p3 = if view.potential >= 3 { 1.3 } else { 1.0 };
        let blood_base = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("atk_up"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            hunt_label: crate::combat::catalog::intern_label("追猎"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Fire,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 2.0),
            fire_vuln: bb_val(&bbb, "vulnerable_scale", 0.07),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&c1, "display_atk_scale", 3.0) * p3,
            combo_mark_bonus_mult: bb_val(&bbb, "bat_atk_scale", 1.0) * p3,
            combo_atb: bb_val(&c1, "atb", 20.0),
            combo_usp: bb_val(&c1, "usp", 10.0),
            hunt_mult: bb_val(&c2, "display_atk_scale_2", 5.0) * p3,
            hunt_atb: bb_val(&c2, "atb", 20.0) + bb_val(&c2, "atb_ex", 20.0),
            hunt_usp: bb_val(&c2, "usp", 10.0),
            hunt_poise: bb_val(&c2, "display_poise_ex", 20.0),
            blood_self_per_stack: if view.potential >= 5 {
                0.10
            } else {
                blood_base
            },
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "display_atk_scale", 6.0),
            ult_atb: bb_val(&ubb, "atb", 40.0),
            hunt_dur_ms: (bb_val(&ubb, "duration", 15.0) * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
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
        let hunt_live = state.hunt_expires_ms > view.combat_ms;
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            280,
            800,
            Cue::BattleBatMark,
            if hunt_live {
                Some("当前处于追猎免费派生窗口，请先施放追猎")
            } else {
                view.sp_block_reason(100_000)
            },
        );
        battle.cue_hint = "挂火+脆弱";
        out.push(battle);

        let mut hunt = LocalMoveSpec::battle(
            "camille_hunt",
            self.hunt_label,
            0,
            260,
            700,
            Cue::BattleFreeHunt,
            if hunt_live {
                None
            } else {
                Some("需先施放猩红坠雨解锁追猎")
            },
        );
        hunt.icon_kind = "combo_icon";
        hunt.cue_hint = "0耗追猎回技";
        hunt.short_label = "追猎";
        hunt.derived_policy_key = Some("camille_hunt");
        hunt.ergonomics_cost = 12;
        out.push(hunt);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("锥心之棘尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需消耗灼热附着触发锥心之棘")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            700,
            Cue::ComboSiphon,
            combo_block,
        );
        combo.cue_hint = "吸火后回技";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            840,
            [(300, Cue::UltCrimsonJudgment)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂火开追猎";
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
            Cue::BattleBatMark => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Fire,
                    from_battle: true,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "camille_fire_vuln",
                    label: "绯蝠灼热脆弱",
                    kind: BuffKind::EnemyVuln,
                    elem_filter: ElemFilter::Exact(Elem::Fire),
                    value: self.fire_vuln,
                    dur_combat_ms: 45_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: true,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::BattleFreeHunt => {
                state.hunt_expires_ms = 0;
                self.stack_blood(state, fx);
                // Free post-ultimate battle replacement is classified as Combo!
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.hunt_mult,
                    HitSkillKind::Combo,
                    self.hunt_label,
                    self.hunt_poise,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.hunt_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.hunt_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboSiphon => {
                let has_mark = (view.has_buff_key)("camille_fire_vuln");
                let mut mult = self.combo_mult;
                if has_mark {
                    mult += self.combo_mark_bonus_mult;
                    self.stack_blood(state, fx);
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltCrimsonJudgment => {
                state.hunt_expires_ms = view.combat_ms + self.hunt_dur_ms;
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Fire,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.ult_atb * 1000.0).round() as i64,
                });
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if matches!(
            fact,
            CombatFact::ArtsInflictionConsumed {
                elem: Elem::Fire,
                ..
            }
        ) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "消耗灼热附着触发锥心之棘",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Fire),
            });
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.hunt_expires_ms > view.combat_ms {
            let rem = (state.hunt_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Fire,
                label: "追猎".to_string(),
                value_text: "0耗可放".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: Some(rem),
                total_sec: Some(self.hunt_dur_ms as f64 / 1000.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionConsumed {
                elem_filter: ElemFilter::Exact(Elem::Fire),
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Fire,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Combo,
            net_sp_gain_milli: (self.combo_atb * 1000.0).round() as i64,
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Ultimate,
            elem: Elem::Fire,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Ultimate,
            net_sp_gain_milli: ((self.ult_atb + self.hunt_atb) * 1000.0).round() as i64,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Ultimate,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "camille_hunt",
            policy_key: "camille_hunt",
            ergonomics_cost: 12,
        });
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "camille_hunt".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 大招后衔接0技力追猎", Self::OP.zh_name()),
            detail: "施放猩红坠雨后在 15s 窗口内施放免费派生追猎，恢复 0.4 格技力并叠血涌层数。".to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "camille_hunt",
            label: "追猎",
        });
    }
}

impl Kit {
    fn stack_blood(&self, state: &mut State, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        state.blood_stacks = (state.blood_stacks + 2).min(5);
        if self.blood_self_per_stack > 0.0 {
            let self_v = self.blood_self_per_stack * (state.blood_stacks as f64);
            fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                key: "camille_self_fire",
                label: "血涌自身火伤",
                kind: BuffKind::SelfDmg,
                elem_filter: ElemFilter::Exact(Elem::Fire),
                value: self_v,
                dur_combat_ms: 40_000,
                triggers_changxi: false,
                triggers_spell_vuln_wpn: false,
                triggers_phys_vuln_wpn_from_battle: None,
            }));
            fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                key: "camille_team_fire",
                label: "血涌全队火伤",
                kind: BuffKind::TeamDmg,
                elem_filter: ElemFilter::Exact(Elem::Fire),
                value: self_v * 0.25,
                dur_combat_ms: 40_000,
                triggers_changxi: false,
                triggers_spell_vuln_wpn: false,
                triggers_phys_vuln_wpn_from_battle: None,
            }));
        }
    }
}
