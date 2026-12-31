use crate::api::{
    BuffTarget, ComboTriggerKind, Elem, ElemFilter, HudBadgeSpec, ResolvedRole,
};
use crate::catalog::{SkillSlotKey, bb_val};
use crate::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, BuffStat, CombatFact, CompileView,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, StateTags,
    TargetScope, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

const TIMER_AIRBORNE: u8 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub revelation: u8,
    pub arrows: u8,
    pub ult_rain_charges: u8,
    pub airborne_shots_left: u8,
    shield_ready_ms: u64,
    last_burst_rev_ms: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            revelation: 0,
            arrows: 0,
            ult_rain_charges: 0,
            airborne_shots_left: 0,
            shield_ready_ms: 0,
            last_burst_rev_ms: u64::MAX,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleTakeoff,
    AirborneShot(u8),
    ComboConvertArrows,
    UltArrowStorm,
    FieldTick(u8),
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    enter_revelation: u8,
    takeoff_mult: f64,
    shot14_mult: f64,
    shot5_mult: f64,
    shot5_atb: f64,
    fifth_poise: f64,
    burst_bonus: f64,
    rain_last: f64,
    field_tick: f64,
    field_duration: u64,
    field_count: u8,
    field_bonus: f64,
    shield: f64,
    shield_cd: u64,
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

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let f1 = view.bb(SkillSlotKey::Battle, 3);
        let f5 = view.bb(SkillSlotKey::Battle, 7);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let enter_rev = view.talent_val(0, "energy_enterfight", 1.0).round() as u8;
        let arrow_enh = view.talent_val(0, "atk_scale_enhence", 1.2);
        let p5_ult_mult = bb_val(
            &ubb,
            "potential_damge_up",
            if view.potential >= 5 { 1.2 } else { 1.0 },
        );

        Self {
            attack_chain: view.standard_attack_chain(Elem::Natural),
            enter_revelation: enter_rev.min(8),
            takeoff_mult: bb_val(&bbb, "atk_scale", 0.5),
            shot14_mult: bb_val(&f1, "atk_scale_base", 0.65),
            shot5_mult: bb_val(&f5, "atk_scale_base", 1.0),
            shot5_atb: bb_val(&f5, "atb", 23.0),
            fifth_poise: f5["poise"],
            burst_bonus: bb_val(&f1, "potential_damage_rate", 1.0),
            rain_last: ubb["atk_scale_center"] * p5_ult_mult,
            field_tick: cbb["atk_scale_persistent"],
            field_duration: (cbb["persistent_time"] * 1000.0) as u64,
            field_count: cbb["count"] as u8,
            field_bonus: cbb["persistent_naturalburst_increase"],
            shield: view.talent_val(1, "damage_resist", 0.0),
            shield_cd: ((view.talent_val(1, "sheild_cd", 0.0)
                - if view.potential >= 1 { 3.0 } else { 0.0 })
                * 1000.0) as u64,
            per_stack_usp: bb_val(&f1, "usp_recover", 12.0),
            burst_rate: f1["enchence_burst_damage_rate"],
            arrow_enhance: arrow_enh,
            float_atk_up: bb_val(&bbb, "atk_up", if view.potential >= 1 { 0.18 } else { 0.0 }),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: cbb["atk_scale"],
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_main_mult: ubb["atk_scale_main"] * p5_ult_mult,
            ult_rain_per_shot_mult: ubb["atk_scale_outer"] * p5_ult_mult,
            arrows_given: (bb_val(&ubb, "arrow_num_given", 2.0).round() as u8).max(1),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> ResolvedRole {
        ResolvedRole::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::RevelationEightStacks
    }

    fn attack_chain_spec(&self, state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        let mut chain = self.attack_chain;
        if state.airborne_shots_left > 0 {
            chain.stage_count = 0;
        }
        chain
    }

    fn state_tags(&self, state: &Self::State, _now_ms: u64) -> StateTags {
        if state.airborne_shots_left > 0 {
            StateTags::LOCK_PLUNGE | StateTags::LOCK_GROUND_MOVE | StateTags::AERIAL_VOLLEY
        } else {
            StateTags::empty()
        }
    }

    fn stance_block_key(&self, state: &Self::State, now_ms: u64) -> Option<&'static str> {
        self.state_tags(state, now_ms)
            .contains(StateTags::AERIAL_VOLLEY)
            .then_some("typhoeus_aerial")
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
            airborne_shots_left: 0,
            shield_ready_ms: 0,
            last_burst_rev_ms: u64::MAX,
        }
    }

    fn initial_combo_opportunity(
        &self,
        state: &Self::State,
        _start: StartView,
    ) -> Option<(ComboTriggerKind, u64, u8, Option<Elem>)> {
        (state.revelation >= 8).then_some((
            ComboTriggerKind::RevelationEightStacks,
            20_000,
            8,
            Some(Elem::Natural),
        ))
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        state.revelation.hash(hasher);
        state.arrows.hash(hasher);
        state.ult_rain_charges.hash(hasher);
        state.airborne_shots_left.hash(hasher);
        hash_remain_bucket(state.shield_ready_ms, now_ms, hasher);
        (state.last_burst_rev_ms == now_ms).hash(hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveEntry::battle(
            100_000,
            200,
            560,
            Cue::BattleTakeoff,
            view.sp_block(100_000),
        );

        battle.mv.tags.insert(StateTags::AERIAL_VOLLEY);
        out.push(battle);

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if state.revelation < 8 {
            Some(MoveBlock::NeedsPriorState {
                key: "typhoeus_revelation_8",
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::RevelationEightStacks,
            })
        } else {
            None
        };
        let mut combo = MoveEntry::combo(
            self.combo_cd_ms,
            260,
            740,
            Cue::ComboConvertArrows,
            combo_block,
        );
        if state.airborne_shots_left > 0 {
            combo.mv.tags.insert(StateTags::AERIAL_VOLLEY);
        }
        out.push(combo);

        let mut ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            660,
            [(300, Cue::UltArrowStorm)],
            view.ult_block(),
        );
        ult.mv.tags.insert(StateTags::AERIAL_VOLLEY);
        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let armed_hint = state.arrows >= 2 || state.ult_rain_charges > 0;
        match form {
            FormId::BATTLE => MovePresentation {
                opens_aerial_volley: Some(("typhoeus_aerial", 5, 1920)),
                ..MovePresentation::battle(if armed_hint {
                    "armed_five_shot"
                } else {
                    "five_shot_consume_natural"
                })
            },
            FormId::COMBO => MovePresentation {
                opens_aerial_volley: (state.airborne_shots_left > 0).then_some((
                    "typhoeus_aerial",
                    5,
                    1920,
                )),
                ..MovePresentation::combo("convert_to_arrows")
            },
            FormId::ULTIMATE => MovePresentation {
                opens_aerial_volley: Some(("typhoeus_aerial", 5, 1920)),
                ..MovePresentation::ultimate("load_enhanced_arrows")
            },
            _ => unreachable!("unknown move form"),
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
            Cue::BattleTakeoff => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.takeoff_mult,
                    HitSkillKind::Battle,
                    "typhoeus_battle_takeoff",
                    0.0,
                )));
                self.takeoff(state, view, fx);
            }
            Cue::AirborneShot(n) => {
                state.airborne_shots_left -= 1;
                let heavy = n == 5 && view.is_controlled();
                let spend = !heavy && state.arrows > 0;
                if spend {
                    state.arrows -= 1;
                }
                let consumed = view.target_inflict_elem == Some(Elem::Natural);
                if consumed
                    || view
                        .secondaries()
                        .iter()
                        .any(|a| a.inflict_elem == Some(Elem::Natural))
                {
                    let prev_rev = state.revelation;
                    state.revelation = (state.revelation + 1).min(8);
                    if prev_rev < 8 && state.revelation == 8 {
                        fx.emit(WorldEffect::OpenComboOpportunity {
                            trigger: ComboTriggerKind::RevelationEightStacks,
                            dur_combat_ms: 20_000,
                            consumed_stacks: 8,
                            elem: Some(Elem::Natural),
                        });
                    }
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.per_stack_usp * 1000.0) as i64,
                        source: EnergySourceTag::Battle,
                    });
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        scope: TargetScope::UpTo(2),
                        filter: Some(Elem::Natural),
                        max_stacks: 1,
                        emit_consume_fact: true,
                    });
                }
                let enhance = if spend { self.arrow_enhance } else { 1.0 };
                let mut shot = HitOrder::new(
                    Elem::Natural,
                    if heavy {
                        self.shot5_mult
                    } else {
                        self.shot14_mult * enhance
                    },
                    HitSkillKind::Attack,
                    if heavy {
                        "typhoeus_battle_fifth"
                    } else {
                        "typhoeus_battle_aerial"
                    },
                    if heavy { self.fifth_poise } else { 0.0 },
                );
                shot.is_final_strike = heavy;
                shot.is_anchor_payoff = heavy || spend;
                shot.basic_stage_meta = Some(crate::operators::BasicStageMeta {
                    stage_index: n,
                    total_stages: 5,
                    duration_ms: if n == 5 { 400 } else { 380 },
                    source: crate::operators::BasicStageSource::AerialVolley,
                });
                fx.emit(WorldEffect::DealHit(shot));
                if state.ult_rain_charges > 0 {
                    state.ult_rain_charges -= 1;
                    let last = state.ult_rain_charges == 0;
                    let mut rain = HitOrder::new(
                        Elem::Natural,
                        if last {
                            self.rain_last
                        } else {
                            self.ult_rain_per_shot_mult
                        },
                        HitSkillKind::Ultimate,
                        "typhoeus_ult_rain",
                        0.0,
                    );
                    rain.is_anchor_payoff = true;
                    rain.finishes_ultimate = last;
                    fx.emit(WorldEffect::DealHit(rain));
                }
                if heavy || spend {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::NaturalBurst,
                        duration: None,
                        enh_rate: self.burst_bonus
                            * enhance
                            * if consumed { self.burst_rate } else { 1.0 },
                        level: 1,
                        from_battle: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
                if heavy {
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.shot5_atb * 1000.0) as i64,
                    });
                }
                if n == 5 {
                    fx.emit(WorldEffect::RemoveBuff {
                        key: "typhoeus_float_atk",
                    });
                    fx.emit(WorldEffect::RemoveBuff {
                        key: "typhoeus_guard",
                    });
                } else {
                    fx.schedule_named_cue(
                        TIMER_AIRBORNE,
                        if n == 4 { 400 } else { 380 },
                        Cue::AirborneShot(n + 1),
                    );
                }
            }
            Cue::ComboConvertArrows => {
                state.arrows = (state.arrows + state.revelation / 2).min(4);
                state.revelation = 0;
                fx.emit(WorldEffect::CloseComboOpportunity);
                if state.airborne_shots_left > 0 {
                    self.takeoff(state, view, fx);
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: self.field_duration,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "typhoeus_field",
                    BuffTarget::Enemy,
                    BuffStat::BurstTaken,
                    ElemFilter::Exact(Elem::Natural),
                    self.field_bonus,
                    self.field_duration,
                )));
                fx.schedule_cue(
                    self.field_duration / u64::from(self.field_count),
                    Cue::FieldTick(1),
                );
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0) as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::FieldTick(n) => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.field_tick,
                    HitSkillKind::Combo,
                    "typhoeus_field",
                    0.0,
                )));
                if n < self.field_count {
                    fx.schedule_cue(
                        self.field_duration / u64::from(self.field_count),
                        Cue::FieldTick(n + 1),
                    );
                }
            }
            Cue::UltArrowStorm => {
                state.arrows = (state.arrows + self.arrows_given).min(4);
                state.ult_rain_charges = 5;
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_main_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
                self.takeoff(state, view, fx);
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
            CombatFact::SpellBurstTriggered {
                elem: Elem::Natural,
            } if state.last_burst_rev_ms != view.combat_ms => {
                state.last_burst_rev_ms = view.combat_ms;
                let prev_rev = state.revelation;
                state.revelation = (state.revelation + 1).min(8);
                if prev_rev < 8 && state.revelation == 8 {
                    fx.emit(WorldEffect::OpenComboOpportunity {
                        trigger: ComboTriggerKind::RevelationEightStacks,
                        dur_combat_ms: 20_000,
                        consumed_stacks: 8,
                        elem: Some(Elem::Natural),
                    });
                }
            }
            CombatFact::ControllerAttacked { damaged: true, .. }
                if view.is_controlled()
                    && state.airborne_shots_left > 0
                    && self.shield > 0.0
                    && view.combat_ms >= state.shield_ready_ms =>
            {
                state.shield_ready_ms = view.combat_ms + self.shield_cd;
                fx.emit(WorldEffect::RemoveBuff {
                    key: "typhoeus_guard",
                });
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        out.push(HudBadgeSpec {
            slot: view.my_slot,
            badge_key: "typhoeus_arrows".to_string(),
            stacks: Some(state.arrows),
            max_stacks: Some(4),
            secondary_stacks: Some(state.revelation),
            remain_sec: None,
            value: None,
        });
    }
}

impl Kit {
    fn takeoff(
        &self,
        state: &mut State,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        state.airborne_shots_left = 5;
        self.air_buffs(state, view, fx);
        fx.schedule_named_cue(TIMER_AIRBORNE, 380, Cue::AirborneShot(1));
    }
    fn air_buffs(&self, state: &State, view: WorldView<'_>, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let duration = 4 * 380 + 400 + 1;
        if self.float_atk_up > 0.0 {
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk(
                "typhoeus_float_atk",
                self.float_atk_up,
                duration,
            )));
        }
        if self.shield > 0.0 && view.combat_ms >= state.shield_ready_ms {
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                "typhoeus_guard",
                BuffTarget::SelfOnly,
                BuffStat::DmgReduction,
                ElemFilter::All,
                self.shield,
                duration,
            )));
        }
    }
}
