use crate::combat::api::{Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, CompileView,
    CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, MoveBlock, OperatorId, OperatorKit, ScopedEffectEmitter,
    StartView, TeamStaticView, TargetScope, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub revelation: u8,
    pub arrows: u8,
    pub ult_rain_charges: u8,
    pub airborne_gen: u16,
    pub airborne_shots_left: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleTakeoff,
    AirborneShot { air_gen: u16, shot_idx: u8 },
    ComboConvertArrows,
    UltArrowStorm,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_takeoff_label: &'static str,
    aerial_shot_label: &'static str,
    battle_fifth_label: &'static str,
    ult_rain_label: &'static str,
    attack_chain: AttackChainSpec,
    enter_revelation: u8,
    takeoff_mult: f64,
    shot14_mult: f64,
    shot5_mult: f64,
    shot5_atb: f64,
    base_usp: f64,
    per_stack_usp: f64,
    burst_rate: f64,
    arrow_enhance: f64,
    float_atk_up: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_main_mult: f64,
    ult_rain_per_shot_mult: f64,
    arrows_given: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Typhoeus;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let f1 = view.bb(SkillSlotKey::Battle, 3);
        let f5 = view.bb(SkillSlotKey::Battle, 7);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let enter_rev = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("energy_enterfight"))
            .copied()
            .unwrap_or(1.0)
            .round() as u8;
        let arrow_enh = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk_scale_enhence"))
            .copied()
            .unwrap_or(1.2);
        let p5_ult_mult = bb_val(
            &ubb,
            "potential_damge_up",
            if view.potential >= 5 { 1.2 } else { 1.0 },
        );

        Self {
            skills: view.skill_labels(),
            battle_takeoff_label: view.battle_sub("腾跃"),
            aerial_shot_label: view.battle_sub("空射"),
            battle_fifth_label: view.battle_sub("终矢"),
            ult_rain_label: view.ult_sub("箭雨"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Natural,
            ),
            enter_revelation: enter_rev.min(8),
            takeoff_mult: bb_val(&bbb, "atk_scale", 0.5),
            shot14_mult: bb_val(&f1, "atk_scale_base", 0.65),
            shot5_mult: bb_val(&f5, "atk_scale_base", 1.0),
            shot5_atb: bb_val(&f5, "atb", 23.0),
            base_usp: bb_val(&f5, "usp_recover", 12.0),
            per_stack_usp: bb_val(&f1, "usp_recover", 12.0),
            burst_rate: bb_val(&f1, "enchence_burst_damage_rate", 1.3)
                * bb_val(
                    &f1,
                    "potential_damage_rate",
                    if view.potential >= 5 { 1.1 } else { 1.0 },
                ),
            arrow_enhance: arrow_enh,
            float_atk_up: bb_val(&bbb, "atk_up", if view.potential >= 1 { 0.18 } else { 0.0 }),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.0)
                + bb_val(&cbb, "atk_scale_persistent", 1.0) * 3.0,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_main_mult: (bb_val(&ubb, "atk_scale_main", 3.0)
                + bb_val(&ubb, "atk_scale_center", 2.0))
                * p5_ult_mult,
            ult_rain_per_shot_mult: bb_val(&ubb, "atk_scale_center", 2.0) * 1.1 * p5_ult_mult,
            arrows_given: (bb_val(&ubb, "arrow_num_given", 2.0).round() as u8).max(1),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, start: StartView) -> Self::State {
        State {
            revelation: if start.hot_start {
                8
            } else {
                self.enter_revelation
            },
            arrows: if start.hot_start { 2 } else { 0 },
            ult_rain_charges: 0,
            airborne_gen: 0,
            airborne_shots_left: 0,
        }
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            200,
            900,
            Cue::BattleTakeoff,
            view.sp_block(100_000),
        );
        battle.cue_hint = if state.arrows >= 2 || state.ult_rain_charges > 0 {
            "持矢五连射"
        } else {
            "五连消自然"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "野棘丛生尚在冷却中",
            })
        } else if state.revelation < 8 {
            Some(MoveBlock::Prerequisite {
                hint: "启示未满8层，野棘丛生未就绪",
            })
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            false,
            260,
            740,
            Cue::ComboConvertArrows,
            combo_block,
        );
        combo.cue_hint = "充能转猎矢";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            840,
            [(300, Cue::UltArrowStorm)],
            view.ult_block(),
        );
        ult.cue_hint = "装填强化箭";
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
            Cue::BattleTakeoff => {
                let next_gen = state.airborne_gen.wrapping_add(1).max(1);
                state.airborne_gen = next_gen;
                state.airborne_shots_left = 5;
                if self.float_atk_up > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "typhoeus_float_atk",
                        "浮空攻刃",
                        BuffKind::SelfAtk,
                        ElemFilter::All,
                        self.float_atk_up,
                        4_000,
                    )));
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.takeoff_mult,
                    HitSkillKind::Battle,
                    self.battle_takeoff_label,
                    0.0,
                )));
                fx.schedule_cue(
                    380,
                    Cue::AirborneShot {
                        air_gen: next_gen,
                        shot_idx: 1,
                    },
                );
            }
            Cue::AirborneShot { air_gen, shot_idx } => {
                if air_gen != state.airborne_gen || state.airborne_shots_left == 0 {
                    return;
                }
                state.airborne_shots_left -= 1;

                // Per catalog: only when acting as main controller does the 5th aerial shot
                // count as a Final Strike + free Enhanced Shot without spending an arrow.
                let is_fifth = shot_idx == 5;
                let free_fifth = is_fifth && view.is_controlled();
                let has_arrow = if free_fifth {
                    true
                } else if state.arrows > 0 {
                    state.arrows -= 1;
                    true
                } else {
                    false
                };
                let consumed_one_nat = view.target_inflict_elem == Some(Elem::Natural)
                    && view.target_inflict_stacks > 0;
                if consumed_one_nat {
                    state.revelation = (state.revelation + 1).min(8);
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.per_stack_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                    fx.emit(WorldEffect::ConsumeArtsInflictionStacks {
                        filter: Some(Elem::Natural),
                        max_stacks: 1,
                        emit_consume_fact: true,
                    });
                }
                let base_shot = if free_fifth {
                    self.shot5_mult
                } else {
                    self.shot14_mult
                };
                let shot_mult = base_shot * if has_arrow { self.arrow_enhance } else { 1.0 };
                let mut shot_hit = HitOrder::new(
                    Elem::Natural,
                    shot_mult,
                    HitSkillKind::Attack,
                    if free_fifth {
                        self.battle_fifth_label
                    } else {
                        self.aerial_shot_label
                    },
                    if free_fifth { 17.0 } else { 0.0 },
                );
                shot_hit.is_anchor_payoff = has_arrow;
                fx.emit(WorldEffect::DealHit(shot_hit));

                if state.ult_rain_charges > 0 {
                    let is_fifth_rain = state.ult_rain_charges == 1;
                    state.ult_rain_charges -= 1;
                    let rain_mult =
                        self.ult_rain_per_shot_mult * if is_fifth_rain { 1.5 } else { 1.0 };
                    let mut rain_hit = HitOrder::new(
                        Elem::Natural,
                        rain_mult,
                        HitSkillKind::Ultimate,
                        self.ult_rain_label,
                        0.0,
                    );
                    rain_hit.is_anchor_payoff = true;
                    fx.emit(WorldEffect::DealHit(rain_hit));
                }

                if has_arrow {
                    let rate = (if consumed_one_nat {
                        self.burst_rate
                    } else {
                        1.0
                    }) * self.arrow_enhance;
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::NaturalBurst,
                        dur_ms: 10_000,
                        enh_rate: rate,
                        extra_levels: 0,
                        from_battle: true,
                        scope: TargetScope::Single,
                    });
                }
                if free_fifth {
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.shot5_atb * 1000.0).round() as i64,
                    });
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.base_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                }
                if state.airborne_shots_left > 0 && shot_idx < 5 {
                    let delay = if shot_idx == 4 { 400 } else { 380 };
                    fx.schedule_cue(
                        delay,
                        Cue::AirborneShot {
                            air_gen,
                            shot_idx: shot_idx + 1,
                        },
                    );
                }
            }
            Cue::ComboConvertArrows => {
                let gain = (state.revelation / 2).max(1);
                state.arrows = (state.arrows + gain).min(4);
                state.revelation = 0;
                // Per catalog: 野棘丛生 resets aerial normal attack count while airborne.
                if state.airborne_shots_left > 0 {
                    let next_gen = state.airborne_gen.wrapping_add(1).max(1);
                    state.airborne_gen = next_gen;
                    state.airborne_shots_left = 5;
                    if self.float_atk_up > 0.0 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                            "typhoeus_float_atk",
                            "浮空攻刃",
                            BuffKind::SelfAtk,
                            ElemFilter::All,
                            self.float_atk_up,
                            4_000,
                        )));
                    }
                    fx.schedule_cue(
                        380,
                        Cue::AirborneShot {
                            air_gen: next_gen,
                            shot_idx: 1,
                        },
                    );
                }
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                );
                hit.hit_segments = 4;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltArrowStorm => {
                state.arrows = (state.arrows + self.arrows_given).min(4);
                state.ult_rain_charges = 5;
                // Per catalog: 冰山呼告 enters airborne state and resets aerial normal attack count to 5.
                let next_gen = state.airborne_gen.wrapping_add(1).max(1);
                state.airborne_gen = next_gen;
                state.airborne_shots_left = 5;
                if self.float_atk_up > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "typhoeus_float_atk",
                        "浮空攻刃",
                        BuffKind::SelfAtk,
                        ElemFilter::All,
                        self.float_atk_up,
                        8_000,
                    )));
                }
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_main_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.schedule_cue(
                    380,
                    Cue::AirborneShot {
                        air_gen: next_gen,
                        shot_idx: 1,
                    },
                );
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        _fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::SpellBurstTriggered {
            elem: Elem::Natural,
            ..
        }
        | CombatFact::ArtsAnomalyApplied {
            kind: ArtsAnomalyKind::NaturalBurst,
            ..
        } = *fact
        {
            state.revelation = (state.revelation + 1).min(8);
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        out.push(HudBadgeSpec {
            slot: view.my_slot,
            operator_name: Self::OP.zh_name().to_string(),
            element: Elem::Natural,
            label: "猎矢".to_string(),
            value_text: format!("{}矢/{}启", state.arrows, state.revelation),
            icon_slot: "battle".to_string(),
            stacks: Some(state.arrows),
            max_stacks: Some(4),
            remain_sec: None,
            total_sec: None,
        });
    }
}
