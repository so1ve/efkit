use crate::combat::api::{Elem, ResolvedRole};
use crate::combat::catalog::{CATALOG, CatalogPrebattlePotion, CatalogTacticalItem};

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
        let items = &CATALOG.raw.tactical_items;
        let mut frontier: Vec<_> = items
            .iter()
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

fn potion_stats(potion: &CatalogPrebattlePotion, elem: Elem) -> [f64; 9] {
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
        potion.ult_charge_eff,
        1.0 - potion.combo_cd_mult,
        potion.all_attrs,
        potion.def_pct,
    ]
}

pub fn enumerate_prebattle_potion_candidates(
    elem: Elem,
    _role: ResolvedRole,
) -> Vec<Option<&'static str>> {
    let potions = &CATALOG.raw.prebattle_potions;
    let mut frontier: Vec<_> = potions
        .iter()
        .filter(|potion| {
            let stats = potion_stats(potion, elem);
            stats.iter().any(|&v| v != 0.0)
                && !potions.iter().any(|other| {
                    dominates(&potion_stats(other, elem), &stats, other.id < potion.id)
                })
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
