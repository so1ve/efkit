mod candidates;
pub mod consumables;
mod hill_climb;
mod sensitivity;
mod squad_template;

pub use self::candidates::{
    EQUIP_VEC_DIMS, EquipTupleQuery, PieceAxis, SlotChargeEnvelope, SlotEquipUniverse,
    count_charge_pieces, enumerate_equip_tuples_for_suit, enumerate_weapon_candidates,
    fallback_weapon_for_operator, loadout_satisfies_weapon_copy_limits, locked_weapon_counts,
    panel_satisfies_suit_constraint, panel_satisfies_suit_lock,
};
pub use self::hill_climb::{HillClimbCtx, hill_climb_equips_exact};
pub use self::sensitivity::{ShortlistQuery, rank_stat_potions, score_panel_with_sensitivity};
pub use self::squad_template::{PreCompiledSquadTemplate, UltimateChargeProfile};

pub(crate) use candidates::weapon_has_wisd_will_threshold;
