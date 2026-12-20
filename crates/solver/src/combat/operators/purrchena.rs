use crate::combat::api::{Elem, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CompileView, CompiledSkillLabels, ContractList,
    DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder,
    LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TeamStaticView, WorldEffect,
    WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleGuard,
    ComboGift,
    UltPunish,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    guard_sp_return: f64,
    guard_usp: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Purrchena;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let usp_t1 = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("talent_1_usp"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            guard_sp_return: bb_val(&bbb, "atb_return_1", 20.0) + bb_val(&bbb, "atb_return_2", 20.0),
            guard_usp: usp_t1,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale_boom", 3.0)
                + bb_val(&cbb, "display_atk_scale_blackhole", 1.5),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 3.0) * 2.0 + bb_val(&ubb, "atk_scale_ult", 6.0) * 0.5,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            240,
            720,
            Cue::BattleGuard,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "展开庇护返技";
        out.push(battle);

        // Stationary dummy supplies no incoming enemy attack to trigger Purrche's defensive combo!
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            700,
            Cue::ComboGift,
            Some("静止靶无敌方攻击，点心还是“礼物”未触发"),
        );
        combo.cue_hint = "受击防反触发";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            860,
            [(300, Cue::UltPunish)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "重力场打击";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleGuard => {
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.guard_sp_return * 1000.0).round() as i64,
                });
                if self.guard_usp > 0.0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.guard_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                }
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "purrchena_shelter_marker",
                    label: "噗切娜庇护",
                    kind: BuffKind::SelfDmg,
                    elem_filter: ElemFilter::All,
                    value: 0.0,
                    dur_combat_ms: 6_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
            }
            Cue::ComboGift => {
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: true,
                    target_controller_only: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltPunish => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "purrchena_ult_marker",
                    label: "噗切娜震慑",
                    kind: BuffKind::SelfDmg,
                    elem_filter: ElemFilter::All,
                    value: 0.0,
                    dur_combat_ms: 5_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    25.0,
                );
                hit.hit_segments = 3;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        _out: &mut ContractList,
    ) {
    }
}
