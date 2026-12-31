use crate::api::{
    BuffTarget, ComboTriggerKind, DummyTriggerKind, Elem, ElemFilter, ResolvedRole,
};
use crate::catalog::{SkillSlotKey, bb_val};
use crate::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, BuffStat, CompileView, EnergySourceTag, FormId,
    HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId,
    OperatorKit, ScenarioRequirements, ScopedEffectEmitter, StartView, StateTags, TargetScope,
    TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleFrostShield,
    Counter,
    ComboRescue(u8),
    BlizzardTick(u8),
    UltBlizzard,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_sp_return: f64,
    battle_shelter: f64,
    combo_cd_ms: u64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_poise: f64,
    tick: f64,
    count: u8,
    interval: u64,
    freeze_after: u8,
    freeze_duration: u64,
    shield_usp: f64,
    extra_sp: i64,
    shield_poise: f64,
    heal: [(f64, f64); 2],
    heal_count: u8,
    heal_interval: u64,
    heal_up: f64,
    low_hp: f64,
    trigger_hp: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Snowshine;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let ticks =
            (bb_val(&ubb, "duration", 5.0) / bb_val(&ubb, "interval", 0.5).max(0.1)).round();

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 4.5),
            battle_sp_return: bb_val(&bbb, "atb_return_base", 30.0),
            battle_shelter: bb_val(&bbb, "dmg_reduce", 0.9),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: ubb["atk_scale"],
            ult_poise: ubb["poise"],
            tick: ubb["atk_scale_loop"],
            count: ticks as u8,
            interval: (ubb["interval"] * 1000.0) as u64,
            freeze_after: ubb["forst_allow_count"] as u8,
            freeze_duration: 6000 + (bb_val(&ubb, "extra_duration", 0.0) * 1000.0) as u64,
            shield_usp: view.talent_val(1, "talent_2_sup", 0.0),
            extra_sp: (bb_val(&bbb, "potential_5_atb", 0.0) * 1000.0) as i64,
            shield_poise: bbb["poise"],
            heal: [
                (cbb["heal_static_value"], cbb["heal_scale"]),
                (cbb["heal_static_value_loop"], cbb["heal_scale_loop"]),
            ],
            heal_count: (cbb["duration"] / cbb["interval"]) as u8,
            heal_interval: (cbb["interval"] * 1000.0) as u64,
            heal_up: view.talent_val(0, "heal_up", 0.0),
            low_hp: view.talent_val(0, "rate", 0.0),
            trigger_hp: cbb["trigger_hp_ratio"],
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> ResolvedRole {
        ResolvedRole::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ENEMY_ATTACKS | ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveAllyLowHp
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveEntry::battle(
            100_000,
            0,
            840,
            Cue::BattleFrostShield,
            view.sp_block(100_000),
        );
        battle.mv.tags.insert(StateTags::GUARDING);
        battle.counter = Some(Cue::Counter);
        out.push(battle);

        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            680,
            Cue::ComboRescue(0),
            if view.conditions.enemy_attacks {
                view.combo_prompt_block(self.combo_trigger(), 0)
            } else {
                Some(MoveBlock::DummyUnsupportedTrigger {
                    trigger: DummyTriggerKind::AllyLowHp,
                })
            },
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            920,
            [(320, Cue::UltBlizzard)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::battle("inflict_cryst_shelter")
            },
            FormId::COMBO => MovePresentation::combo("emergency_heal"),
            FormId::ULTIMATE => MovePresentation {
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::ultimate("blizzard_freeze")
            },
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleFrostShield => {
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.battle_sp_return * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "snowshine_shelter",
                    BuffTarget::AllAllies,
                    BuffStat::Shelter,
                    ElemFilter::All,
                    self.battle_shelter,
                    840,
                )));
            }
            Cue::Counter => {
                if self.extra_sp > 0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: self.extra_sp,
                    });
                }
                if self.shield_usp > 0.0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.shield_usp * 1000.0) as i64,
                        source: EnergySourceTag::Battle,
                    });
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::PrimaryOnly,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.shield_poise,
                )));
            }
            Cue::ComboRescue(n) => {
                let (base, scale) = self.heal[usize::from(n > 0)];
                let amount = base + scale * f64::from(view.runtime_will);
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::TeamWithLowHpBonus {
                        threshold: self.low_hp,
                        bonus: self.heal_up,
                    },
                    amount,
                    extra_ratio: 0.0,
                    source: super::HitSkillKind::Combo,
                });
                if n == 0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.combo_usp * 1000.0) as i64,
                        source: EnergySourceTag::Combo,
                    });
                }
                if n < self.heal_count {
                    fx.schedule_passive_expiry_cue(self.heal_interval, Cue::ComboRescue(n + 1));
                }
            }
            Cue::UltBlizzard => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise,
                )));
                fx.schedule_cue(self.interval, Cue::BlizzardTick(1));
            }
            Cue::BlizzardTick(n) => {
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.tick,
                    HitSkillKind::Ultimate,
                    "snowshine_blizzard",
                    0.0,
                );
                hit.finishes_ultimate = n == self.count;
                fx.emit(WorldEffect::DealHit(hit));
                if n == self.freeze_after {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        duration: Some(self.freeze_duration),
                        enh_rate: 1.0,
                        level: 1,
                        from_battle: false,
                        scope: TargetScope::AllTargets,
                    });
                }
                if n < self.count {
                    fx.schedule_cue(self.interval, Cue::BlizzardTick(n + 1));
                }
            }
        }
    }
    fn on_fact(
        &self,
        _state: &mut State,
        fact: &super::CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if matches!(fact, super::CombatFact::ControllerAttacked { .. })
            && view.controller_hp_ratio < self.trigger_hp
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: self.combo_trigger(),
                dur_combat_ms: 4000,
                consumed_stacks: 0,
                elem: None,
            });
        }
    }
}
