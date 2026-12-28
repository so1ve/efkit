use crate::combat::api::{ComboTriggerKind, DummyTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, CompileView, DefaultRoleClass, EnergySourceTag, FormId, HitOrder,
    HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId,
    OperatorKit, ScenarioRequirements, ScopedEffectEmitter, StartView, StateTags, StatusEffectKind,
    TeamStaticView, WorldEffect, WorldView,
};

const FORM_HEADBUTT: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    guard_end: u64,
    bonus_stacks: u8,
    blocks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleGuard,
    Block,
    Headbutt,
    ComboGift,
    UltPunish,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    guard_sp_return: f64,
    guard_usp: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    guard_ms: u64,
    extend_ms: u64,
    refund: i64,
    head: f64,
    head_poise: f64,
    shelter: [f64; 4],
    combo_poise: f64,
    heal: (f64, f64),
    snack: (f64, f64),
    guard_rate: f64,
    guard_cd: u64,
    regular: f64,
    special: f64,
    prob: f64,
    bonus: f64,
    max_stacks: u8,
    poise: [f64; 2],
    vuln: f64,
    vuln_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Purrchena;
    const DERIVED_FORMS: &'static [(FormId, &'static str)] =
        &[(FORM_HEADBUTT, "purrchena_headbutt")];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let head = view.bb(SkillSlotKey::Battle, 1);
        let usp_t1 = view.talent_val(0, "talent_1_usp", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            guard_sp_return: bbb["atb_return_1"],
            guard_usp: usp_t1,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: (cbb["atk_scale_boom"] + cbb["display_atk_scale_blackhole"]) / 3.0,
            combo_poise: cbb["poise"] / 3.0,
            heal: (cbb["heal_static_value"], cbb["heal_scale"]),
            snack: (cbb["heal_static_value_fish"], cbb["heal_scale_fish"]),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            guard_ms: (bbb["display_time_1"] * 1000.0) as u64,
            extend_ms: (bbb["display_time_2"] * 1000.0) as u64,
            refund: (bbb["atb_return_2"] * 1000.0) as i64,
            head: head["atk_scale"],
            head_poise: head["poise"],
            shelter: [
                "dmg_taken_down_1",
                "dmg_taken_down_2",
                "dmg_taken_down_3",
                "dmg_taken_down_4",
            ]
            .map(|k| bbb[k]),
            guard_rate: view.talent_val(1, "dmg_down", 0.0),
            guard_cd: (view.talent_val(1, "cd", 0.0) * 1000.0) as u64,
            regular: (ubb["atk_scale"] + ubb["display_atk_scale_blackhole"]) / 2.0,
            special: ubb["atk_scale_ult"],
            prob: ubb["prob"],
            bonus: view.talent_val(0, "talent1_prob_up", 0.0),
            max_stacks: view.talent_val(0, "talent_1_stack", 0.0) as u8,
            poise: [ubb["poise_1"] / 2.0, ubb["poise_2"]],
            vuln: ubb["rate_vul"],
            vuln_ms: (ubb["duration_vul"] * 1000.0) as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ENEMY_ATTACKS | ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveEnemyAttack
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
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
        let active = state.guard_end > view.combat_ms;
        let mut battle = MoveEntry::battle(
            100000,
            0,
            720,
            Cue::BattleGuard,
            if active {
                Some(MoveBlock::AlreadyInStance {
                    key: "purrchena_guard",
                })
            } else {
                view.sp_block(100000)
            },
        );
        battle.mv.tags.insert(StateTags::GUARDING);
        battle.counter = Some(Cue::Block);
        out.push(battle);
        let head = MoveEntry::battle(
            0,
            240,
            720,
            Cue::Headbutt,
            (!active).then_some(MoveBlock::NeedsPriorState {
                key: "purrchena_guard",
            }),
        )
        .with_form(FORM_HEADBUTT);

        out.push(head);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            700,
            Cue::ComboGift,
            if view.conditions.enemy_attacks {
                view.combo_prompt_block(self.combo_trigger(), 0)
            } else {
                Some(MoveBlock::DummyUnsupportedTrigger {
                    trigger: DummyTriggerKind::EnemyAttack,
                })
            },
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            860,
            [(300, Cue::UltPunish)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation::battle("open_shelter_sp"),
            FORM_HEADBUTT => MovePresentation {
                variant_key: Some("purrchena_headbutt"),
                followup_parent_action: Some(crate::combat::api::InstructionActionKind::Battle),
                elem_hint: Some(Elem::Natural),
                window_remain_ms: Some((state.guard_end.saturating_sub(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("battle"),
                ..MovePresentation::new("purrchena_headbutt", "battle_sub1", "free_followup")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("counter_stack_break")
            },
            FormId::ULTIMATE => MovePresentation::ultimate("gravity_strike"),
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
            Cue::BattleGuard => {
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.guard_sp_return * 1000.0).round() as i64,
                });
                state.guard_end = view.combat_ms + self.guard_ms;
                state.blocks = 0;
                fx.emit(WorldEffect::SetGuard {
                    until_ms: state.guard_end,
                });
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: StatusEffectKind::Shelter,
                });
                self.shelter(state, view, fx);
            }
            Cue::Block => {
                state.guard_end += self.extend_ms;
                fx.emit(WorldEffect::SetGuard {
                    until_ms: state.guard_end,
                });
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: self.refund,
                });
                if self.guard_usp > 0.0 {
                    state.bonus_stacks = (state.bonus_stacks + 1).min(self.max_stacks);
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.guard_usp * 1000.0) as i64,
                        source: EnergySourceTag::Battle,
                    });
                }
                self.shelter(state, view, fx);
            }
            Cue::Headbutt => {
                state.guard_end = 0;
                fx.emit(WorldEffect::SetGuard { until_ms: 0 });
                fx.emit(WorldEffect::RemoveBuff {
                    key: "purrchena_guard",
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.head,
                    HitSkillKind::Battle,
                    "purrchena_headbutt",
                    self.head_poise,
                )));
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Natural,
                    from_battle: true,
                    scope: super::TargetScope::PrimaryOnly,
                });
            }
            Cue::ComboGift => {
                let will = f64::from(view.runtime_will);
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::Team,
                    amount: self.heal.0 + self.heal.1 * will,
                    extra_ratio: 0.0,
                    source: super::HitSkillKind::Combo,
                });
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::Controller,
                    amount: (self.snack.0 + self.snack.1 * will) / 3.0,
                    extra_ratio: 0.0,
                    source: super::HitSkillKind::Combo,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    self.combo_poise,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0) as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltPunish => {
                // Each box has one outcome. Ordinary gifts share the remaining probability.
                let p = self.prob + self.bonus * f64::from(state.bonus_stacks);
                state.bonus_stacks = 0;
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    3.0 * ((1.0 - p) * self.regular + p * self.special),
                    HitSkillKind::Ultimate,
                    "ultimate",
                    3.0 * ((1.0 - p) * self.poise[0] + p * self.poise[1]),
                );
                hit.hit_segments = 3;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::ApplyBuff(super::BuffRequest::enemy_vuln(
                    "purrchena_special",
                    super::ElemFilter::AllSpell,
                    self.vuln * (1.0 - (1.0 - p).powi(3)),
                    self.vuln_ms,
                )));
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
        if let super::CombatFact::ControllerAttacked { blocked, .. } = *fact {
            if blocked && state.guard_end > view.combat_ms {
                state.blocks = (state.blocks + 1).min(3);
                self.shelter(state, view, fx);
            }
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: self.combo_trigger(),
                dur_combat_ms: 4000,
                consumed_stacks: 0,
                elem: None,
            });
        }
    }
    fn incoming_modifiers(
        &self,
        _state: &State,
        _now: u64,
        _recipient: bool,
        m: &mut super::IncomingModifiers,
    ) {
        if self.guard_rate > 0.0 {
            m.full_hp_guard = Some((self.guard_rate, self.guard_cd));
        }
    }
    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<super::PaletteExtraMove>) {
        out.push(super::PaletteExtraMove {
            action: crate::combat::api::InstructionActionKind::Battle,
            form_id: "purrchena_headbutt",
            variant_key: "purrchena_headbutt",
            cue_hint_key: "free_followup",
        });
    }
}

impl Kit {
    fn shelter(&self, state: &State, view: WorldView<'_>, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        fx.emit(WorldEffect::ApplyBuff(super::BuffRequest::new(
            "purrchena_guard",
            super::BuffTarget::AllAllies,
            super::BuffStat::Shelter,
            super::ElemFilter::All,
            self.shelter[usize::from(state.blocks)],
            state.guard_end - view.combat_ms,
        )));
    }
}
