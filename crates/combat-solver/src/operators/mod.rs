mod builder;
mod effects;
mod helpers;
mod types;

pub(crate) use self::builder::*;
pub(crate) use self::effects::*;
pub(crate) use self::helpers::*;
pub(crate) use self::types::*;
pub use self::types::{ActionButton, FormId, SimCommand, WaitTarget};

use crate::api::{ComboTriggerKind, DerivedPolicyMeta, HudBadgeSpec, ResolvedRole};

pub(crate) trait OperatorKit: Sized {
    const OP: OperatorId;
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[];
    const FORM_ALIASES: &'static [(FormId, &'static [&'static str])] = &[];
    /// Forms that spend a shared reaction for the caster's own payoff.
    const SELF_REACTION_FORMS: u16 = 0;

    const FORM_POLICIES: &'static [(FormId, DerivedPolicyFormMeta)] = &[];

    fn form_policy(
        &self,
        _state: &Self::State,
        _now: u64,
        form: FormId,
    ) -> Option<DerivedPolicyFormMeta> {
        Self::FORM_POLICIES
            .iter()
            .find_map(|&(id, meta)| (id == form).then_some(meta))
    }

    fn derived_form(&self, key: &str) -> Option<FormId> {
        Self::DERIVED_FORMS
            .iter()
            .find_map(|&(id, name)| (name == key).then_some(id))
            .or_else(|| {
                Self::FORM_ALIASES
                    .iter()
                    .find_map(|&(id, aliases)| aliases.contains(&key).then_some(id))
            })
    }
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

    fn default_role_class(&self, _view: TeamStaticView) -> ResolvedRole {
        ResolvedRole::SubCore
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile::default()
    }

    fn combo_trigger(&self) -> ComboTriggerKind;

    fn attack_chain_spec(&self, state: &Self::State, now_ms: u64) -> AttackChainSpec;

    fn controller_final_strike_effects(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
    ) -> FinalStrikeCapability {
        FinalStrikeCapability::empty()
    }

    fn state_tags(&self, _state: &Self::State, _now_ms: u64) -> StateTags {
        StateTags::empty()
    }

    fn active_stance_until_ms(&self, _state: &Self::State, _now_ms: u64) -> Option<u64> {
        None
    }

    fn stance_block_key(&self, _state: &Self::State, _now_ms: u64) -> Option<&'static str> {
        None
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::empty()
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation;

    fn incoming_modifiers(
        &self,
        _state: &Self::State,
        _now: u64,
        _is_recipient: bool,
        _modifiers: &mut IncomingModifiers,
    ) {
    }

    fn hit_modifiers(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        _hit: &HitOrder,
    ) -> HitModifiers {
        HitModifiers::default()
    }

    fn initial_state(&self, start: StartView) -> Self::State;

    fn initial_combo_opportunity(
        &self,
        _state: &Self::State,
        _start: StartView,
    ) -> Option<(ComboTriggerKind, u64, u8, Option<crate::api::Elem>)> {
        None
    }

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

impl CompiledKitEnum {
    #[inline]
    pub fn has_derived_forms(&self) -> bool {
        !self.derived_forms().is_empty()
    }

    pub fn form_key(&self, form: FormId) -> &'static str {
        match form {
            FormId::BATTLE => "battle",
            FormId::COMBO => "combo",
            FormId::ULTIMATE => "ult",
            FormId::PLUNGE => "plunge",
            FormId::PICKUP => "pickup",
            _ => self
                .derived_forms()
                .iter()
                .find_map(|&(id, key)| (id == form).then_some(key))
                .expect("kit must name each derived form"),
        }
    }
}
