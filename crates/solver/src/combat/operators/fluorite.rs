use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, TargetStateReq};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, CompileView, DefaultRoleClass, EnergySourceTag, FormId, HitOrder,
    HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId,
    OperatorKit, ScenarioRequirements, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView,
    WorldEffect, WorldView, hash_remain_bucket,
};

const TIMER_BOMB: u8 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub bomb_expires_ms: u64,
    cd_ready_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStickBomb,
    BombNaturalExplode,
    ComboSnipe,
    UltBarrage(u8),
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    bomb_mult: f64,
    bomb_dur_ms: u64,
    slow_dmg_bonus: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: [f64; 4],
    ult_poise: f64,
    bomb_poise: f64,
    spread_ms: u64,
    reduce_cd: bool,
    evade_atk: f64,
    evade_ms: u64,
    boom_bonus: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Fluorite;
    fn form_policy(&self, state: &State, now: u64, form: FormId) -> Option<super::DerivedPolicyFormMeta> {
        (form == FormId::ULTIMATE && state.bomb_expires_ms > now)
            .then_some(super::DerivedPolicyFormMeta::start("fluorite_early_bomb"))
    }
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: super::SelfPanelView<'_>, panel: &mut super::PanelAccum) {
        if let Some(t) = view.catalog_op.talent_bb(1, view.elite) {
            panel.immunity[1] = t["probability"] + if view.potential >= 2 { 0.1 } else { 0.0 };
        }
    }
    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let slow_bonus = view.talent_val(0, "dmg_up", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Natural),
            bomb_mult: bb_val(&bbb, "atk_scale", 4.2),
            bomb_dur_ms: (bb_val(&bbb, "duration", 3.0) * 1000.0).round() as u64,
            slow_dmg_bonus: slow_bonus,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.8),
            combo_atb: bb_val(&cbb, "atb", 10.0),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: [
                ubb["atk_scale1"],
                ubb["atk_scale2"],
                ubb["atk_scale3"],
                ubb["atk_scale4"],
            ],
            ult_poise: ubb["poise"],
            bomb_poise: bbb["poise"],
            spread_ms: (bb_val(&bbb, "duration_potential", 0.0) * 1000.0) as u64,
            reduce_cd: view.potential >= 5,
            evade_atk: view.talent_val(1, "atk_up", 0.0),
            evade_ms: (view.talent_val(1, "duration", 0.0) * 1000.0) as u64,
            boom_bonus: bb_val(&ubb, "boom_up", 0.30),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ALLOW_TARGET_KILL | ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetCrystOrNaturalTwoStacks
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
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
        hash_remain_bucket(state.cd_ready_ms, now_ms, hasher);
        hash_remain_bucket(state.bomb_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            260,
            740,
            Cue::BattleStickBomb,
            view.sp_block(100_000),
        ));

        let has_cryst = view.any_target_inflict_at_least(Elem::Cryst, 2);
        let has_nat = view.any_target_inflict_at_least(Elem::Natural, 2);
        let can_combo = has_cryst || has_nat;
        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::CrystOrNaturalInflict,
                min_stacks: Some(2),
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::TargetCrystOrNaturalTwoStacks,
            })
        } else {
            None
        };
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboSnipe,
            combo_block,
        ));

        let ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            880,
            [
                (240, Cue::UltBarrage(0)),
                (400, Cue::UltBarrage(1)),
                (560, Cue::UltBarrage(2)),
                (720, Cue::UltBarrage(3)),
            ],
            view.ult_block(),
        );

        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let has_cryst = view.any_target_inflict_at_least(Elem::Cryst, 2);
        let has_nat = view.any_target_inflict_at_least(Elem::Natural, 2);
        match form {
            FormId::BATTLE => MovePresentation::battle("attach_slow_bomb"),
            FormId::COMBO => MovePresentation {
                visual_tag: "inflict",
                elem_hint: if matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
                    && view.target_inflict_stacks >= 2
                {
                    view.target_inflict_elem
                } else if has_cryst {
                    Some(Elem::Cryst)
                } else if has_nat {
                    Some(Elem::Natural)
                } else {
                    view.target_inflict_elem
                },
                ..MovePresentation::combo("add_inflict_stack")
            },
            FormId::ULTIMATE => {
                MovePresentation::ultimate(if state.bomb_expires_ms > view.combat_ms {
                    "early_detonate_bomb"
                } else {
                    "quad_inflict"
                })
            }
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
        let slow_bonus = if view.target_slowed {
            self.slow_dmg_bonus
        } else {
            0.0
        };
        match cue {
            Cue::BattleStickBomb => {
                if state.bomb_expires_ms > view.combat_ms {
                    self.explode(1.0, slow_bonus, fx);
                }
                state.bomb_expires_ms = view.combat_ms + self.bomb_dur_ms;
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: self.bomb_dur_ms,
                });
                fx.schedule_named_cue(TIMER_BOMB, self.bomb_dur_ms, Cue::BombNaturalExplode);
            }
            Cue::BombNaturalExplode => {
                state.bomb_expires_ms = 0;
                self.explode(1.0, self.slow_dmg_bonus, fx);
            }
            Cue::ComboSnipe => {
                let (elem, scope) =
                    if matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
                        && view.target_inflict_stacks >= 2
                    {
                        (view.target_inflict_elem.unwrap(), TargetScope::PrimaryOnly)
                    } else if view.any_target_inflict_at_least(Elem::Cryst, 2) {
                        (Elem::Cryst, TargetScope::SecondaryOnly)
                    } else if view.any_target_inflict_at_least(Elem::Natural, 2) {
                        (Elem::Natural, TargetScope::SecondaryOnly)
                    } else if view.target_inflict_elem == Some(Elem::Cryst) {
                        (Elem::Cryst, TargetScope::PrimaryOnly)
                    } else {
                        (Elem::Natural, TargetScope::PrimaryOnly)
                    };
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem,
                    from_battle: false,
                    scope,
                });
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                );
                hit.extra_dmg_bonus = slow_bonus;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltBarrage(i) => {
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult[i as usize],
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise,
                );
                hit.is_anchor_payoff = i == 3;
                hit.finishes_ultimate = i == 3;
                hit.extra_dmg_bonus = slow_bonus;
                fx.emit(WorldEffect::DealHit(hit));
                if state.bomb_expires_ms > view.combat_ms {
                    state.bomb_expires_ms = 0;
                    fx.finish_named_cue(TIMER_BOMB, |fx| {
                        self.explode(1.0 + self.boom_bonus, slow_bonus, fx)
                    });
                }
                if i == 3
                    && let Some(elem @ (Elem::Cryst | Elem::Natural)) = view.target_inflict_elem
                    && view.target_inflict_stacks >= 2
                {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        reaction_override: None,
                        elem,
                        from_battle: false,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut State,
        fact: &super::CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        match *fact {
            super::CombatFact::ArtsInflictionApplied {
                primary: _,
                elem: elem @ (Elem::Natural | Elem::Cryst),
                new_stacks,
            } => {
                if new_stacks >= 2 {
                    fx.emit(WorldEffect::OpenComboOpportunity {
                        trigger: ComboTriggerKind::TargetCrystOrNaturalTwoStacks,
                        dur_combat_ms: 4000,
                        consumed_stacks: new_stacks,
                        elem: Some(elem),
                    });
                }
                if self.reduce_cd && view.combat_ms >= state.cd_ready_ms {
                    state.cd_ready_ms = view.combat_ms + 1000;
                    fx.emit(WorldEffect::ReduceSelfComboCd { amount_ms: 1000 });
                }
            }
            super::CombatFact::AttackEvaded { slot } if slot == view.my_slot => {
                fx.emit(WorldEffect::ApplyBuff(super::BuffRequest::self_atk(
                    "fluorite_evade",
                    self.evade_atk,
                    self.evade_ms,
                )));
            }
            super::CombatFact::TargetDefeated if state.bomb_expires_ms > view.combat_ms => {
                state.bomb_expires_ms = 0;
                fx.finish_named_cue(TIMER_BOMB, |fx| self.explode(1.0, self.slow_dmg_bonus, fx));
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.bomb_expires_ms > view.combat_ms {
            let rem = (state.bomb_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Natural,
                badge_key: "fluorite_bomb".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.bomb_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "fluorite_early_bomb".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }
}

impl Kit {
    fn explode(&self, scale: f64, bonus: f64, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let mut hit = HitOrder::new(
            Elem::Natural,
            self.bomb_mult * scale,
            HitSkillKind::Battle,
            "fluorite_battle_explode",
            self.bomb_poise,
        );
        hit.extra_dmg_bonus = bonus;
        fx.emit(WorldEffect::DealHit(hit));
        fx.emit(WorldEffect::ApplyArtsInfliction {
            reaction_override: None,
            elem: Elem::Natural,
            from_battle: true,
            scope: TargetScope::AllTargets,
        });
        fx.emit(WorldEffect::ClearTargetControl {
            slow: true,
            immobilize: false,
        });
        if self.spread_ms > 0 {
            fx.emit(WorldEffect::SetTargetControl {
                immobilize_ms: 0,
                slow_ms: self.spread_ms,
            });
        }
    }
}
