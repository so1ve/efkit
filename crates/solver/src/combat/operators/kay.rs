use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, PaletteExtraMove, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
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
    UltHammer,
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
    ult_mult: f64,
    ult_atb: f64,
    food_atb: f64,
    honey_icd_ms: u64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Kay;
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

        let base_team_up = view.talent_val(0, "atk_up", 0.0);
        let honey_cd_sec = view.talent_val(1, "cd", 20.0);

        Self {
            attack_chain: view.standard_attack_chain(atk_elem),
            battle_base_mult: bb_val(&bbb, "atk_scale_display", 3.0),
            battle_per_weapon_mult: bb_val(&bbb, "atk_scale_per_weapon", 1.0),
            burn_dur_ms: (bb_val(&bbb, "duration_burning", 5.0) * 1000.0).round() as u64,
            team_buff_per_stack: base_team_up + if view.potential >= 1 { 0.02 } else { 0.0 },
            team_buff_dur_ms: if view.potential >= 1 { 25_000 } else { 15_000 },
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 0.7),
            combo_atb: bb_val(&cbb, "atb", 12.0),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 1.6)
                + bb_val(&ubb, "atk_scale_2", 2.0)
                + bb_val(&ubb, "atk_scale_3", 2.4),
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

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
        let recallable = (state.hot_nature + state.weapons_on_field).min(3);
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            340,
            920,
            Cue::BattleRecallSmash,
            view.sp_block(100_000),
        );
        if recallable >= 3 {
            battle.cue_hint_key = "recall_weapons_burning";
            battle.visual_tag = "burning";
            battle.elem_hint = Some(Elem::Fire);
        } else {
            battle.cue_hint_key = "recall_weapons_natural";
            battle.visual_tag = "inflict";
            battle.elem_hint = Some(Elem::Natural);
        }
        out.push(battle);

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
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboThrow,
            combo_block,
        );
        combo.cue_hint_key = "throw_weapon_sp";
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1350,
            960,
            [(340, Cue::UltHammer)],
            view.ult_block(),
        );
        ult.cue_hint_key = "hammer_sp_gain";
        out.push(ult);

        let pickup_block = if state.weapons_on_field == 0 && state.food_on_field == 0 {
            Some(MoveBlock::NeedsPriorState {
                key: "kay_ground_pickup",
            })
        } else if !view.is_controlled() && view.my_actor_busy_remain_ms > 0 {
            Some(MoveBlock::ActorBusy {
                remain_combat_ms: view.my_actor_busy_remain_ms,
            })
        } else {
            None
        };
        let mut pickup = MoveDescriptor::battle(
            "pickup",
            "kay_pickup",
            0,
            160,
            320,
            Cue::PickupItems,
            pickup_block,
        );
        pickup.action = InstructionActionKind::Pickup;
        pickup.icon_kind = "attack";
        pickup.can_off_field = true;
        pickup.preserves_controller_chain = false;
        pickup.cue_hint_key = "pickup_sp_gain";
        pickup.derived_policy_key = Some("kay_pickup");
        pickup.ergonomics_cost = 24;
        out.push(pickup);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleRecallSmash => {
                if state.weapons_on_field > 0 {
                    state.hot_nature = (state.hot_nature + state.weapons_on_field).min(3);
                    state.weapons_on_field = 0;
                }
                state.weapons_held = 3;
                let w_cnt = state.hot_nature.min(3);
                state.hot_nature = 0;

                if w_cnt > 0 && self.team_buff_per_stack > 0.0 {
                    self.emit_arsenal_buff(w_cnt, fx);
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: true,
                    scope: TargetScope::Aoe,
                });
                if w_cnt >= 3 {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Burning,
                        dur_ms: self.burn_dur_ms,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: true,
                        scope: TargetScope::Aoe,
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
                    dur_ms: 10_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                    scope: TargetScope::Single,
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
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHammer => {
                state.food_on_field = (state.food_on_field + 2).min(4);
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: false,
                    scope: TargetScope::Aoe,
                });
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.hit_segments = 3;
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.ult_atb * 1000.0).round() as i64,
                });
            }
            Cue::PickupItems => {
                if state.weapons_on_field > 0 {
                    let picked = state.weapons_on_field;
                    state.weapons_on_field = 0;
                    state.weapons_held = (state.weapons_held + picked).min(3);
                    state.hot_nature = (state.hot_nature + picked).min(3);
                    if self.team_buff_per_stack > 0.0 {
                        self.emit_arsenal_buff(state.hot_nature, fx);
                    }
                }
                if state.food_on_field > 0 {
                    let food = state.food_on_field;
                    state.food_on_field = 0;
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: ((food as f64) * self.food_atb * 1000.0).round() as i64,
                    });
                    for _ in 0..food {
                        fx.emit(WorldEffect::TriggerHealProc {
                            is_combo: false,
                            target_controller_only: true,
                        });
                    }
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
            CombatFact::TargetStaggered if view.combat_ms >= state.honey_cd_ready_ms => {
                state.food_on_field = (state.food_on_field + 1).min(4);
                state.honey_cd_ready_ms = view.combat_ms + self.honey_icd_ms;
            }
            _ => {}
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
    fn emit_arsenal_buff(&self, stacks: u8, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let v = self.team_buff_per_stack * (stacks.min(3) as f64);
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_dmg("kay_team_spell_dmg",
            ElemFilter::AllSpell,
            v,
            self.team_buff_dur_ms,
        )));
    }
}
