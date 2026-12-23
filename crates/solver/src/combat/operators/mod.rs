mod builder;
mod effects;
mod helpers;
mod types;

pub(crate) use self::builder::*;
pub(crate) use self::effects::*;
pub(crate) use self::helpers::*;
pub(crate) use self::types::*;
pub use self::types::{BuffTarget, ElemFilter};

use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, HudBadgeSpec};

pub(crate) trait OperatorKit: Sized {
    const OP: OperatorId;
    type State: Clone + std::fmt::Debug + PartialEq + Eq + std::hash::Hash;
    type Cue: Copy + Clone + std::fmt::Debug + PartialEq + Eq + std::hash::Hash;

    fn team_panel_aura(_view: AuraSourceView<'_>) -> Option<TeamPanelAura> {
        None
    }

    fn modify_panel(_view: SelfPanelView<'_>, _accum: &mut PanelAccum) {}

    fn stances() -> &'static [StanceSpec] {
        &[]
    }

    fn compile(view: CompileView) -> Self;

    fn accepts_team_sp_convert(&self) -> bool {
        true
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile::default()
    }

    fn combo_trigger(&self) -> ComboTriggerKind;

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec;

    fn incoming_modifiers(
        &self,
        _state: &Self::State,
        _now: u64,
        _is_recipient: bool,
        _modifiers: &mut IncomingModifiers,
    ) {
    }

    fn initial_state(&self, start: StartView) -> Self::State;

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        _now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        std::hash::Hash::hash(state, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    );

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    );

    /// Synchronous listeners update ongoing effects before the next hit in a cue.
    fn reacts_immediately(&self, _fact: &CombatFact) -> bool {
        false
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        _fact: &CombatFact,
        _view: WorldView<'_>,
        _fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
    }

    fn hud_badges(&self, _state: &Self::State, _view: WorldView<'_>, _out: &mut Vec<HudBadgeSpec>) {
    }

    fn derived_policies(&self, _view: TeamStaticView, _out: &mut Vec<DerivedPolicyMeta>) {}

    fn extra_palette_moves(&self, _view: TeamStaticView, _out: &mut Vec<PaletteExtraMove>) {}
}

include!("registry_gen.rs");
