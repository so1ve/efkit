use crate::combat::api::{
    ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder,
    MoveBlock, MoveEntry, MovePresentation, OperatorId, OperatorKit,
    PaletteExtraMove, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect,
    WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub weapons_held: u8,
    pub weapons_on_field: u8,
    pub hot_nature: u8,
    pub food_on_field: u8,
    pub honey_cd_ready_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleRecallSmash,
    ComboThrow,
    UltHammer(u8),
    PickupItems,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_base_mult: f64,
    battle_per_weapon_mult: f64,
    burn_dur_ms: u64,
    team_buff_per_stack: f64,
    team_buff_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: [f64; 3],
    heal: f64,
    heal_scale: f64,
    ult_atb: f64,
    food_atb: f64,
    honey_icd_ms: u64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Kay;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FormId::PICKUP,
        super::DerivedPolicyFormMeta::start("kay_pickup"),
    )];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let atk_elem = if view.op.skills.attack.deals_phys {
            Elem::Physical
        } else {
            Elem::Natural
        };
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let base_team_up = view.modified_talent(0, SkillSlotKey::Battle, "atk_up");
        let honey_cd_sec = view.talent_val(1, "cd", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(atk_elem),
            battle_base_mult: bb_val(&bbb, "atk_scale_display", 3.0),
            battle_per_weapon_mult: bb_val(&bbb, "atk_scale_per_weapon", 1.0),
            burn_dur_ms: (bb_val(&bbb, "duration_burning", 5.0) * 1000.0).round() as u64,
            team_buff_per_stack: base_team_up,
            team_buff_dur_ms: (view.modified_talent(0, SkillSlotKey::Battle, "duration") * 1000.0)
                as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 0.7),
            combo_atb: bb_val(&cbb, "atb", 12.0),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: [ubb["atk_scale"], ubb["atk_scale_2"], ubb["atk_scale_3"]],
            heal: ubb["heal_base"],
            heal_scale: ubb["heal_sub_multi"],
            ult_atb: bb_val(&ubb, "atb", 30.0),
            food_atb: bb_val(&ubb, "atb_food", 10.0),
            honey_icd_ms: (honey_cd_sec * 1000.0).round() as u64,
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            can_flex_to_core: true,
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::NaturalInflictOrSpellBurstWithWeapon
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State {
            weapons_held: 3,
            weapons_on_field: 0,
            hot_nature: u8::from(self.potential >= 1),
            food_on_field: 0,
            honey_cd_ready_ms: 0,
        }
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        state.weapons_held.hash(hasher);
        state.weapons_on_field.hash(hasher);
        state.hot_nature.hash(hasher);
        state.food_on_field.hash(hasher);
        hash_remain_bucket(state.honey_cd_ready_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            340,
            920,
            Cue::BattleRecallSmash,
            view.sp_block(100_000),
        ));

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if state.weapons_held == 0 {
            Some(MoveBlock::NeedsPriorState {
                key: "kay_held_weapon",
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::NaturalInflictOrSpellBurstWithWeapon,
            })
        } else {
            None
        };
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboThrow,
            combo_block,
        ));

        let ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            960,
            [
                (200, Cue::UltHammer(0)),
                (460, Cue::UltHammer(1)),
                (760, Cue::UltHammer(2)),
            ],
            view.ult_block(),
        );

        out.push(ult);

        let pickup_block = if state.weapons_on_field == 0 && state.food_on_field == 0 {
            Some(MoveBlock::NeedsPriorState {
                key: "kay_ground_pickup",
            })
        } else {
            None
        };
        let pickup = MoveEntry::pickup(Cue::PickupItems, pickup_block);


        out.push(pickup);
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let recallable = (state.hot_nature + state.weapons_on_field).min(3);
        match form {
            FormId::BATTLE => {
                if recallable >= 3 {
                    MovePresentation {
                        visual_tag: "burning",
                        elem_hint: Some(Elem::Fire),
                        ..MovePresentation::battle("recall_weapons_burning")
                    }
                } else {
                    MovePresentation {
                        visual_tag: "inflict",
                        elem_hint: Some(Elem::Natural),
                        ..MovePresentation::battle("recall_weapons_natural")
                    }
                }
            }
            FormId::COMBO => MovePresentation::combo("throw_weapon_sp"),
            FormId::ULTIMATE => MovePresentation::ultimate("hammer_sp_gain"),
            FormId::PICKUP => MovePresentation {
                variant_key: Some("kay_pickup"),
                ..MovePresentation::new("kay_pickup", "attack", "pickup_sp_gain")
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
            Cue::BattleRecallSmash => {
                self.recover(state, state.weapons_on_field, fx);
                let w_cnt = std::mem::take(&mut state.hot_nature);
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Natural,
                    from_battle: true,
                    scope: TargetScope::AllTargets,
                });
                if w_cnt >= 3 {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Burning,
                        duration: Some(self.burn_dur_ms),
                        enh_rate: 1.0,
                        level: 1,
                        from_battle: true,
                        scope: TargetScope::AllTargets,
                    });
                }
                let mult = self.battle_base_mult + self.battle_per_weapon_mult * (w_cnt as f64);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboThrow => {
                state.weapons_held = state.weapons_held.saturating_sub(1);
                state.weapons_on_field = (state.weapons_on_field + 1).min(3);
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::NaturalBurst,
                    duration: None,
                    enh_rate: 1.0,
                    level: 1,
                    from_battle: false,
                    scope: TargetScope::PrimaryOnly,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHammer(i) => {
                let last = i == 2;
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult[i as usize],
                    HitSkillKind::Ultimate,
                    "ultimate",
                    if last { 20.0 } else { 0.0 },
                );
                hit.is_anchor_payoff = last;
                hit.finishes_ultimate = last;
                fx.emit(WorldEffect::DealHit(hit));
                if !last {
                    return;
                }
                state.food_on_field = (state.food_on_field + 2).min(4);
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Natural,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });

                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.ult_atb * 1000.0).round() as i64,
                });
            }
            Cue::PickupItems => {
                if state.weapons_on_field > 0 {
                    self.recover(state, 1, fx);
                } else if state.food_on_field > 0 {
                    state.food_on_field -= 1;
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.food_atb * 1000.0).round() as i64,
                    });
                    fx.emit(WorldEffect::Heal {
                        target: super::HealTarget::Controller,
                        amount: self.heal + self.heal_scale * f64::from(view.runtime_agi),
                        extra_ratio: 0.0,
                        source: super::HitSkillKind::Other,
                    });
                }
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
            CombatFact::ArtsInflictionApplied {
                elem: Elem::Natural,
                ..
            }
            | CombatFact::SpellBurstTriggered { .. }
            | CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::NaturalBurst,
                ..
            } => {
                if state.weapons_held > 0 {
                    fx.emit(WorldEffect::OpenComboOpportunity {
                        trigger: ComboTriggerKind::NaturalInflictOrSpellBurstWithWeapon,
                        dur_combat_ms: 4000,
                        consumed_stacks: 1,
                        elem: Some(Elem::Natural),
                    });
                }
            }
            CombatFact::TargetStaggered | CombatFact::StaggerNodeReached
                if self.honey_icd_ms > 0 && view.combat_ms >= state.honey_cd_ready_ms =>
            {
                state.food_on_field = (state.food_on_field + 1).min(4);
                state.honey_cd_ready_ms = view.combat_ms + self.honey_icd_ms;
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        out.push(HudBadgeSpec {
            slot: view.my_slot,
            operator_id: Self::OP.as_char_id().to_string(),
            element: Elem::Natural,
            badge_key: "kay_weapons".to_string(),
            icon_slot: "combo".to_string(),
            stacks: Some(state.weapons_held),
            max_stacks: Some(3),
            secondary_stacks: Some(state.hot_nature),
            remain_sec: None,
            total_sec: None,
            value: None,
        });
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "kay_pickup".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Pickup,
            form_id: "pickup",
            variant_key: "kay_pickup",
            cue_hint_key: "pickup_sp_gain",
        });
    }
}

impl Kit {
    fn recover(&self, state: &mut State, count: u8, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        state.weapons_on_field -= count;
        state.weapons_held += count;
        state.hot_nature = (state.hot_nature + count).min(3);
        if self.team_buff_per_stack <= 0.0 {
            return;
        }
        for _ in 0..count {
            for (key, filter) in [
                ("kay_team_spell_dmg", ElemFilter::AllSpell),
                ("kay_team_natural_dmg", ElemFilter::Exact(Elem::Natural)),
            ] {
                fx.emit(WorldEffect::ApplyBuff(
                    BuffRequest::team_dmg(
                        key,
                        filter,
                        self.team_buff_per_stack,
                        self.team_buff_dur_ms,
                    )
                    .with_stack_mode(super::BuffStackMode::OwnerStack { max_stacks: 3 }),
                ));
            }
        }
    }
}
