use crate::api::{
    BuffTarget, ComboTriggerKind, Elem, ElemFilter, HudBadgeSpec, ResolvedRole,
};
use crate::catalog::{SkillSlotKey, bb_val};
use crate::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, BuffRequest, BuffStat, CombatFact,
    CompileView, EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile,
    LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId, OperatorKit,
    ScenarioRequirements, ScopedEffectEmitter, StanceMetadata, StartView, StateTags, TargetScope,
    TeamStaticView, TimedWindow, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub instant_heavy_armed: bool,
    pub shooter: TimedWindow,
    pub shooter_stacks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleBomb,
    ComboDeviceTick(u8),
    ComboDeviceBoom,
    UltEnterShooter,
    ShooterFinisher,
}

#[derive(Clone)]
pub struct Kit {
    base_chain: AttackChainSpec,
    instant_heavy_chain: AttackChainSpec,
    shooter_volley_chain: AttackChainSpec,
    battle_no_consume_mult: f64,
    battle_consume_base_mult: f64,
    battle_per_layer_mult: f64,
    usp_base: f64,
    usp_per_layer: f64,
    sp_return: f64,
    combo_cd_ms: u64,
    combo_tick_mult: f64,
    combo_boom_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_dur_ms: u64,
    ult_attack: f64,
    stack_limit: u8,
    rate_per_shot: f64,
    full_crit: f64,
    instant_unlocked: bool,
    tick_count: u8,
    tick_interval: u64,
    device_ms: u64,
    ult_finisher_mult: f64,
    ult_frozen_bonus_mult: f64,
    ult_p5_crit_dmg: f64,
    cold_crit_dmg: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Yvonne;
    type State = State;
    type Cue = Cue;

    fn hit_modifiers(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        _hit: &HitOrder,
    ) -> super::HitModifiers {
        if self.cold_crit_dmg <= 0.0 {
            return super::HitModifiers::default();
        }
        let extra_crit_dmg = if view.target_frozen {
            2.0 * self.cold_crit_dmg
        } else if view.target_inflict_elem == Some(Elem::Cryst) {
            self.cold_crit_dmg
        } else {
            0.0
        };
        super::HitModifiers {
            extra_crit_dmg,
            ..super::HitModifiers::default()
        }
    }

    fn compile(view: CompileView) -> Self {
        let base_chain = view.standard_attack_chain(Elem::Cryst);
        let shot = view.bb(SkillSlotKey::Ultimate, 1);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let instant_dmg_up = view.talent_val(0, "dmg_up", 0.0);
        let mut heavy = base_chain.stages[usize::from(base_chain.stage_count - 1)];
        heavy.extra_dmg_bonus = instant_dmg_up;
        let instant_stages = [heavy; 6];
        // Split the estimated 1.55 s eight-shot volley to resolve each critical roll.
        let volley_stage = AttackStageSpec {
            duration_combat_ms: 194,
            hit_offset_combat_ms: 115,
            elem: Elem::Cryst,
            mult: shot["atk_scale"],
            poise: 1.0,
            sp_gain_milli: 1500,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
        };
        let shooter_stages = [volley_stage; 6];

        Self {
            base_chain,
            instant_heavy_chain: AttackChainSpec {
                stages: instant_stages,
                stage_count: 1,
                is_enhanced_form: true,
            },
            shooter_volley_chain: AttackChainSpec {
                stages: shooter_stages,
                stage_count: 1,
                is_enhanced_form: true,
            },
            battle_no_consume_mult: bb_val(&bbb, "atk_scale", 2.5),
            battle_consume_base_mult: bb_val(&bbb, "atk_scale", 2.5)
                + bb_val(&bbb, "atk_scale2", 1.5),
            battle_per_layer_mult: bb_val(&bbb, "atk_scale_layer", 2.0),
            usp_base: bb_val(&bbb, "usp_base", 10.0),
            usp_per_layer: bb_val(&bbb, "usp_layer", 30.0),
            sp_return: bb_val(
                &bbb,
                "atb_return",
                if view.potential >= 4 { 10.0 } else { 0.0 },
            ),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_tick_mult: bb_val(&cbb, "atk_scale_tick", 1.0),
            combo_boom_mult: bb_val(&cbb, "atk_scale_boom", 2.0),
            combo_usp: bb_val(&cbb, "usp", 10.0) + bb_val(&cbb, "usp_extra", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dur_ms: (bb_val(&ubb, "duration", 7.0) * 1000.0).round() as u64,
            ult_attack: bb_val(&ubb, "atk_up", 0.0),
            stack_limit: shot["layer"] as u8,
            rate_per_shot: shot["normal_dmg_up"],
            full_crit: shot["crit_rate_up"] * shot["layer"],
            instant_unlocked: view.op.talent_bb(0, view.elite).is_some(),
            tick_count: cbb["maxcnt"] as u8,
            tick_interval: (cbb["interval"] * 1000.0) as u64,
            device_ms: (cbb["duration"] * 1000.0) as u64,
            ult_finisher_mult: bb_val(&ubb, "atk_scale2", 3.0),
            ult_frozen_bonus_mult: bb_val(&ubb, "atk_scale_extra", 6.0),
            ult_p5_crit_dmg: bb_val(
                &ubb,
                "crit_dmg_up",
                if view.potential >= 5 { 0.3 } else { 0.0 },
            ),
            cold_crit_dmg: view.op.talent_bb(1, view.elite).map_or(0.0, |t| {
                t["inflict_up"] + if view.potential >= 3 { 0.1 } else { 0.0 }
            }),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> ResolvedRole {
        ResolvedRole::PrimaryCore
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            ult_enhanced_stance_ms: self.ult_dur_ms as u32,
            ult_stance_has_auto_finisher: true,
            ..Default::default()
        }
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikeFrozenTarget
    }

    fn attack_chain_spec(&self, state: &Self::State, now_ms: u64) -> AttackChainSpec {
        if state.shooter.is_active(now_ms) {
            let mut spec = self.shooter_volley_chain;
            if now_ms + u64::from(spec.stages[0].hit_offset_combat_ms)
                >= state.shooter.expires_ms.saturating_sub(650)
            {
                spec.stage_count = 0;
            }
            spec
        } else if state.instant_heavy_armed {
            self.instant_heavy_chain
        } else {
            self.base_chain
        }
    }

    fn state_tags(&self, state: &Self::State, now_ms: u64) -> StateTags {
        if self.active_stance_until_ms(state, now_ms).is_some() {
            StateTags::ENHANCED_BASIC
                | StateTags::LOCK_SWITCH
                | StateTags::LOCK_GROUND_MOVE
                | StateTags::LOCK_PLUNGE
        } else {
            StateTags::empty()
        }
    }

    fn active_stance_until_ms(&self, state: &Self::State, now_ms: u64) -> Option<u64> {
        state
            .shooter
            .is_active(now_ms)
            .then_some(state.shooter.expires_ms)
    }

    fn stance_block_key(&self, state: &Self::State, now_ms: u64) -> Option<&'static str> {
        self.state_tags(state, now_ms)
            .contains(StateTags::ENHANCED_BASIC)
            .then_some("yvonne_ult")
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        state.instant_heavy_armed.hash(hasher);
        state.shooter.hash_bucket(now_ms, hasher);
        state.shooter_stacks.hash(hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let in_ult = state.shooter.is_active(view.combat_ms);

        let battle_block = if in_ult {
            Some(MoveBlock::AlreadyInStance { key: "yvonne_ult" })
        } else {
            view.sp_block(100_000)
        };
        out.push(MoveEntry::battle(
            100_000,
            320,
            880,
            Cue::BattleBomb,
            battle_block,
        ));

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrikeFrozenTarget, 1);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            740,
            Cue::ComboDeviceTick(1),
            combo_block,
        ));

        let ult_block = if in_ult {
            Some(MoveBlock::AlreadyInStance { key: "yvonne_ult" })
        } else {
            view.ult_block()
        };
        let mut ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1400,
            500,
            [(160, Cue::UltEnterShooter)],
            ult_block,
        );
        ult.mv.tags.remove(StateTags::ALLOW_OFF_FIELD);
        ult.mv.open_stance(true);
        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let can_freeze = matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
            && view.target_inflict_stacks > 0;
        match form {
            FormId::BATTLE => {
                if can_freeze {
                    MovePresentation {
                        elem_hint: Some(Elem::Cryst),
                        ..MovePresentation::battle("consume_cryst_freeze_energy")
                    }
                } else {
                    MovePresentation::battle("spend_1_sp")
                }
            }
            FormId::COMBO => MovePresentation {
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::combo("gather_freeze_energy")
            },
            FormId::ULTIMATE => MovePresentation {
                opens_enhanced_stance_meta: Some(StanceMetadata {
                    stance_key: "yvonne_ult",
                    duration_combat_ms: self.ult_dur_ms as u32,
                    takes_forced_control: true,
                    has_auto_finisher: true,
                }),
                ..MovePresentation::ultimate("enhanced_normal_burst")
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
            Cue::BattleBomb => {
                if self.sp_return > 0.0 && view.target_count == 1 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.sp_return * 1000.0).round() as i64,
                    });
                }
                let can_consume =
                    matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
                        && view.target_inflict_stacks > 0;
                if can_consume {
                    let layers = view.target_inflict_stacks;
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: None,
                        emit_consume_fact: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                    if self.instant_unlocked && !state.shooter.is_active(view.combat_ms) {
                        state.instant_heavy_armed = true;
                    }
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        duration: None,
                        enh_rate: 1.0,
                        level: 1,
                        from_battle: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                    let mult = self.battle_consume_base_mult
                        + (layers as f64) * self.battle_per_layer_mult;
                    fx.hit(HitOrder::new(
                        Elem::Cryst,
                        mult,
                        HitSkillKind::Battle,
                        "yvonne_battle_freeze",
                        10.0,
                    ));
                    let usp = self.usp_base + (layers as f64) * self.usp_per_layer;
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (usp * 1000.0).round() as i64,
                        source: EnergySourceTag::Battle,
                    });
                } else {
                    fx.hit(HitOrder::new(
                        Elem::Cryst,
                        self.battle_no_consume_mult,
                        HitSkillKind::Battle,
                        "battle",
                        10.0,
                    ));
                }
            }
            Cue::ComboDeviceTick(idx) => {
                if idx == 1 {
                    fx.schedule_cue(self.device_ms, Cue::ComboDeviceBoom);
                    fx.combo_energy((self.combo_usp * 1000.0).round() as i64);
                }
                fx.hit(HitOrder::new(
                    Elem::Cryst,
                    self.combo_tick_mult,
                    HitSkillKind::Combo,
                    "yvonne_combo_tick",
                    0.0,
                ));
                if idx < self.tick_count {
                    fx.schedule_cue(self.tick_interval, Cue::ComboDeviceTick(idx + 1));
                }
            }
            Cue::ComboDeviceBoom => {
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Frozen,
                    duration: None,
                    enh_rate: 1.0,
                    level: 1,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
                fx.hit(HitOrder::new(
                    Elem::Cryst,
                    self.combo_boom_mult,
                    HitSkillKind::Combo,
                    "yvonne_combo_boom",
                    10.0,
                ));
            }
            Cue::UltEnterShooter => {
                state.shooter.open(view.combat_ms, self.ult_dur_ms);
                let until = state.shooter.expires_ms;
                state.shooter_stacks = 0;
                state.instant_heavy_armed = false;
                fx.emit(WorldEffect::SetForcedController {
                    until_combat_ms: until,
                });
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
                if self.ult_attack > 0.0 {
                    fx.buff(BuffRequest::self_atk(
                        "yvonne_shooter_atk",
                        self.ult_attack,
                        self.ult_dur_ms,
                    ));
                    fx.buff(BuffRequest::new(
                        "yvonne_shooter_crit",
                        BuffTarget::SelfOnly,
                        BuffStat::CritDmg,
                        ElemFilter::All,
                        self.ult_p5_crit_dmg,
                        self.ult_dur_ms,
                    ));
                }
                fx.schedule_cue(self.ult_dur_ms - 650, Cue::ShooterFinisher);
            }
            Cue::ShooterFinisher => {
                if view.my_actor_busy_remain_ms > 0 {
                    let finish_at = view.combat_ms + view.my_actor_busy_remain_ms;
                    if finish_at > state.shooter.expires_ms {
                        state.shooter.expires_ms = finish_at;
                        fx.emit(WorldEffect::SetForcedController {
                            until_combat_ms: finish_at,
                        });
                        fx.emit(WorldEffect::LockSelfEnergyGain {
                            until_combat_ms: finish_at,
                        });
                    }
                    fx.schedule_cue(view.my_actor_busy_remain_ms, Cue::ShooterFinisher);
                    return;
                }
                let mut fin = HitOrder::new(
                    Elem::Cryst,
                    self.ult_finisher_mult,
                    HitSkillKind::Attack,
                    "yvonne_ult_finisher",
                    20.0,
                );
                fin.is_final_strike = true;
                fin.is_anchor_payoff = true;
                fin.finishes_ultimate = !view.target_frozen;
                fin.basic_stage_meta = Some(crate::operators::BasicStageMeta {
                    stage_index: 1,
                    total_stages: 1,
                    duration_ms: 400,
                    source: crate::operators::BasicStageSource::BasicChain,
                });
                fx.hit(fin);
                if view.target_frozen {
                    let mut bonus = HitOrder::new(
                        Elem::Cryst,
                        self.ult_frozen_bonus_mult,
                        HitSkillKind::Ultimate,
                        "yvonne_ult_frozen",
                        0.0,
                    );
                    bonus.finishes_ultimate = true;
                    fx.hit(bonus);
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        scope: TargetScope::PrimaryOnly,
                        burning: false,
                        conduct: false,
                        frozen: true,
                        corrupt: false,
                    });
                }
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        match *fact {
            CombatFact::EnhancedAttackImpact { slot, .. }
                if slot == view.my_slot
                    && state.shooter.is_active(view.combat_ms)
                    && state.shooter_stacks < self.stack_limit =>
            {
                state.shooter_stacks += 1;
                let remaining = state.shooter.remain_ms(view.combat_ms);
                fx.buff(BuffRequest::new(
                    "yvonne_shooter_rate",
                    BuffTarget::SelfOnly,
                    BuffStat::CritRate,
                    ElemFilter::All,
                    self.rate_per_shot * f64::from(state.shooter_stacks),
                    remaining,
                ));
                if state.shooter_stacks == self.stack_limit {
                    fx.buff(BuffRequest::new(
                        "yvonne_max_crit",
                        BuffTarget::SelfOnly,
                        BuffStat::CritDmg,
                        ElemFilter::All,
                        self.full_crit,
                        remaining,
                    ));
                }
            }
            CombatFact::FinalStrikeImpact {
                controller_slot,
                frozen,
                ..
            } => {
                if controller_slot == view.my_slot {
                    state.instant_heavy_armed = false;
                }
                if frozen {
                    fx.open_combo(
                        ComboTriggerKind::FinalStrikeFrozenTarget,
                        4000,
                        1,
                        Some(Elem::Cryst),
                    );
                }
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.shooter.is_active(view.combat_ms) {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                badge_key: "yvonne_rapid".to_string(),
                stacks: Some(state.shooter_stacks),
                max_stacks: Some(10),
                secondary_stacks: None,
                remain_sec: Some(state.shooter.remain_sec(view.combat_ms)),
                value: None,
            });
        } else if state.instant_heavy_armed {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                badge_key: "yvonne_instant_heavy".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: None,
                value: None,
            });
        }
    }
}
