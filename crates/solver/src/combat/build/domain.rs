use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{AttrKey, Elem, GearScope, ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::{CompiledSlotPanel, compute_single_slot_panel};
use crate::combat::catalog::{BattleConst, CatalogEquip, CatalogOperator, CombatCatalogIndex};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::{CompiledWeaponPassive, WeaponProcKind};
use crate::combat::operators::{
    DiscoveredOpIdx, TeamPanelAura, find_op_idx_by_char_id, query_operator_stances,
};

#[derive(Clone, Debug)]
pub struct SlotGearCandidate {
    pub loadout: SlotLoadoutInput,
    pub panel: CompiledSlotPanel,
    pub is_incumbent: bool,
    pub charge_pieces: u8,
    pub damage_proxy: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RegimeKey {
    weapon_kind: WeaponProcKind,
    suit_kind: SuitProcKind,
    stance_id: StanceId,
    combo_cdr_centi: u8,
    charge_bucket_2pct: u16,
}

#[derive(Clone, Copy, Debug)]
struct PieceProfile {
    equip_idx: usize,
    is_charge: bool,
    is_arts: bool,
    atk_equiv: f64,
    crit_value: f64,
    dmg_value: f64,
    dps_value: f64,
    charge_value: f64,
    arts_value: f64,
    wisd_delta: f64,
    will_delta: f64,
}

pub fn count_charge_pieces(catalog: &CombatCatalogIndex, equip_ids: &[String; 4]) -> u8 {
    let mut cnt = 0u8;
    for eid in equip_ids {
        if let Some(eq) = catalog.equip_by_id(eid)
            && eq
                .mods
                .iter()
                .any(|m| m.attr == "UltimateSpGainScalar" && m.values[0] > 0.0)
        {
            cnt += 1;
        }
    }
    cnt
}

pub fn score_panel_damage_proxy(panel: &CompiledSlotPanel, role: ResolvedRole) -> f64 {
    let r = &panel.report;
    let crit_mult = 1.0 + r.crit_rate.clamp(0.0, 1.0) * r.crit_dmg;
    let elem_arr = r.elem_dmg_bonus.to_array();
    let my_elem_bonus = elem_arr[r.element.idx()];
    let spell_bonus = if r.element.is_spell() {
        r.spell_dmg_bonus
    } else {
        0.0
    };
    let skill_avg = match role {
        ResolvedRole::PrimaryCore => {
            0.15 * r.normal_attack_dmg_bonus
                + 0.25 * r.battle_skill_dmg_bonus
                + 0.20 * r.combo_skill_dmg_bonus
                + 0.40 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::SubCore => {
            0.35 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.30 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::PureSupport => {
            0.30 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.35 * r.ult_skill_dmg_bonus
        }
    };
    // Approximate runtime active suit bonus solely for within-bucket candidate ordering;
    // final build selection always evaluates full discrete-event team DPS via `execute_program`.
    let suit_dyn = match panel.suit_passive.kind {
        SuitProcKind::Donghuoyong if matches!(r.element, Elem::Fire | Elem::Natural) => {
            let v = if r.element == Elem::Fire {
                panel.suit_passive.val1
            } else {
                panel.suit_passive.val2
            };
            v * 0.60
        }
        SuitProcKind::Maichongshi if matches!(r.element, Elem::Pulse | Elem::Cryst) => {
            let v = if r.element == Elem::Pulse {
                panel.suit_passive.val1
            } else {
                panel.suit_passive.val2
            };
            v * 0.60
        }
        SuitProcKind::Chaoyong if r.element.is_spell() => panel.suit_passive.val2 * 0.50,
        SuitProcKind::Niangu => panel.suit_passive.val1 * 0.45,
        SuitProcKind::Yinglong => panel.suit_passive.val1 * 0.45,
        SuitProcKind::Jiufeng if r.element == Elem::Physical => panel.suit_passive.val1 * 2.5,
        SuitProcKind::Qingchaoyu if r.element == Elem::Physical => panel.suit_passive.val1 * 2.2,
        SuitProcKind::MiPolice => panel.suit_passive.val1 * 3.0,
        SuitProcKind::Rangliu if r.element.is_spell() => panel.suit_passive.val1 * 1.4,
        SuitProcKind::Qingbo => panel.suit_passive.val1 * 0.40,
        SuitProcKind::Changxi if role == ResolvedRole::PureSupport => {
            panel.suit_passive.val1 * 1.5
        }
        SuitProcKind::Tuohuang if role == ResolvedRole::PureSupport => {
            panel.suit_passive.val1 * 1.5
        }
        _ => 0.0,
    };
    let arts_factor = 1.0 + (r.arts_intensity.max(0) as f64) * 0.0010;
    let bonus_mult =
        1.0 + r.all_dmg_bonus + r.all_skill_dmg_bonus + my_elem_bonus + spell_bonus + skill_avg + suit_dyn;
    r.panel_atk * crit_mult * bonus_mult * arts_factor
}

fn estimate_operator_base_context(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    level: u8,
    elite: u8,
) -> ([f64; 4], f64) {
    let lv_idx = (level.clamp(1, 90) - 1) as usize;
    let mut base_attrs = [
        op.base_curves.str.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.agi.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.wisd.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.will.get(lv_idx).copied().unwrap_or(100.0),
    ];
    for s in 0..(elite.min(4) as usize) {
        base_attrs[op.main_attr.idx()] += op.attr_node_bonuses[s];
    }
    let op_atk = op.base_curves.atk.get(lv_idx).copied().unwrap_or(300.0);
    let wpn_atk = catalog
        .raw
        .weapons
        .get(&op.default_weapon_id)
        .and_then(|w| w.base_atk.get(lv_idx).or_else(|| w.base_atk.last()).copied())
        .unwrap_or(480.0);
    (base_attrs, (op_atk + wpn_atk).max(400.0))
}

fn profile_single_piece(
    bc: &BattleConst,
    op: &CatalogOperator,
    base_attrs: &[f64; 4],
    base_atk_est: f64,
    eq: &CatalogEquip,
    equip_idx: usize,
    forge_idx: usize,
) -> PieceProfile {
    let mut main_v = 0.0;
    let mut sub_v = 0.0;
    let mut atk_pct = 0.0;
    let mut crit = 0.0;
    let mut charge = 0.0;
    let mut arts = 0.0;
    let mut dmg = 0.0;
    let mut wisd = 0.0;
    let mut will = 0.0;

    let add_attr_delta =
        |attr: AttrKey, delta: f64, main_v: &mut f64, sub_v: &mut f64, wisd: &mut f64, will: &mut f64| {
            if op.main_attr == attr {
                *main_v += delta;
            } else if op.sub_attr == attr {
                *sub_v += delta;
            }
            if attr == AttrKey::Wisd {
                *wisd += delta;
            } else if attr == AttrKey::Will {
                *will += delta;
            }
        };

    for m in &eq.mods {
        let v = m.values[forge_idx.min(3)];
        match m.attr.as_str() {
            "Str" => add_attr_delta(AttrKey::Str, v, &mut main_v, &mut sub_v, &mut wisd, &mut will),
            "Agi" => add_attr_delta(AttrKey::Agi, v, &mut main_v, &mut sub_v, &mut wisd, &mut will),
            "Wisd" => {
                add_attr_delta(AttrKey::Wisd, v, &mut main_v, &mut sub_v, &mut wisd, &mut will)
            }
            "Will" => {
                add_attr_delta(AttrKey::Will, v, &mut main_v, &mut sub_v, &mut wisd, &mut will)
            }
            "Main" => {
                let delta = if v < 2.0 {
                    base_attrs[op.main_attr.idx()] * v
                } else {
                    v
                };
                add_attr_delta(
                    op.main_attr,
                    delta,
                    &mut main_v,
                    &mut sub_v,
                    &mut wisd,
                    &mut will,
                );
            }
            "Sub" => {
                let delta = if v < 2.0 {
                    base_attrs[op.sub_attr.idx()] * v
                } else {
                    v
                };
                add_attr_delta(
                    op.sub_attr,
                    delta,
                    &mut main_v,
                    &mut sub_v,
                    &mut wisd,
                    &mut will,
                );
            }
            "Atk" => {
                if v < 2.0 {
                    atk_pct += v;
                } else {
                    atk_pct += v / base_atk_est;
                }
            }
            "CriticalRate" => crit += v,
            "UltimateSpGainScalar" => charge += v,
            "PhysicalAndSpellInflictionEnhance" => arts += v,
            "NormalAttackDamageIncrease" => dmg += v * 0.30,
            "NormalSkillDamageIncrease" => dmg += v * 0.65,
            "ComboSkillDamageIncrease" => dmg += v * 0.60,
            "UltimateSkillDamageIncrease" => dmg += v * 0.75,
            "AllSkillDamageIncrease" => dmg += v * 0.90,
            "SpellDamageIncrease" if op.element.is_spell() => dmg += v * 0.95,
            "PhysicalDamageIncrease"
                if op.element == Elem::Physical || op.battle_deals_phys || op.ult_deals_phys =>
            {
                let scale = if op.element == Elem::Physical {
                    0.95
                } else {
                    0.65
                };
                dmg += v * scale;
            }
            "FireAndNaturalDamageIncrease" if matches!(op.element, Elem::Fire | Elem::Natural) => {
                dmg += v * 0.95;
            }
            "CrystAndPulseDamageIncrease" if matches!(op.element, Elem::Cryst | Elem::Pulse) => {
                dmg += v * 0.95;
            }
            "DamageToBrokenUnitIncrease" => dmg += v * 0.25,
            _ => {}
        }
    }

    let ability_gain = main_v * bc.atk_rate_of_main + sub_v * bc.atk_rate_of_sub;
    let base_ability_mult = 1.0
        + base_attrs[op.main_attr.idx()] * bc.atk_rate_of_main
        + base_attrs[op.sub_attr.idx()] * bc.atk_rate_of_sub;
    let atk_equiv = (ability_gain / base_ability_mult) + atk_pct * 0.75;
    let dps_value =
        (1.0 + atk_equiv) * (1.0 + 0.55 * crit) * (1.0 + 0.85 * dmg) * (1.0 + 0.0008 * arts) - 1.0;

    PieceProfile {
        equip_idx,
        is_charge: charge > 0.0,
        is_arts: arts > 0.0,
        atk_equiv,
        crit_value: crit,
        dmg_value: dmg,
        dps_value,
        charge_value: charge,
        arts_value: arts,
        wisd_delta: wisd,
        will_delta: will,
    }
}

fn is_strictly_dominated(a: &PieceProfile, b: &PieceProfile) -> bool {
    let eps = 1e-6;
    let ge_all = b.atk_equiv + eps >= a.atk_equiv
        && b.crit_value + eps >= a.crit_value
        && b.dmg_value + eps >= a.dmg_value
        && b.charge_value + eps >= a.charge_value
        && b.arts_value + eps >= a.arts_value
        && b.wisd_delta + eps >= a.wisd_delta
        && b.will_delta + eps >= a.will_delta;
    let gt_any = b.atk_equiv > a.atk_equiv + eps
        || b.crit_value > a.crit_value + eps
        || b.dmg_value > a.dmg_value + eps
        || b.charge_value > a.charge_value + eps
        || b.arts_value > a.arts_value + eps
        || b.wisd_delta > a.wisd_delta + eps
        || b.will_delta > a.will_delta + eps;
    ge_all && gt_any
}

#[allow(clippy::too_many_arguments)]
fn select_shortlist_for_part(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    base_attrs: &[f64; 4],
    base_atk_est: f64,
    has_stance: bool,
    part: usize,
    forge_idx: usize,
    locked_id: Option<&str>,
    suit_filter: Option<&str>,
) -> Vec<usize> {
    if let Some(lid) = locked_id
        && let Some(&idx) = catalog.equip_idx_by_id.get(lid)
    {
        if let Some(sf) = suit_filter {
            if catalog.raw.t4_equips[idx].suit_id == sf {
                return vec![idx];
            } else {
                return Vec::new();
            }
        }
        return vec![idx];
    }

    let bc = &catalog.raw.battle_const;
    let raw_profiles: Vec<PieceProfile> = catalog.equips_by_part[part]
        .iter()
        .copied()
        .filter(|&idx| {
            let eq = &catalog.raw.t4_equips[idx];
            match suit_filter {
                Some(sf) => eq.suit_id == sf,
                None => true,
            }
        })
        .map(|idx| {
            profile_single_piece(
                bc,
                op,
                base_attrs,
                base_atk_est,
                &catalog.raw.t4_equips[idx],
                idx,
                forge_idx,
            )
        })
        .collect();

    if raw_profiles.is_empty() {
        return Vec::new();
    }

    // Filter out pieces strictly dominated across ALL 7 stat axes
    let mut pareto: Vec<PieceProfile> = raw_profiles
        .iter()
        .copied()
        .filter(|p| {
            !raw_profiles
                .iter()
                .any(|other| other.equip_idx != p.equip_idx && is_strictly_dominated(p, other))
        })
        .collect();
    if pareto.is_empty() {
        pareto = raw_profiles;
    }
    pareto.sort_by(|a, b| b.dps_value.total_cmp(&a.dps_value));

    // Within a single suit, retain all Pareto-undominated pieces (capped at 7)
    if suit_filter.is_some() {
        let cap = if has_stance { 8 } else { 7 };
        if pareto.len() <= cap {
            return pareto.into_iter().map(|p| p.equip_idx).collect();
        }
        let mut keep = Vec::with_capacity(cap);
        for s in pareto.iter().filter(|s| !s.is_charge).take(3) {
            if !keep.contains(&s.equip_idx) {
                keep.push(s.equip_idx);
            }
        }
        for s in pareto.iter().filter(|s| s.is_charge).take(2) {
            if !keep.contains(&s.equip_idx) {
                keep.push(s.equip_idx);
            }
        }
        if let Some(bw) = pareto
            .iter()
            .max_by(|a, b| a.will_delta.total_cmp(&b.will_delta))
            && !keep.contains(&bw.equip_idx)
        {
            keep.push(bw.equip_idx);
        }
        if let Some(bz) = pareto
            .iter()
            .max_by(|a, b| a.wisd_delta.total_cmp(&b.wisd_delta))
            && !keep.contains(&bz.equip_idx)
        {
            keep.push(bz.equip_idx);
        }
        for s in &pareto {
            if keep.len() >= cap {
                break;
            }
            if !keep.contains(&s.equip_idx) {
                keep.push(s.equip_idx);
            }
        }
        return keep;
    }

    // Off-piece selection across all suits (including suit_heal01 & suit_generaltype!):
    // Retain extreme representatives on each orthogonal axis so weapon/stance/support scaling never loses its best piece.
    let mut keep = Vec::with_capacity(10);
    let mut push_unique = |idx: usize| {
        if !keep.contains(&idx) {
            keep.push(idx);
        }
    };

    // 1. Top overall DPS off-pieces
    for s in pareto.iter().take(2) {
        push_unique(s.equip_idx);
    }
    // 2. Highest pure ATK/Attribute piece (e.g. `生物辅助护板` Main +26.91%!), highest Crit piece, highest Skill/Elem DMG piece
    if let Some(best_atk) = pareto.iter().max_by(|a, b| {
        a.atk_equiv
            .total_cmp(&b.atk_equiv)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) {
        push_unique(best_atk.equip_idx);
    }
    if let Some(best_crit) = pareto.iter().filter(|p| p.crit_value > 0.0).max_by(|a, b| {
        a.crit_value
            .total_cmp(&b.crit_value)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) {
        push_unique(best_crit.equip_idx);
    }
    if let Some(best_dmg) = pareto.iter().filter(|p| p.dmg_value > 0.0).max_by(|a, b| {
        a.dmg_value
            .total_cmp(&b.dmg_value)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) {
        push_unique(best_dmg.equip_idx);
    }

    // 3. Top charge off-pieces (overall + Will-leaning + Wisd-leaning)
    let mut charge_pieces: Vec<PieceProfile> =
        pareto.iter().copied().filter(|s| s.is_charge).collect();
    charge_pieces.sort_by(|a, b| {
        b.charge_value
            .total_cmp(&a.charge_value)
            .then_with(|| b.dps_value.total_cmp(&a.dps_value))
    });
    for s in charge_pieces.iter().take(2) {
        push_unique(s.equip_idx);
    }
    if let Some(chg_will) = charge_pieces.iter().max_by(|a, b| {
        a.will_delta
            .total_cmp(&b.will_delta)
            .then_with(|| a.charge_value.total_cmp(&b.charge_value))
    }) {
        push_unique(chg_will.equip_idx);
    }

    // 4. Top arts intensity off-piece
    if let Some(best_arts) = pareto.iter().filter(|s| s.is_arts).max_by(|a, b| {
        a.arts_value
            .total_cmp(&b.arts_value)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) {
        push_unique(best_arts.equip_idx);
    }

    // 5. Extreme Will & Wisd off-pieces (for dual-stance kits AND Will/Wisd-scaling support skills!)
    if let Some(best_will) = pareto.iter().max_by(|a, b| {
        a.will_delta
            .total_cmp(&b.will_delta)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) && best_will.will_delta > 0.0
    {
        push_unique(best_will.equip_idx);
    }
    if let Some(best_wisd) = pareto.iter().max_by(|a, b| {
        a.wisd_delta
            .total_cmp(&b.wisd_delta)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) && best_wisd.wisd_delta > 0.0
    {
        push_unique(best_wisd.equip_idx);
    }
    if has_stance {
        if let Some(ext_wisd) = pareto
            .iter()
            .max_by(|a, b| (a.wisd_delta - a.will_delta).total_cmp(&(b.wisd_delta - b.will_delta)))
        {
            push_unique(ext_wisd.equip_idx);
        }
        if let Some(ext_will) = pareto
            .iter()
            .min_by(|a, b| (a.wisd_delta - a.will_delta).total_cmp(&(b.wisd_delta - b.will_delta)))
        {
            push_unique(ext_will.equip_idx);
        }
    }

    keep
}

#[allow(clippy::too_many_arguments)]
pub fn enumerate_equip_tuples_for_suit(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    op_idx: DiscoveredOpIdx,
    forge_idx: usize,
    equip_locked: [bool; 4],
    incumbent_equips: &[String; 4],
    target_suit_id: Option<&str>,
) -> Vec<[String; 4]> {
    let has_stance = query_operator_stances(op_idx).len() > 1;
    let (base_attrs, base_atk_est) = estimate_operator_base_context(catalog, op, 90, 4);

    let locked_opt = |pos: usize| -> Option<&str> {
        if equip_locked[pos] && !incumbent_equips[pos].is_empty() {
            Some(incumbent_equips[pos].as_str())
        } else {
            None
        }
    };

    let off_b = select_shortlist_for_part(
        catalog,
        op,
        &base_attrs,
        base_atk_est,
        has_stance,
        0,
        forge_idx,
        locked_opt(0),
        None,
    );
    let off_h = select_shortlist_for_part(
        catalog,
        op,
        &base_attrs,
        base_atk_est,
        has_stance,
        1,
        forge_idx,
        locked_opt(1),
        None,
    );
    let off_a1 = select_shortlist_for_part(
        catalog,
        op,
        &base_attrs,
        base_atk_est,
        has_stance,
        2,
        forge_idx,
        locked_opt(2),
        None,
    );
    let off_a2 = select_shortlist_for_part(
        catalog,
        op,
        &base_attrs,
        base_atk_est,
        has_stance,
        2,
        forge_idx,
        locked_opt(3),
        None,
    );

    let mut seen: FxHashSet<[usize; 4]> = FxHashSet::default();
    let mut push_tuple = |b: usize, h: usize, mut a1: usize, mut a2: usize| {
        if !equip_locked[2] && !equip_locked[3] && a1 > a2 {
            std::mem::swap(&mut a1, &mut a2);
        }
        seen.insert([b, h, a1, a2]);
    };

    match target_suit_id {
        None => {
            for &b in &off_b {
                for &h in &off_h {
                    for &a1 in &off_a1 {
                        for &a2 in &off_a2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
        }
        Some(sid) => {
            let sb = select_shortlist_for_part(
                catalog,
                op,
                &base_attrs,
                base_atk_est,
                has_stance,
                0,
                forge_idx,
                locked_opt(0),
                Some(sid),
            );
            let sh = select_shortlist_for_part(
                catalog,
                op,
                &base_attrs,
                base_atk_est,
                has_stance,
                1,
                forge_idx,
                locked_opt(1),
                Some(sid),
            );
            let sa1 = select_shortlist_for_part(
                catalog,
                op,
                &base_attrs,
                base_atk_est,
                has_stance,
                2,
                forge_idx,
                locked_opt(2),
                Some(sid),
            );
            let sa2 = select_shortlist_for_part(
                catalog,
                op,
                &base_attrs,
                base_atk_est,
                has_stance,
                2,
                forge_idx,
                locked_opt(3),
                Some(sid),
            );

            // Pattern 0: off-piece on body (suit on hand, acc1, acc2)
            for &b in &off_b {
                for &h in &sh {
                    for &a1 in &sa1 {
                        for &a2 in &sa2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
            // Pattern 1: off-piece on hand (suit on body, acc1, acc2)
            for &b in &sb {
                for &h in &off_h {
                    for &a1 in &sa1 {
                        for &a2 in &sa2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
            // Pattern 2: off-piece on acc1 (suit on body, hand, acc2)
            for &b in &sb {
                for &h in &sh {
                    for &a1 in &off_a1 {
                        for &a2 in &sa2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
            // Pattern 3: off-piece on acc2 (suit on body, hand, acc1)
            for &b in &sb {
                for &h in &sh {
                    for &a1 in &sa1 {
                        for &a2 in &off_a2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
        }
    }

    seen.into_iter()
        .map(|arr| {
            [
                catalog.raw.t4_equips[arr[0]].id.clone(),
                catalog.raw.t4_equips[arr[1]].id.clone(),
                catalog.raw.t4_equips[arr[2]].id.clone(),
                catalog.raw.t4_equips[arr[3]].id.clone(),
            ]
        })
        .collect()
}

pub fn enumerate_weapon_candidates(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    slot: &SlotLoadoutInput,
    gear_scope: GearScope,
    include_support_5star: bool,
) -> Vec<String> {
    let mut ids = Vec::new();
    if gear_scope != GearScope::WeaponsAndEquips || slot.weapon_locked {
        if !slot.weapon_id.is_empty() && catalog.raw.weapons.contains_key(&slot.weapon_id) {
            ids.push(slot.weapon_id.clone());
        }
        if ids.is_empty() && !op.default_weapon_id.is_empty() {
            ids.push(op.default_weapon_id.clone());
        }
        return ids;
    }

    fn push_wpn(
        ids: &mut Vec<String>,
        catalog: &CombatCatalogIndex,
        op_wpn_type: u8,
        wid: &str,
    ) {
        if let Some(w) = catalog.raw.weapons.get(wid)
            && w.weapon_type == op_wpn_type
            && !ids.iter().any(|x| x == wid)
        {
            ids.push(wid.to_string());
        }
    }

    for rec in &op.recommended_weapons {
        push_wpn(&mut ids, catalog, op.weapon_type, rec);
    }
    if !op.default_weapon_id.is_empty() {
        push_wpn(&mut ids, catalog, op.weapon_type, &op.default_weapon_id);
    }

    let mut pool: Vec<&str> = catalog
        .raw
        .weapons
        .values()
        .filter(|w| {
            if w.weapon_type != op.weapon_type {
                return false;
            }
            if w.rarity >= 6 {
                return true;
            }
            if w.rarity == 5 {
                if let Some(last_sk) = w.skills.last()
                    && let Some(r0) = last_sk.ranks.first()
                {
                    let passive = CompiledWeaponPassive::compile(&w.id, &w.name, &last_sk.id, r0);
                    if passive.is_team_aura() || include_support_5star {
                        return true;
                    }
                }
                return w.skills.iter().any(|sk| {
                    sk.ranks.first().is_some_and(|b| {
                        b.contains_key("usgs")
                            || b.contains_key("usp")
                            || b.contains_key("ultimate_gain_up")
                    })
                });
            }
            false
        })
        .map(|w| w.id.as_str())
        .collect();
    pool.sort();
    for wid in pool {
        push_wpn(&mut ids, catalog, op.weapon_type, wid);
    }
    if ids.is_empty() && !slot.weapon_id.is_empty() {
        push_wpn(&mut ids, catalog, op.weapon_type, &slot.weapon_id);
    }
    ids
}

fn candidate_relevant_suits<'a>(
    catalog: &'a CombatCatalogIndex,
    op: &CatalogOperator,
    role: ResolvedRole,
    locked_suit_id: Option<&'a str>,
) -> Vec<Option<&'a str>> {
    if let Some(lsid) = locked_suit_id {
        if lsid == "scatter" || lsid == "__scatter__" {
            return vec![None];
        }
        if catalog.raw.suits.contains_key(lsid) {
            return vec![Some(lsid)];
        }
    }

    let mut out: Vec<Option<&'a str>> = Vec::with_capacity(catalog.active_suit_ids.len() + 1);
    for sid in &catalog.active_suit_ids {
        let keep = match sid.as_str() {
            // Beginner general suit off-pieces remain open everywhere; 3-piece set is reserved for
            // explicit `locked_suit_id`, comparison tables, or fallback when no endgame suit fits.
            "suit_generaltype" => false,
            "suit_phy01" | "suit_poise01" | "suit_crush_fracture" => {
                op.element == Elem::Physical || op.battle_deals_phys || op.ult_deals_phys
            }
            "suit_fire_natr01" => {
                matches!(op.element, Elem::Fire | Elem::Natural)
                    || role == ResolvedRole::PureSupport
            }
            "suit_pulse_cryst01" => {
                matches!(op.element, Elem::Pulse | Elem::Cryst) || role == ResolvedRole::PureSupport
            }
            _ => true,
        };
        if keep {
            out.push(Some(sid.as_str()));
        }
    }
    if out.is_empty() && catalog.raw.suits.contains_key("suit_generaltype") {
        out.push(Some("suit_generaltype"));
    }
    out.push(None);
    out
}

pub fn build_slot_gear_domain(
    catalog: &CombatCatalogIndex,
    slot: &SlotLoadoutInput,
    role: ResolvedRole,
    gear_scope: GearScope,
    team_auras: &[(usize, TeamPanelAura)],
    max_candidates: usize,
) -> Vec<SlotGearCandidate> {
    let Some(op) = catalog.resolve_operator(slot.operator_key()) else {
        return Vec::new();
    };
    let Some(op_idx) = find_op_idx_by_char_id(&op.id) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let Some(incumbent_panel) = compute_single_slot_panel(catalog, slot, team_auras) else {
        return Vec::new();
    };
    let incumbent_charge_pieces = count_charge_pieces(catalog, &slot.equip_ids);
    let incumbent_proxy = score_panel_damage_proxy(&incumbent_panel, role);
    let incumbent_cand = SlotGearCandidate {
        loadout: slot.clone(),
        panel: incumbent_panel,
        is_incumbent: true,
        charge_pieces: incumbent_charge_pieces,
        damage_proxy: incumbent_proxy,
    };

    let any_equip_locked = slot.equip_locked.iter().any(|&b| b);
    let all_equips_locked = slot.equip_locked.iter().all(|&b| b);
    if gear_scope == GearScope::LockedOnly
        || (all_equips_locked && (gear_scope != GearScope::WeaponsAndEquips || slot.weapon_locked))
    {
        out.push(incumbent_cand);
        return out;
    }

    let locked_suit_opt = slot
        .locked_suit_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__auto__" && *s != "__custom__");

    let incumbent_matches_suit_lock = match locked_suit_opt {
        None => true,
        Some("scatter" | "__scatter__") => incumbent_cand.panel.report.active_suit_id.is_none(),
        Some(lsid) => incumbent_cand.panel.report.active_suit_id.as_deref() == Some(lsid),
    };
    let keep_incumbent_pinned = any_equip_locked && incumbent_matches_suit_lock;
    if keep_incumbent_pinned {
        out.push(incumbent_cand.clone());
    }

    let stances = query_operator_stances(op_idx);
    let can_ever_be_support = role == ResolvedRole::PureSupport
        || (slot.role_intent == crate::combat::api::RoleIntent::Auto
            && (stances.is_empty()
                || stances
                    .iter()
                    .any(|s| s.default_role == crate::combat::operators::DefaultRoleClass::PureSupport)));
    let include_support = role == ResolvedRole::PureSupport
        || (slot.role_intent == crate::combat::api::RoleIntent::Auto && can_ever_be_support);
    let weapon_ids = enumerate_weapon_candidates(catalog, op, slot, gear_scope, include_support);
    let forge_idx = slot.equip_forge.min(3) as usize;

    let mut equip_tuples: Vec<[String; 4]> = if all_equips_locked {
        vec![slot.equip_ids.clone()]
    } else {
        let suit_role = if include_support {
            ResolvedRole::PureSupport
        } else {
            role
        };
        let suits = candidate_relevant_suits(catalog, op, suit_role, locked_suit_opt);
        let mut seen_eq: FxHashSet<[String; 4]> = FxHashSet::default();
        let mut tuples = Vec::with_capacity(320);
        for target_suit in suits {
            let sub = enumerate_equip_tuples_for_suit(
                catalog,
                op,
                op_idx,
                forge_idx,
                slot.equip_locked,
                &slot.equip_ids,
                target_suit,
            );
            for eqs in sub {
                if seen_eq.insert(eqs.clone()) {
                    tuples.push(eqs);
                }
            }
        }
        tuples
    };

    // Fallback if incompatible individual piece locks prevented forming the requested 3-piece suit
    if equip_tuples.is_empty() {
        equip_tuples.push(slot.equip_ids.clone());
    }

    let mut best_by_regime: FxHashMap<RegimeKey, SlotGearCandidate> = FxHashMap::default();
    let mut best_will_by_suit: FxHashMap<(WeaponProcKind, SuitProcKind, StanceId, u8), SlotGearCandidate> =
        FxHashMap::default();
    let mut scratch = slot.clone();

    let suit_lock_satisfied = |panel: &CompiledSlotPanel| -> bool {
        match locked_suit_opt {
            None => true,
            Some("scatter" | "__scatter__") => panel.report.active_suit_id.is_none(),
            Some(lsid) => panel.report.active_suit_id.as_deref() == Some(lsid),
        }
    };

    let mut consider_candidate =
        |wid: &str, eqs: &[String; 4], panel: CompiledSlotPanel, cp: u8| {
            if !suit_lock_satisfied(&panel) {
                return;
            }
            if keep_incumbent_pinned && wid == slot.weapon_id && eqs == &slot.equip_ids {
                return;
            }
            let stance_id = panel.report.stance_id;
            let combo_cdr_centi = (panel.report.combo_cd_reduction * 100.0).round() as u8;
            let charge_bucket_2pct = (panel.report.ult_charge_eff * 50.0).floor() as u16;
            let key = RegimeKey {
                weapon_kind: panel.weapon_passive.kind,
                suit_kind: panel.suit_passive.kind,
                stance_id,
                combo_cdr_centi,
                charge_bucket_2pct,
            };
            let proxy = score_panel_damage_proxy(&panel, role);

            if include_support {
                let wkey = (
                    panel.weapon_passive.kind,
                    panel.suit_passive.kind,
                    stance_id,
                    cp,
                );
                let support_stat = panel.report.will_val.max(panel.report.wisd_val);
                let replace_w = match best_will_by_suit.get(&wkey) {
                    None => true,
                    Some(prev) => {
                        let prev_stat = prev.panel.report.will_val.max(prev.panel.report.wisd_val);
                        support_stat > prev_stat
                            || (support_stat == prev_stat && proxy > prev.damage_proxy + 1e-6)
                    }
                };
                if replace_w {
                    let mut ld = slot.clone();
                    ld.weapon_id = wid.to_string();
                    ld.equip_ids.clone_from(eqs);
                    best_will_by_suit.insert(
                        wkey,
                        SlotGearCandidate {
                            loadout: ld,
                            panel: panel.clone(),
                            is_incumbent: false,
                            charge_pieces: cp,
                            damage_proxy: proxy,
                        },
                    );
                }
            }

            let replace = match best_by_regime.get(&key) {
                None => true,
                Some(prev) => {
                    proxy > prev.damage_proxy + 1e-6
                        || ((proxy - prev.damage_proxy).abs() <= 1e-6 && cp < prev.charge_pieces)
                }
            };
            if replace {
                let mut ld = slot.clone();
                ld.weapon_id = wid.to_string();
                ld.equip_ids.clone_from(eqs);
                best_by_regime.insert(
                    key,
                    SlotGearCandidate {
                        loadout: ld,
                        panel,
                        is_incumbent: false,
                        charge_pieces: cp,
                        damage_proxy: proxy,
                    },
                );
            }
        };

    if let Some(first_wid) = weapon_ids.first() {
        scratch.weapon_id.clone_from(first_wid);
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        struct EquipBucketKey {
            suit_kind: SuitProcKind,
            stance_id: StanceId,
            combo_cdr_centi: u8,
            charge_pieces: u8,
        }
        #[derive(Clone, Copy)]
        struct BucketExtremes {
            best_proxy: (usize, f64),
            best_atk: (usize, f64),
            best_mult: (usize, f64),
            best_charge: (usize, f64),
            best_will: (usize, i32),
            best_wisd: (usize, i32),
            best_arts: (usize, i32),
        }

        let need_cross = weapon_ids.len() > 1 && equip_tuples.len() > 64;
        let mut bucket_extremes: FxHashMap<EquipBucketKey, BucketExtremes> = FxHashMap::default();

        for (t_idx, eqs) in equip_tuples.iter().enumerate() {
            scratch.equip_ids.clone_from(eqs);
            let Some(panel) = compute_single_slot_panel(catalog, &scratch, team_auras) else {
                continue;
            };
            if !suit_lock_satisfied(&panel) {
                continue;
            }
            let cp = count_charge_pieces(catalog, eqs);
            if need_cross {
                let r = &panel.report;
                let ek = EquipBucketKey {
                    suit_kind: panel.suit_passive.kind,
                    stance_id: r.stance_id,
                    combo_cdr_centi: (r.combo_cd_reduction * 100.0).round() as u8,
                    charge_pieces: cp,
                };
                let proxy = score_panel_damage_proxy(&panel, role);
                let atk_axis = r.panel_atk;
                let mult_axis = (1.0 + r.crit_rate * r.crit_dmg)
                    * (1.0
                        + r.all_dmg_bonus
                        + r.all_skill_dmg_bonus
                        + r.spell_dmg_bonus
                        + r.battle_skill_dmg_bonus
                        + r.combo_skill_dmg_bonus
                        + r.ult_skill_dmg_bonus
                        + r.elem_dmg_bonus.to_array()[r.element.idx()]);
                let chg_axis = r.ult_charge_eff;

                bucket_extremes
                    .entry(ek)
                    .and_modify(|ex| {
                        if proxy > ex.best_proxy.1 {
                            ex.best_proxy = (t_idx, proxy);
                        }
                        if atk_axis > ex.best_atk.1 {
                            ex.best_atk = (t_idx, atk_axis);
                        }
                        if mult_axis > ex.best_mult.1 {
                            ex.best_mult = (t_idx, mult_axis);
                        }
                        if chg_axis > ex.best_charge.1 {
                            ex.best_charge = (t_idx, chg_axis);
                        }
                        if r.will_val > ex.best_will.1 {
                            ex.best_will = (t_idx, r.will_val);
                        }
                        if r.wisd_val > ex.best_wisd.1 {
                            ex.best_wisd = (t_idx, r.wisd_val);
                        }
                        if r.arts_intensity > ex.best_arts.1 {
                            ex.best_arts = (t_idx, r.arts_intensity);
                        }
                    })
                    .or_insert(BucketExtremes {
                        best_proxy: (t_idx, proxy),
                        best_atk: (t_idx, atk_axis),
                        best_mult: (t_idx, mult_axis),
                        best_charge: (t_idx, chg_axis),
                        best_will: (t_idx, r.will_val),
                        best_wisd: (t_idx, r.wisd_val),
                        best_arts: (t_idx, r.arts_intensity),
                    });
            }
            consider_candidate(first_wid, eqs, panel, cp);
        }

        if weapon_ids.len() > 1 {
            let cross_indices: Vec<usize> = if need_cross {
                let mut idx_set: FxHashSet<usize> = FxHashSet::default();
                for ex in bucket_extremes.into_values() {
                    idx_set.insert(ex.best_proxy.0);
                    idx_set.insert(ex.best_atk.0);
                    idx_set.insert(ex.best_mult.0);
                    idx_set.insert(ex.best_charge.0);
                    idx_set.insert(ex.best_will.0);
                    idx_set.insert(ex.best_wisd.0);
                    idx_set.insert(ex.best_arts.0);
                }
                let mut v: Vec<usize> = idx_set.into_iter().collect();
                v.sort_unstable();
                v
            } else {
                (0..equip_tuples.len()).collect()
            };

            for wid in weapon_ids.iter().skip(1) {
                scratch.weapon_id.clone_from(wid);
                for &t_idx in &cross_indices {
                    let eqs = &equip_tuples[t_idx];
                    scratch.equip_ids.clone_from(eqs);
                    let Some(panel) = compute_single_slot_panel(catalog, &scratch, team_auras)
                    else {
                        continue;
                    };
                    let cp = count_charge_pieces(catalog, eqs);
                    consider_candidate(wid, eqs, panel, cp);
                }
            }
        }
    }

    let mut regimes: Vec<SlotGearCandidate> = best_by_regime.into_values().collect();
    for wc in best_will_by_suit.into_values() {
        if !regimes.iter().any(|r| {
            r.loadout.weapon_id == wc.loadout.weapon_id
                && r.loadout.equip_ids == wc.loadout.equip_ids
        }) {
            regimes.push(wc);
        }
    }

    regimes.sort_by(|a, b| {
        b.damage_proxy
            .total_cmp(&a.damage_proxy)
            .then_with(|| a.charge_pieces.cmp(&b.charge_pieces))
            .then_with(|| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
            })
    });

    let mut chosen_indices = Vec::new();
    let mut seen_suit_stance: FxHashSet<(SuitProcKind, StanceId)> = FxHashSet::default();
    let mut seen_wpn_stance: FxHashSet<(WeaponProcKind, StanceId)> = FxHashSet::default();
    let mut seen_charge_tier: FxHashSet<(StanceId, u16)> = FxHashSet::default();
    let mut seen_suit_piece_tier: FxHashSet<(SuitProcKind, StanceId, u8)> = FxHashSet::default();

    let charge_band_of = |eff: f64| -> u8 {
        if eff <= 1.005 {
            0
        } else if eff <= 1.21 {
            1
        } else if eff <= 1.38 {
            2
        } else {
            3
        }
    };

    let mark_chosen = |idx: usize,
                       c: &SlotGearCandidate,
                       chosen: &mut Vec<usize>,
                       chg_set: &mut FxHashSet<(StanceId, u16)>,
                       sp_set: &mut FxHashSet<(SuitProcKind, StanceId, u8)>| {
        if !chosen.contains(&idx) {
            chosen.push(idx);
            let sc = c.panel.report.stance_id;
            let cb = (c.panel.report.ult_charge_eff * 16.0).floor() as u16;
            let band = charge_band_of(c.panel.report.ult_charge_eff);
            chg_set.insert((sc, cb));
            sp_set.insert((c.panel.suit_passive.kind, sc, band));
        }
    };

    // Pass 0: When PureSupport, reserve compact team-aura suits (`长息`, `拓荒`, `生物辅助`) without starving Pass 1a offensive sets!
    if include_support {
        let pass0_cap = (max_candidates / 4).max(6);
        for aura_kind in [
            SuitProcKind::Changxi,
            SuitProcKind::Tuohuang,
            SuitProcKind::Heal01,
        ] {
            for target_cp in [0u8, 2] {
                if out.len() + chosen_indices.len() >= pass0_cap {
                    break;
                }
                if let Some((b_idx, b_c)) = regimes
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        c.panel.suit_passive.kind == aura_kind
                            && (c.charge_pieces == target_cp
                                || (target_cp == 2 && c.charge_pieces >= 1))
                    })
                    .max_by(|(_, a), (_, b)| {
                        let sa = a.panel.report.will_val.max(a.panel.report.wisd_val);
                        let sb = b.panel.report.will_val.max(b.panel.report.wisd_val);
                        sa.cmp(&sb)
                            .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
                    })
                {
                    mark_chosen(
                        b_idx,
                        b_c,
                        &mut chosen_indices,
                        &mut seen_charge_tier,
                        &mut seen_suit_piece_tier,
                    );
                }
            }
        }
    }

    let pass1_cap = (chosen_indices.len() + (max_candidates / 2).max(10)).min(max_candidates.saturating_sub(4));

    // Pass 1a: Best offensive build per `(suit_kind, stance_id)`
    for (idx, c) in regimes.iter().enumerate() {
        if out.len() + chosen_indices.len() >= pass1_cap {
            break;
        }
        let sc = c.panel.report.stance_id;
        if seen_suit_stance.insert((c.panel.suit_passive.kind, sc)) {
            seen_wpn_stance.insert((c.panel.weapon_passive.kind, sc));
            mark_chosen(
                idx,
                c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 1b: Best build per `(weapon_kind, stance_id)`
    let pass1b_cap = ((max_candidates * 12) / 20).max(pass1_cap + 2);
    for (idx, c) in regimes.iter().enumerate() {
        if out.len() + chosen_indices.len() >= pass1b_cap {
            break;
        }
        let sc = c.panel.report.stance_id;
        if seen_wpn_stance.insert((c.panel.weapon_passive.kind, sc)) {
            mark_chosen(
                idx,
                c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 2a-max: Explicitly guarantee the highest-charge candidate for each available stance
    for target_sc in [
        StanceId::Default,
        StanceId::WisdDominant,
        StanceId::WillDominant,
    ] {
        if out.len() + chosen_indices.len() >= max_candidates {
            break;
        }
        if let Some((max_idx, max_c)) = regimes
            .iter()
            .enumerate()
            .filter(|(_, c)| c.panel.report.stance_id == target_sc)
            .max_by(|(_, a), (_, b)| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
                    .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
            })
        {
            mark_chosen(
                max_idx,
                max_c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 2a: Fine charge staircase (~6.25% steps per stance)
    let pass2a_cap = ((max_candidates * 15) / 20).max(pass1b_cap + 3);
    for (idx, c) in regimes.iter().enumerate() {
        if out.len() + chosen_indices.len() >= pass2a_cap {
            break;
        }
        if chosen_indices.contains(&idx) {
            continue;
        }
        let sc = c.panel.report.stance_id;
        let cb = (c.panel.report.ult_charge_eff * 16.0).floor() as u16;
        if seen_charge_tier.insert((sc, cb)) {
            mark_chosen(
                idx,
                c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 2b: Per-suit +16% body charge (band 1), +27-33% hand/edc charge (band 2), 0-charge (band 0), 2+-piece charge (band 3)
    for target_band in [1u8, 2, 0, 3] {
        for (idx, c) in regimes.iter().enumerate() {
            if out.len() + chosen_indices.len() >= max_candidates {
                break;
            }
            if chosen_indices.contains(&idx) || c.panel.suit_passive.kind == SuitProcKind::None {
                continue;
            }
            let sc = c.panel.report.stance_id;
            let band = charge_band_of(c.panel.report.ult_charge_eff);
            if band == target_band
                && seen_suit_piece_tier.insert((c.panel.suit_passive.kind, sc, target_band))
            {
                chosen_indices.push(idx);
            }
        }
    }

    // Pass 3: Fill remaining slots by damage_proxy
    for idx in 0..regimes.len() {
        if out.len() + chosen_indices.len() >= max_candidates {
            break;
        }
        if !chosen_indices.contains(&idx) {
            chosen_indices.push(idx);
        }
    }

    let rem_cap = max_candidates.saturating_sub(out.len());
    chosen_indices.truncate(rem_cap);
    for idx in chosen_indices {
        out.push(regimes[idx].clone());
    }
    if out.is_empty() {
        out.push(incumbent_cand);
    }
    out
}
