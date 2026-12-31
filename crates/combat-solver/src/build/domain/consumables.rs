use crate::api::Elem;
use crate::catalog::{CATALOG, CatalogPrebattlePotion, CatalogTacticalItem};

pub fn is_stat_potion(potion: &CatalogPrebattlePotion) -> bool {
    potion.ult_charge_eff == 0.0 && potion.combo_cd_mult == 1.0
}

fn dominates<const N: usize>(a: &[f64; N], b: &[f64; N], wins_tie: bool) -> bool {
    a.iter().zip(b).all(|(a, b)| a >= b) && (wins_tie || a.iter().zip(b).any(|(a, b)| a > b))
}

fn tactical_key(item: &CatalogTacticalItem) -> (bool, bool, &str) {
    (item.is_team, item.id.ends_with("_spc"), &item.id)
}

fn tactical_stats(item: &CatalogTacticalItem) -> [f64; 7] {
    [
        item.energy_ratio,
        f64::from(item.charges),
        item.energy_ratio * f64::from(item.charges),
        -f64::from(item.cast_time_ms),
        -f64::from(item.cooldown_ms),
        -f64::from(item.recover_time_ms),
        item.threshold_ratio,
    ]
}

pub fn enumerate_tactical_item_candidates(accepts_sp_convert: bool) -> Vec<Option<&'static str>> {
    let mut candidates = vec![None];
    if accepts_sp_convert {
        let items: Vec<&CatalogTacticalItem> = CATALOG
            .raw
            .tactical_items
            .iter()
            .filter(|item| item.is_energy_item())
            .collect();
        let mut frontier: Vec<_> = items
            .iter()
            .copied()
            .filter(|item| {
                let stats = tactical_stats(item);
                !items.iter().any(|other| {
                    other.is_team == item.is_team
                        && dominates(
                            &tactical_stats(other),
                            &stats,
                            tactical_key(other) < tactical_key(item),
                        )
                })
            })
            .collect();
        frontier.sort_by_key(|item| tactical_key(item));
        candidates.extend(frontier.into_iter().map(|item| Some(item.id.as_str())));
    }
    candidates
}

fn potion_non_charge_stats(potion: &CatalogPrebattlePotion, elem: Elem) -> [f64; 8] {
    [
        potion.atk_pct,
        potion.flat_atk,
        potion.all_dmg_bonus,
        if elem == Elem::Physical {
            potion.phys_dmg_bonus
        } else {
            0.0
        },
        potion.crit_rate,
        1.0 - potion.combo_cd_mult,
        potion.all_attrs,
        potion.def_pct,
    ]
}

// `ult_charge_eff` is non-monotonic when low-energy-threshold tactical items are
// active: higher charge efficiency can push energy past the trigger threshold
// early and prevent an additional trigger, lowering total energy. A potion may
// therefore only dominate another potion with the same `ult_charge_eff`.
fn potion_dominates(
    other: &CatalogPrebattlePotion,
    potion: &CatalogPrebattlePotion,
    elem: Elem,
) -> bool {
    (other.ult_charge_eff - potion.ult_charge_eff).abs() <= 1e-9
        && dominates(
            &potion_non_charge_stats(other, elem),
            &potion_non_charge_stats(potion, elem),
            other.id < potion.id,
        )
}

pub fn enumerate_prebattle_potion_candidates(elem: Elem) -> Vec<Option<&'static str>> {
    let potions = &CATALOG.raw.prebattle_potions;
    let mut frontier: Vec<_> = potions
        .iter()
        .filter(|potion| {
            let has_effect = potion.ult_charge_eff != 0.0
                || potion_non_charge_stats(potion, elem)
                    .iter()
                    .any(|&v| v != 0.0);
            has_effect
                && !potions
                    .iter()
                    .any(|other| potion_dominates(other, potion, elem))
        })
        .collect();
    frontier.sort_by_key(|potion| &potion.id);
    std::iter::once(None)
        .chain(frontier.into_iter().map(|potion| Some(potion.id.as_str())))
        .collect()
}

pub fn max_charge_potion() -> Option<&'static CatalogPrebattlePotion> {
    CATALOG
        .raw
        .prebattle_potions
        .iter()
        .filter(|potion| potion.ult_charge_eff > 0.0)
        .max_by(|a, b| {
            a.ult_charge_eff
                .total_cmp(&b.ult_charge_eff)
                .then_with(|| b.id.cmp(&a.id))
        })
}

pub fn max_potion_charge_bonus() -> f64 {
    max_charge_potion().map_or(0.0, |potion| potion.ult_charge_eff)
}

pub fn best_team_tactical_item() -> Option<&'static str> {
    enumerate_tactical_item_candidates(true)
        .into_iter()
        .flatten()
        .filter_map(|id| CATALOG.tactical_item_by_id(id))
        .filter(|item| item.is_team)
        .max_by(|a, b| {
            (a.energy_ratio * f64::from(a.charges))
                .total_cmp(&(b.energy_ratio * f64::from(b.charges)))
                .then_with(|| a.energy_ratio.total_cmp(&b.energy_ratio))
                .then_with(|| b.id.cmp(&a.id))
        })
        .map(|item| item.id.as_str())
}

pub fn best_single_tactical_item() -> Option<&'static str> {
    enumerate_tactical_item_candidates(true)
        .into_iter()
        .flatten()
        .filter_map(|id| CATALOG.tactical_item_by_id(id))
        .filter(|item| !item.is_team)
        .max_by(|a, b| {
            a.energy_ratio
                .total_cmp(&b.energy_ratio)
                .then_with(|| tactical_key(b).cmp(&tactical_key(a)))
        })
        .map(|item| item.id.as_str())
}

pub fn best_cdr_potion() -> Option<&'static str> {
    CATALOG
        .raw
        .prebattle_potions
        .iter()
        .filter(|potion| (0.0..1.0).contains(&potion.combo_cd_mult) && potion.combo_cd_mult > 0.0)
        .min_by(|a, b| {
            a.combo_cd_mult
                .total_cmp(&b.combo_cd_mult)
                .then_with(|| a.id.cmp(&b.id))
        })
        .map(|potion| potion.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_potion(id: &str, atk_pct: f64, ult_charge_eff: f64) -> CatalogPrebattlePotion {
        CatalogPrebattlePotion {
            id: id.to_string(),
            atk_pct,
            flat_atk: 0.0,
            all_dmg_bonus: 0.0,
            phys_dmg_bonus: 0.0,
            crit_rate: 0.0,
            ult_charge_eff,
            combo_cd_mult: 1.0,
            all_attrs: 0.0,
            def_pct: 0.0,
        }
    }

    #[test]
    fn prebattle_potion_frontier_keeps_distinct_charge_levels_and_prunes_dominated_non_charge() {
        let mut distinct_charge_levels: Vec<f64> = CATALOG
            .raw
            .prebattle_potions
            .iter()
            .filter(|p| p.ult_charge_eff > 0.0)
            .map(|p| p.ult_charge_eff)
            .collect();
        distinct_charge_levels.sort_by(f64::total_cmp);
        distinct_charge_levels.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
        assert!(
            distinct_charge_levels.len() >= 2,
            "expected multiple distinct charge potion levels in catalog"
        );

        for elem in [Elem::Physical, Elem::Pulse] {
            let frontier = enumerate_prebattle_potion_candidates(elem);
            let frontier_charge_levels: Vec<f64> = frontier
                .iter()
                .flatten()
                .filter_map(|id| CATALOG.prebattle_potion_by_id(id))
                .filter(|p| p.ult_charge_eff > 0.0)
                .map(|p| p.ult_charge_eff)
                .collect();
            for expected in &distinct_charge_levels {
                assert!(
                    frontier_charge_levels
                        .iter()
                        .any(|&v| (v - *expected).abs() <= 1e-9),
                    "elem={elem:?}: missing charge potion level {expected} in frontier"
                );
            }
            // Strictly dominated non-charge potions remain pruned.
            assert!(!frontier.contains(&Some("item_agrange_1_erhound_1_sp_1_1")));
            assert!(frontier.contains(&Some("item_inn_drink_10")));
            assert!(!frontier.contains(&Some("item_lbmob_1_dog_1_moss_1_1")));
            assert!(frontier.contains(&Some("item_inn_drink_5")));
            assert!(!frontier.contains(&Some("item_inn_drink_7")));
            assert!(frontier.contains(&best_cdr_potion()));
        }
    }

    #[test]
    fn potion_dominance_requires_matching_charge_efficiency() {
        let low_chg = synthetic_potion("a_low", 0.10, 0.20);
        let high_chg = synthetic_potion("b_high", 0.20, 0.45);
        assert!(
            !potion_dominates(&high_chg, &low_chg, Elem::Pulse),
            "higher ult_charge_eff must not dominate lower ult_charge_eff"
        );
        assert!(
            !potion_dominates(&low_chg, &high_chg, Elem::Pulse),
            "lower ult_charge_eff must not dominate higher ult_charge_eff"
        );

        let same_chg_better = synthetic_potion("c_same_better", 0.20, 0.20);
        assert!(
            potion_dominates(&same_chg_better, &low_chg, Elem::Pulse),
            "equal ult_charge_eff with strictly better stats must dominate"
        );
        assert!(!potion_dominates(&low_chg, &same_chg_better, Elem::Pulse));
    }
}
