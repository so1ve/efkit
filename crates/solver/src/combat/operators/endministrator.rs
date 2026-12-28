use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttachmentConsumeOn, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry, MovePresentation, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView,
    TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleCrush,
    ComboCrystal,
    UltBombard,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_ally_break_mult: f64,
    combo_usp: f64,
    crystal_break_atk: f64,
    crystal_duration_ms: u64,
    crystal_taken: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_crystal_bonus_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Endministrator;
    const SELF_REACTION_FORMS: u16 = FormId::BATTLE.local_bit();
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let atk_up = view.talent_val(0, "atk_up", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 3.5),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.0),
            combo_ally_break_mult: bb_val(&cbb, "atk_scale_trigger", 4.0),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            crystal_break_atk: atk_up,
            crystal_duration_ms: (bb_val(&cbb, "duration", 5.0) * 1000.0).round() as u64,
            crystal_taken: view.talent_val(1, "dmg", 0.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 8.0),
            ult_crystal_bonus_mult: bb_val(&ubb, "originum_ult_break_scale", 6.0),
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::AllyComboHit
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
        let battle =
            MoveEntry::battle(100_000, 300, 840, Cue::BattleCrush, view.sp_block(100_000));

        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::AllyComboHit, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            700,
            Cue::ComboCrystal,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            900,
            [(340, Cue::UltBombard)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let has_crystal = view.has_target_attachment("originium_crystal");
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "crush",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle(if has_crystal {
                    "shatter_crystal_crush"
                } else {
                    "crush_break"
                })
            },
            FormId::COMBO => MovePresentation::combo("seal_crystal"),
            FormId::ULTIMATE => MovePresentation::ultimate("shatter_crystal_burst"),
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
            Cue::BattleCrush => {
                if view.has_target_attachment("originium_crystal") {
                    self.emit_crystal_break_atk(fx);
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Physical,
                        self.combo_ally_break_mult,
                        HitSkillKind::Combo,
                        "endministrator_crystal_shatter",
                        0.0,
                    )));
                    if self.potential >= 1 {
                        fx.emit(WorldEffect::RefundCastSp { sp_milli: 50_000 });
                    }
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboCrystal => {
                fx.emit(WorldEffect::AttachToTarget {
                    key: "originium_crystal",
                    visual_tag: "originium_crystal",
                    consume_on: AttachmentConsumeOn::PhysAnomaly,
                    dur_combat_ms: self.crystal_duration_ms,
                    status_taken: Some((
                        super::ElemFilter::Exact(Elem::Physical),
                        self.crystal_taken,
                    )),
                    immobilizes: true,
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
            Cue::UltBombard => {
                let had_crystal = view.has_target_attachment("originium_crystal");
                if had_crystal {
                    self.emit_crystal_break_atk(fx);
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Physical,
                        self.ult_crystal_bonus_mult,
                        HitSkillKind::Ultimate,
                        "endministrator_crystal_shatter",
                        0.0,
                    )));
                    if self.potential >= 3 {
                        fx.emit(WorldEffect::GrantSelfEnergy {
                            amount_milli: 15_000,
                            source: EnergySourceTag::TalentFlat,
                        });
                    }
                }
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    25.0,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                if had_crystal {
                    fx.emit(WorldEffect::ConsumeTargetAttachment {
                        key: "originium_crystal",
                    });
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
        match *fact {
            CombatFact::AllyComboExecuted { source_slot } if source_slot != view.my_slot => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::AllyComboHit,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
                });
            }
            CombatFact::AttachmentConsumed {
                key: "originium_crystal",
                owner_slot,
                consumer_slot,
            } if owner_slot == view.my_slot && consumer_slot != view.my_slot => {
                self.emit_crystal_break_atk(fx);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_ally_break_mult,
                    HitSkillKind::Combo,
                    "endministrator_crystal_shatter",
                    0.0,
                )));
            }
            _ => {}
        }
    }

    fn hud_badges(&self, _state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if view.has_target_attachment("originium_crystal") {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "originium_crystal".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: Some(self.crystal_taken),
            });
        }
    }
}

impl Kit {
    fn emit_crystal_break_atk(&self, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        if self.crystal_break_atk <= 0.0 {
            return;
        }
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk(
            "endministrator_crystal_atk",
            self.crystal_break_atk,
            15_000,
        )));
        if self.potential >= 2 {
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::other_allies_atk(
                "endministrator_p2_others_atk",
                self.crystal_break_atk * 0.5,
                15_000,
            )));
        }
    }
}
