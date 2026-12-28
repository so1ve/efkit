use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec, TargetStateReq};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, PhysAnomalyKind,
    ScenarioRequirements, ScopedEffectEmitter, StartView, TeamStaticView, WorldEffect, WorldView,
    hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub prep_charges: u8,
    pub prep_expires_ms: u64,
    pub p5_single_break_cd_until_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleWokToss,
    ComboHeavySlam,
    Launch,
    UltStirFry,
    Slam,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_airborne_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_crush_multi: f64,
    combo_usp: f64,
    potential: u8,
    crush_dmg_per_stack: f64,
    prep_max_charges: u8,
    prep_dur_ms: u64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_loop: f64,
    prep_refund_ms: u64,
    kill_buff: f64,
    kill_duration: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::DaPan;
    const SELF_REACTION_FORMS: u16 = FormId::COMBO.local_bit();
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let crush_step = view.talent_val(0, "dmg_up", 0.0);
        let prep_stacks = view.modified_talent(1, SkillSlotKey::Ultimate, "talent_1_stack") as u8;
        let prep_dur_ms =
            (view.modified_talent(1, SkillSlotKey::Ultimate, "talent_1_duration") * 1000.0) as u64;
        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "display_atk_scale", 3.0),
            battle_airborne_ms: (bb_val(&bbb, "airborne_duration", 1.8) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 6.5),
            combo_crush_multi: bb_val(&cbb, "crush_multi", 1.2),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            potential: view.potential,
            crush_dmg_per_stack: crush_step,
            prep_max_charges: prep_stacks,
            prep_dur_ms,
            ult_cd_ms: view.ult_cd_ms(),
            ult_loop: ubb["atk_scale_loop"],
            kill_buff: bb_val(&ubb, "potential_1_dmg_up", 0.0),
            kill_duration: (bb_val(&ubb, "potential_1_duration", 0.0) * 1000.0) as u64,
            prep_refund_ms: (view.combo_base_cd_ms() as f64
                * view.talent_val(1, "talent_1_cd_reduce", 0.0))
            .round() as u64,
            ult_mult: bb_val(&ubb, "atk_scale_end", 4.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ALLOW_TARGET_KILL | ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetMaxArmorBreak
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
        let live_prep = if state.prep_expires_ms > now_ms {
            state.prep_charges
        } else {
            0
        };
        live_prep.hash(hasher);
        hash_remain_bucket(state.prep_expires_ms, now_ms, hasher);
        hash_remain_bucket(state.p5_single_break_cd_until_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            300,
            860,
            Cue::BattleWokToss,
            view.sp_block(100_000),
        ));

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if view.target_break_stacks < 4 {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::ArmorBreak,
                min_stacks: Some(4),
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::TargetMaxArmorBreak,
            })
        } else {
            None
        };
        let combo =
            MoveEntry::combo(self.combo_cd_ms, 300, 820, Cue::ComboHeavySlam, combo_block);

        out.push(combo);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            1020,
            [
                (100, Cue::Launch),
                (200, Cue::UltStirFry),
                (300, Cue::UltStirFry),
                (400, Cue::UltStirFry),
                (500, Cue::UltStirFry),
                (600, Cue::UltStirFry),
                (700, Cue::UltStirFry),
                (900, Cue::Slam),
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
                visual_tag: "crush",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("crush_consume_break")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::ultimate("stack_2_break")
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
            Cue::BattleWokToss => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: self.battle_airborne_ms,
                    forced: false,
                    from_battle: true,
                });

                if self.potential >= 5
                    && view.target_count == 1
                    && view.combat_ms >= state.p5_single_break_cd_until_ms
                {
                    state.p5_single_break_cd_until_ms = view.combat_ms + 45_000;
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: true,
                        crush_mult_scale: 1.0,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboHeavySlam => {
                if state.prep_charges > 0 && state.prep_expires_ms > view.combat_ms {
                    state.prep_charges -= 1;
                    fx.emit(WorldEffect::ReduceSelfComboCd {
                        amount_ms: self.prep_refund_ms,
                    });
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: false,
                    crush_mult_scale: self.combo_crush_multi,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    15.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::Launch => fx.emit(WorldEffect::PhysicalControl {
                kind: super::PhysicalControl::Launch,
                forced: true,
                duration_ms: 800,
                from_battle: false,
            }),
            Cue::UltStirFry => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Physical,
                self.ult_loop,
                HitSkillKind::Ultimate,
                "ultimate",
                0.0,
            ))),
            Cue::Slam => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Knockdown,
                    forced: true,
                    duration_ms: 0,
                    from_battle: false,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                if view.conditions.allow_target_kill && self.kill_buff > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_dmg(
                        "da_pan_kill",
                        ElemFilter::Exact(Elem::Physical),
                        self.kill_buff,
                        self.kill_duration,
                    )));
                }
                if self.prep_max_charges > 0 {
                    let gained = view.target_count.max(1);
                    let cur = if state.prep_expires_ms > view.combat_ms {
                        state.prep_charges
                    } else {
                        0
                    };
                    state.prep_charges = cur.saturating_add(gained).min(self.prep_max_charges);
                    state.prep_expires_ms = view.combat_ms + self.prep_dur_ms;
                }
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::PhysAnomalyApplied {
            source_slot,
            kind,
            new_break_stacks,
            consumed_break_stacks,
            ..
        } = *fact
        {
            if kind == PhysAnomalyKind::Break && new_break_stacks >= 4 {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::TargetMaxArmorBreak,
                    dur_combat_ms: 4000,
                    consumed_stacks: new_break_stacks,
                    elem: Some(Elem::Physical),
                });
            }
            if source_slot == view.my_slot
                && consumed_break_stacks > 0
                && self.crush_dmg_per_stack > 0.0
            {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_dmg(
                    "da_pan_crush_phys",
                    ElemFilter::Exact(Elem::Physical),
                    self.crush_dmg_per_stack * (consumed_break_stacks.min(4) as f64),
                    10_000,
                )));
            }
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.prep_charges > 0 && state.prep_expires_ms > view.combat_ms {
            let rem = (state.prep_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "da_pan_prep".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: Some(state.prep_charges),
                max_stacks: Some(self.prep_max_charges.max(1)),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.prep_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }
}
