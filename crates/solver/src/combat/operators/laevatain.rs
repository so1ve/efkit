use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec, TargetStateReq};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, BuffRequest, BuffStat, BuffTarget,
    CombatFact, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, FinalStrikeCapability,
    FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId, OperatorKit, ScenarioRequirements, ScopedEffectEmitter,
    StanceMetadata, StartView, StateTags, TargetScope, TeamStaticView, WorldEffect, WorldView,
    hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub molten: u8,
    pub twilight_expires_ms: u64,
    kill_seconds: u8,
    rescue_ready: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStart,
    BattleHit(bool),
    Pulse(bool),
    Extra(bool),
    ComboStart,
    ComboHit,
    UltEnterTwilight,
    Recover(u8),
}

#[derive(Clone)]
pub struct Kit {
    base_chain: AttackChainSpec,
    twilight_chain: AttackChainSpec,
    base_battle_mult: f64,
    pulse: f64,
    enhanced_second: f64,
    count: u8,
    ignore_ms: u64,
    extend_on_kill: bool,
    heal: f64,
    shelter: f64,
    threshold: f64,
    heal_seconds: u8,
    heal_cd: u64,
    molten_extra_mult: f64,
    molten_usp: f64,
    ult_battle_mult: f64,
    ult_molten_extra_mult: f64,
    burn_dur_ms: u64,
    burn_extra_scaling: f64,
    sp_return: f64,
    ignore_fire_res: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    combo_usp_2: f64,
    combo_usp_3: f64,
    ult_cd_ms: u64,
    ult_dur_ms: u64,
}

fn burning_or_corrupt_target_count(view: WorldView<'_>) -> u8 {
    let primary = u8::from(view.target_burning || view.target_corrupt);
    let secondary = view
        .secondaries()
        .iter()
        .filter(|sec| sec.burning || sec.corrupt)
        .count() as u8;
    primary.saturating_add(secondary)
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Laevatain;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let b_ult = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let p5_atk_scale = bb_val(&ubb, "ratio", 1.0);
        let mut u_stages = [AttackStageSpec {
            duration_combat_ms: 560,
            hit_offset_combat_ms: 340,
            elem: Elem::Fire,
            mult: 1.5,
            poise: 0.0,
            sp_gain_milli: 0,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
        }; 6];
        let durs = [520u32, 580, 620, 740];
        for i in 1..=4 {
            let sub = view.bb(SkillSlotKey::Ultimate, i);
            let m =
                bb_val(&sub, "display_atk_scale", bb_val(&sub, "atk_scale", 2.0)) * p5_atk_scale;
            let is_last = i == 4;
            u_stages[i - 1] = AttackStageSpec {
                duration_combat_ms: durs[i - 1],
                hit_offset_combat_ms: (durs[i - 1] * 60) / 100,
                elem: Elem::Fire,
                mult: m,
                poise: if is_last {
                    bb_val(&sub, "poise", 24.0)
                } else {
                    0.0
                },
                sp_gain_milli: if is_last {
                    (bb_val(&sub, "atb", 22.0) * 1000.0).round() as i64
                } else {
                    0
                },
                is_final_strike: is_last,
                extra_dmg_bonus: 0.0,
                hit_segments: if i == 2 || i == 4 { 2 } else { 1 },
            };
        }

        let ignore_res = view.talent_val(0, "ignore_fire_resist", -10.0).abs();

        Self {
            base_chain: view.standard_attack_chain(Elem::Fire),
            twilight_chain: AttackChainSpec {
                stages: u_stages,
                stage_count: 4,
                is_enhanced_form: true,
            },
            base_battle_mult: bbb["atk_scale"],
            pulse: bbb["atk_scale_2"],
            count: bbb["count"] as u8,
            enhanced_second: b_ult["atk_scale_2"],
            ignore_ms: (view.talent_val(0, "ignore_fire_resist_duration", 20.0) * 1000.0) as u64,
            extend_on_kill: view.potential >= 5,
            heal: view.talent_val(1, "heal_max_hp", 0.0),
            threshold: view.talent_val(1, "hp_threshold", 0.0),
            shelter: view.talent_val(1, "shelter", 0.0),
            heal_seconds: view.talent_val(1, "duration", 0.0) as u8,
            heal_cd: (view.talent_val(1, "cd", 0.0) * 1000.0) as u64,
            molten_extra_mult: bb_val(&bbb, "atk_scale_3", 7.7) * bb_val(&bbb, "ratio", 1.0),
            molten_usp: bb_val(&bbb, "extra_usp", 100.0),
            ult_battle_mult: b_ult["atk_scale"],
            ult_molten_extra_mult: bb_val(&b_ult, "atk_scale_3", 9.0)
                * bb_val(&b_ult, "ratio", 1.0),
            burn_dur_ms: (bb_val(&b_ult, "duration", bb_val(&bbb, "duration", 5.0)) * 1000.0)
                .round() as u64,
            burn_extra_scaling: bb_val(
                &b_ult,
                "extra_scaling",
                bb_val(
                    &bbb,
                    "extra_scaling",
                    if view.potential >= 3 { 1.5 } else { 1.0 },
                ),
            ),
            sp_return: bb_val(
                &b_ult,
                "atb",
                bb_val(&bbb, "atb", if view.potential >= 1 { 20.0 } else { 0.0 }),
            ),
            ignore_fire_res: ignore_res,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 5.4),
            combo_usp: bb_val(&cbb, "usp_1_display", 25.0),
            combo_usp_2: bb_val(&cbb, "usp_2_display", 30.0),
            combo_usp_3: bb_val(&cbb, "usp_3_display", 35.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dur_ms: (bb_val(&ubb, "duration", 15.0) * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ALLOW_TARGET_KILL | ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetBurningOrCorrupt
    }

    fn attack_chain_spec(&self, state: &Self::State, now_ms: u64) -> AttackChainSpec {
        if state.twilight_expires_ms > now_ms {
            self.twilight_chain
        } else {
            self.base_chain
        }
    }

    fn controller_final_strike_effects(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
    ) -> FinalStrikeCapability {
        FinalStrikeCapability::CONSUMES_FIRE_INFLICTION
    }

    fn state_tags(&self, state: &Self::State, now_ms: u64) -> StateTags {
        if self.active_stance_until_ms(state, now_ms).is_some() {
            StateTags::ENHANCED_BASIC | StateTags::LOCK_SWITCH
        } else {
            StateTags::empty()
        }
    }

    fn active_stance_until_ms(&self, state: &Self::State, now_ms: u64) -> Option<u64> {
        (state.twilight_expires_ms > now_ms).then_some(state.twilight_expires_ms)
    }

    fn stance_block_key(&self, state: &Self::State, now_ms: u64) -> Option<&'static str> {
        self.state_tags(state, now_ms)
            .contains(StateTags::ENHANCED_BASIC)
            .then_some("laevatain_twilight")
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
        state.molten.hash(hasher);
        hash_remain_bucket(state.twilight_expires_ms, now_ms, hasher);
        state.kill_seconds.hash(hasher);
        hash_remain_bucket(state.rescue_ready, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let in_ult = state.twilight_expires_ms > view.combat_ms;

        let battle =
            MoveEntry::battle(100_000, 0, 960, Cue::BattleStart, view.sp_block(100_000));

        out.push(battle);

        let can_combo = burning_or_corrupt_target_count(view) > 0;
        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::BurningOrCorrupt,
                min_stacks: None,
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::TargetBurningOrCorrupt,
            })
        } else {
            None
        };
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            0,
            720,
            Cue::ComboStart,
            combo_block,
        ));

        let ult_block = if in_ult {
            Some(MoveBlock::AlreadyInStance {
                key: "laevatain_twilight",
            })
        } else {
            view.ult_block()
        };
        let mut ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1450,
            550,
            [(180, Cue::UltEnterTwilight)],
            ult_block,
        );
        ult.mv.tags.remove(StateTags::ALLOW_OFF_FIELD);
        ult.mv.open_stance(true);
        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let in_ult = state.twilight_expires_ms > view.combat_ms;
        let label = if in_ult {
            "laevatain_battle_ult"
        } else if state.molten >= 4 {
            "laevatain_battle_molten"
        } else {
            "battle"
        };
        match form {
            FormId::BATTLE => MovePresentation::new(
                label,
                if in_ult || state.molten >= 4 {
                    "battle_sub1"
                } else {
                    "battle"
                },
                if state.molten >= 4 {
                    "max_molten_slash"
                } else {
                    "stack_molten"
                },
            ),
            FormId::COMBO => MovePresentation::combo("followup_stack_molten"),
            FormId::ULTIMATE => MovePresentation {
                opens_enhanced_stance_meta: Some(StanceMetadata {
                    stance_key: "laevatain_twilight",
                    duration_combat_ms: self.ult_dur_ms as u32,
                    takes_forced_control: true,
                    has_auto_finisher: false,
                }),
                ..MovePresentation::ultimate("twilight_enhanced_basic")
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
            Cue::BattleStart => {
                let enhanced = state.twilight_expires_ms > view.combat_ms;
                if enhanced {
                    state.extend(960, fx);
                }
                fx.schedule_cue(340, Cue::BattleHit(enhanced));
                if state.molten == 4 {
                    fx.schedule_cue(880, Cue::Extra(enhanced));
                }
            }
            Cue::BattleHit(enhanced) => {
                let mult = if enhanced {
                    self.ult_battle_mult
                } else {
                    self.base_battle_mult
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
                self.gain(state, 1, fx);
                if enhanced {
                    fx.schedule_cue(300, Cue::Pulse(true));
                } else {
                    for i in 1..=self.count {
                        fx.schedule_cue(100 * u64::from(i), Cue::Pulse(false));
                    }
                }
            }
            Cue::Pulse(enhanced) => {
                let (mult, poise) = if enhanced {
                    (self.enhanced_second, 10.0)
                } else {
                    (self.pulse, 0.0)
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    mult,
                    HitSkillKind::Battle,
                    "laevatain_pulse",
                    poise,
                )));
            }
            Cue::Extra(enhanced) => {
                state.molten = 0;
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    if enhanced {
                        self.ult_molten_extra_mult
                    } else {
                        self.molten_extra_mult
                    },
                    HitSkillKind::Battle,
                    "laevatain_battle_finisher",
                    10.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Burning,
                    duration: Some(self.burn_dur_ms),
                    enh_rate: self.burn_extra_scaling,
                    level: 1,
                    from_battle: true,
                    scope: TargetScope::AllTargets,
                });
                if self.sp_return > 0.0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.sp_return * 1000.0) as i64,
                    });
                }
                if !enhanced {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.molten_usp * 1000.0) as i64,
                        source: EnergySourceTag::Battle,
                    });
                }
            }
            Cue::ComboStart => {
                if state.twilight_expires_ms > view.combat_ms {
                    state.extend(720, fx);
                }
                fx.schedule_cue(280, Cue::ComboHit);
            }
            Cue::ComboHit => {
                let energy = match burning_or_corrupt_target_count(view) {
                    0 => return,
                    1 => self.combo_usp,
                    2 => self.combo_usp_2,
                    _ => self.combo_usp_3,
                };
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                );
                if !(view.target_burning || view.target_corrupt) {
                    hit.scope = TargetScope::SecondaryOnly;
                }
                fx.emit(WorldEffect::DealHit(hit));
                self.gain(state, 1, fx);
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (energy * 1000.0) as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltEnterTwilight => {
                state.kill_seconds = 0;
                state.twilight_expires_ms = view.combat_ms;
                state.extend(self.ult_dur_ms, fx);
            }
            Cue::Recover(left) => {
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::Slot(view.my_slot),
                    amount: f64::from(view.max_hp) * self.heal,
                    extra_ratio: 0.0,
                    source: super::HitSkillKind::Other,
                });
                if left > 1 {
                    fx.schedule_passive_expiry_cue(1000, Cue::Recover(left - 1));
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
            CombatFact::EnhancedAttackImpact { slot, stage: 3 } if slot == view.my_slot => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Fire,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
            }
            CombatFact::FinalStrikeImpact { .. }
            | CombatFact::FinisherImpact
            | CombatFact::TargetDefeated => {
                let kill = matches!(fact, CombatFact::TargetDefeated);
                // In the optional kill scenario, an enhanced chain's final strike
                // is this form's finishing hit. Ally kills can only supply Heat.
                if view.conditions.allow_target_kill
                    && matches!(fact,CombatFact::FinalStrikeImpact{controller_slot,..} if *controller_slot==view.my_slot)
                    && self.extend_on_kill
                    && state.twilight_expires_ms > view.combat_ms
                    && state.kill_seconds < 7
                {
                    state.kill_seconds += 1;
                    state.extend(1000, fx);
                }
                let gained = if kill {
                    if view.target_inflict_elem == Some(Elem::Fire) {
                        view.target_inflict_stacks
                    } else {
                        0
                    }
                } else {
                    view.total_inflict_stacks_matching(Elem::Fire)
                };
                if gained > 0 {
                    self.gain(state, gained, fx);
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: Some(Elem::Fire),
                        emit_consume_fact: true,
                        scope: if kill {
                            TargetScope::PrimaryOnly
                        } else {
                            TargetScope::AllTargets
                        },
                    });
                }
            }
            CombatFact::ControllerAttacked { damaged: true, .. }
                if view.is_controlled()
                    && view.controller_hp_ratio < self.threshold
                    && view.combat_ms >= state.rescue_ready =>
            {
                state.rescue_ready = view.combat_ms + self.heal_cd;
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: super::StatusEffectKind::Shelter,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "laevatain_shelter",
                    BuffTarget::SelfOnly,
                    BuffStat::Shelter,
                    ElemFilter::All,
                    self.shelter,
                    u64::from(self.heal_seconds) * 1000,
                )));
                fx.schedule_passive_expiry_cue(1000, Cue::Recover(self.heal_seconds));
            }
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Burning | ArtsAnomalyKind::Corrupt,
                ..
            } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::TargetBurningOrCorrupt,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Fire),
                });
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.molten > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Fire,
                badge_key: "laevatain_molten".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(state.molten),
                max_stacks: Some(4),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
        if state.twilight_expires_ms > view.combat_ms {
            let rem = (state.twilight_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Fire,
                badge_key: "laevatain_twilight".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: None,
                max_stacks: None,
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }
}

impl State {
    fn extend(&mut self, duration: u64, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        self.twilight_expires_ms += duration;
        fx.emit(WorldEffect::SetForcedController {
            until_combat_ms: self.twilight_expires_ms,
        });
        fx.emit(WorldEffect::LockSelfEnergyGain {
            until_combat_ms: self.twilight_expires_ms,
        });
    }
}

impl Kit {
    fn gain(&self, state: &mut State, count: u8, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        if state.molten < 4 {
            state.molten = (state.molten + count).min(4);
            if state.molten == 4 {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "laevatain_ignore",
                    BuffTarget::SelfOnly,
                    BuffStat::IgnoreRes,
                    ElemFilter::Exact(Elem::Fire),
                    self.ignore_fire_res,
                    self.ignore_ms,
                )));
            }
        }
    }
}
