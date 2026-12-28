use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, EnergySourceTag,
    FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry, MovePresentation, OperatorId,
    OperatorKit, PhysAnomalyKind, ScenarioRequirements, ScopedEffectEmitter, StartView,
    TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub slash_stacks: u8,
    pub slash_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleUppercut,
    ComboRiver,
    UltFlurry(bool),
    UltFinisher,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    slash_atk_per_stack: f64,
    interrupt_poise: f64,
    airborne_ms: u64,
    ult_poise: [f64; 2],
    ult_cd_ms: u64,
    ult_flurry_mult: f64,
    ult_final_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ChenQianyu;
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: super::SelfPanelView<'_>, panel: &mut super::PanelAccum) {
        if view.potential >= 1 {
            panel.low_hp_dmg_bonus += 0.20;
        }
    }

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let slash_atk = view.talent_val(0, "atk", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 3.8),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.7),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            slash_atk_per_stack: slash_atk,
            interrupt_poise: view.talent_val(1, "poise", 0.0),
            airborne_ms: (bbb["airborne_initial"] * 1000.0) as u64,
            ult_poise: [ubb["poise_start"], ubb["poise_final"]],
            ult_cd_ms: view.ult_cd_ms(),
            ult_flurry_mult: bb_val(&ubb, "atk_scale1", 0.81),
            ult_final_mult: bb_val(&ubb, "atk_scale2", 10.23),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetArmorBreak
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
        use std::hash::Hash;
        let live_stacks = if state.slash_expires_ms > now_ms {
            state.slash_stacks
        } else {
            0
        };
        live_stacks.hash(hasher);
        hash_remain_bucket(state.slash_expires_ms, now_ms, hasher);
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
            760,
            Cue::BattleUppercut,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(self.combo_trigger(), 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboRiver,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            960,
            [
                (240, Cue::UltFlurry(true)),
                (315, Cue::UltFlurry(false)),
                (390, Cue::UltFlurry(false)),
                (465, Cue::UltFlurry(false)),
                (540, Cue::UltFlurry(false)),
                (615, Cue::UltFlurry(false)),
                (700, Cue::UltFinisher),
            ],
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
                visual_tag: "airborne",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle("launch_stack_break")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("followup_stack_break")
            },
            FormId::ULTIMATE => MovePresentation::ultimate("seven_slash_burst"),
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
            Cue::BattleUppercut => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: self.airborne_ms,
                    forced: false,
                    from_battle: true,
                });
                let hit = HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                );
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboRiver => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                    forced: false,
                    from_battle: false,
                });
                let hit = HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    0.0,
                );
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltFlurry(first) => {
                let hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_flurry_mult,
                    HitSkillKind::Ultimate,
                    "chen_qianyu_ult_flurry",
                    if first { self.ult_poise[0] } else { 0.0 },
                );
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::UltFinisher => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_final_mult,
                    HitSkillKind::Ultimate,
                    "chen_qianyu_ult_final",
                    self.ult_poise[1],
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
        if view.target_charging
            && view.target_break_stacks > 0
            && matches!(cue, Cue::BattleUppercut | Cue::ComboRiver)
            && self.interrupt_poise > 0.0
        {
            fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Physical,
                0.0,
                HitSkillKind::Other,
                "interrupt",
                self.interrupt_poise,
            )));
        }
        self.stack_slash(state, view.combat_ms, view.target_count, fx);
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::PhysAnomalyApplied {
            kind: PhysAnomalyKind::Break,
            new_break_stacks,
            ..
        } = *fact
            && new_break_stacks > 0
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::TargetArmorBreak,
                dur_combat_ms: 4000,
                consumed_stacks: new_break_stacks,
                elem: None,
            });
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.slash_stacks > 0 && state.slash_expires_ms > view.combat_ms {
            let rem = (state.slash_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "chen_qianyu_edge".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(state.slash_stacks),
                max_stacks: Some(5),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(10.0),
                value: None,
            });
        }
    }
}

impl Kit {
    fn stack_slash(
        &self,
        state: &mut State,
        now_ms: u64,
        hit_targets: u8,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if self.slash_atk_per_stack <= 0.0 {
            return;
        }
        let add = hit_targets.max(1);
        state.slash_stacks = if state.slash_expires_ms > now_ms {
            state.slash_stacks.saturating_add(add).min(5)
        } else {
            add.min(5)
        };
        state.slash_expires_ms = now_ms + 10_000;
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk(
            "chen_qianyu_slashing_edge_atk",
            self.slash_atk_per_stack * (state.slash_stacks as f64),
            10_000,
        )));
    }
}
