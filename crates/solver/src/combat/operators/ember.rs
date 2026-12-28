use crate::combat::api::{ComboTriggerKind, DummyTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, EnergySourceTag,
    FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation,
    OperatorId, OperatorKit, ScenarioRequirements, ScopedEffectEmitter, StartView,
    StatusEffectKind, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    charging: bool,
    was_hit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BeginBattle,
    BeginCombo,
    BattleCharge,
    ComboAid,
    UltOathShield,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    shelter: f64,
    extension_ms: u64,
    hit_atk: f64,
    hit_ms: u64,
    poise: f64,
    extra_poise: f64,
    heal: f64,
    heal_per_will: f64,
    extra_heal: f64,
    shield_ratio: f64,
    shield_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    p5_shield_atk: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Ember;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "display_atk_scale", 3.9),
            shelter: if view.elite >= 1 {
                view.talent_val(0, "shelterrate", 0.0) + bb_val(&bbb, "extrashelter", 0.0)
            } else {
                0.0
            },
            extension_ms: (bb_val(&bbb, "extratime", 0.0) * 1000.0) as u64,
            hit_atk: view.talent_val(1, "attack", 0.0),
            hit_ms: (view.talent_val(1, "duration", 0.0) * 1000.0) as u64,
            poise: bbb["poise"],
            extra_poise: bbb["extrapoise"],
            heal: cbb["heal_base"],
            heal_per_will: cbb["will_additive"],
            extra_heal: bb_val(&cbb, "extracure", 0.0),
            shield_ratio: ubb["hp_percent"] * bb_val(&ubb, "extrashield", 1.0),
            shield_ms: (ubb["duration"] * 1000.0) as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.3),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 6.5),
            p5_shield_atk: bb_val(&ubb, "extraattack", 0.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ENEMY_ATTACKS | ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveAllyHit
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle =
            MoveEntry::battle(100_000, 320, 880, Cue::BattleCharge, view.sp_block(100_000));
        battle.cues = [(0, Cue::BeginBattle), (320, Cue::BattleCharge)]
            .into_iter()
            .collect();
        out.push(battle);

        let mut combo = MoveEntry::combo(
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboAid,
            if view.conditions.enemy_attacks {
                view.combo_prompt_block(self.combo_trigger(), 0)
            } else {
                Some(MoveBlock::DummyUnsupportedTrigger {
                    trigger: DummyTriggerKind::AllyHit,
                })
            },
        );
        combo.cues = [(0, Cue::BeginCombo), (260, Cue::ComboAid)]
            .into_iter()
            .collect();
        out.push(combo);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            880,
            [(320, Cue::UltOathShield)],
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
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle("break_shelter")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "knockdown",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("knockdown_heal")
            },
            FormId::ULTIMATE => MovePresentation::ultimate("fire_slam_shield"),
            _ => unreachable!("unknown move form"),
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::ControllerAttacked {
            blocked: false,
            damaged,
        } = *fact
        {
            if damaged && view.is_controlled() {
                state.was_hit |= state.charging;
                if self.hit_atk > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(
                        BuffRequest::self_atk("ember_hit_atk", self.hit_atk, self.hit_ms)
                            .with_stack_mode(super::BuffStackMode::OwnerStack { max_stacks: 3 }),
                    ));
                }
            }
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: self.combo_trigger(),
                dur_combat_ms: 4_000,
                consumed_stacks: 1,
                elem: None,
            });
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
            Cue::BeginBattle | Cue::BeginCombo => {
                state.charging = cue == Cue::BeginBattle;
                state.was_hit = false;
                if self.shelter > 0.0 {
                    let duration = if state.charging { 320 } else { 260 };
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "ember_shelter",
                        super::BuffTarget::SelfOnly,
                        super::BuffStat::Shelter,
                        super::ElemFilter::All,
                        self.shelter,
                        duration + self.extension_ms,
                    )));
                    fx.emit(WorldEffect::ApplyStatusEffect {
                        kind: StatusEffectKind::Shelter,
                    });
                }
            }
            Cue::BattleCharge => {
                state.charging = false;
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Knockdown,
                    forced: false,
                    duration_ms: 0,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.poise + if state.was_hit { self.extra_poise } else { 0.0 },
                )));
            }
            Cue::ComboAid => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Knockdown,
                    forced: false,
                    duration_ms: 0,
                    from_battle: false,
                });
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::Controller,
                    amount: self.heal + self.heal_per_will * f64::from(view.runtime_will),
                    extra_ratio: self.extra_heal,
                    source: super::HitSkillKind::Combo,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltOathShield => {
                fx.emit(WorldEffect::Shield {
                    amount: f64::from(view.max_hp) * self.shield_ratio,
                    duration_ms: self.shield_ms,
                    attack: self.p5_shield_atk,
                    target: super::ShieldTarget::Team,
                });
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    25.0,
                );
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }
}
