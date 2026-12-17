import {
  COMBAT_CATALOG,
  EQUIP_BY_ID,
  getSkillBlackboard,
  getSkillCooldown,
  type AttrKey,
  type BattleSkillRule,
  type CombatElement,
  type CombatEquipSuit,
  type CombatRole,
  type UltRule,
} from "./catalog";

export interface OperatorCombatLoadout {
  operatorName: string;
  level: number;
  elite: number;
  /** 干员潜能 P0..P5 (0 = 0潜, 5 = 满潜; 0+1 对应 P0 + weaponRanks [9,9,4], 5+6 对应 P5 + [9,9,9]) */
  potential: 0 | 1 | 2 | 3 | 4 | 5;
  /** [普攻, 战技, 连携, 终结] 1..12 */
  skillLevels: [number, number, number, number];
  weaponId: string;
  weaponLevel: number;
  /** Weapon 3 passive ranks 1..9 (default [9, 9, 4] = 专武精1/无瑕基质 0+1; [9, 9, 9] = 满精6阶 5+6) */
  weaponRanks: [number, number, number];
  /** 4 T4 equipment slots: [护甲, 护手, 配件1, 配件2] */
  equipIds: [string, string, string, string];
  /** 精锻等级 0..3 */
  equipForge: 0 | 1 | 2 | 3;
  role: CombatRole;
  battleRule: BattleSkillRule;
  ultRule: UltRule;
  /** Optional custom overrides (food/potentials/tactical buffs) */
  extraAtkPct: number;
  extraElemDmg: number;
  extraCritRate: number;
  extraCritDmg: number;
  extraUltCharge: number;
  extraArtsIntensity: number;
}

export interface OperatorPanelStats {
  operatorName: string;
  element: CombatElement;
  mainAttr: AttrKey;
  subAttr: AttrKey;
  baseOpAtk: number;
  baseWeaponAtk: number;
  baseAtkTotal: number;
  hp: number;
  str: number;
  agi: number;
  wisd: number;
  will: number;
  mainStatVal: number;
  subStatVal: number;
  abilityAtkScalar: number;
  permanentAtkPct: number;
  flatAtk: number;
  panelAtk: number;
  critRate: number;
  critDmg: number;
  /** 1.0 = 100% baseline Ultimate charge efficiency */
  ultChargeEff: number;
  /** Effective Ultimate Energy requirement after Potential (e.g. P4 -15%) */
  effectiveUltCost: number;
  /** Flat Combo Cooldown delta from Potentials (e.g. -2.0s) */
  potentialComboCdDelta: number;
  /** 源石技艺强度 */
  artsIntensity: number;
  /** 0.15 = 15% cooldown reduction */
  comboCdReduction: number;
  poiseBonus: number;
  brokenDmgBonus: number;
  normalAttackDmgBonus: number;
  battleSkillDmgBonus: number;
  comboSkillDmgBonus: number;
  ultSkillDmgBonus: number;
  allSkillDmgBonus: number;
  allDmgBonus: number;
  spellDmgBonus: number;
  elemDmgBonus: Record<CombatElement, number>;
  activeSuit: CombatEquipSuit | null;
  /** Special stance for 诀 (`阵诀 智` | `阵诀 意`) */
  activeStance: "阵诀 智" | "阵诀 意" | null;
  weaponSkillId: string;
  weaponSkillBb: Record<string, number>;
}

/**
 * Single canonical compiled skill specification per operator loadout.
 * Shared directly by BOTH the TypeScript step executor and the Rust WASM solver request,
 * eliminating duplicate blackboard extraction and positional magic arrays.
 */
export interface CompiledSkillCoeffs {
  attack_phys: boolean;
  battle_phys: boolean;
  combo_phys: boolean;
  ult_phys: boolean;

  attack_mult: number;
  attack_poise: number;
  attack_atb: number;
  attack_segments: number;
  attack_dur: number;
  plunge_mult: number;
  finisher_mult: number;

  battle_sp_cost: number;
  battle_mult: number;
  battle_poise: number;

  combo_base_cd: number;
  combo_mult: number;
  combo_poise: number;
  combo_usp: number;
  combo_atb: number;

  ult_base_cost: number;
  ult_cd: number;
  ult_mult: number;
  ult_poise: number;
  ult_atb: number;

  // Operator-specific resolved Battle Skill parameters
  sweetpie_base_mult: number;
  sweetpie_per_weapon_mult: number;
  sweetpie_burn_dur: number;

  laevat_base_mult: number;
  laevat_molten_mult: number;
  laevat_molten_usp: number;
  laevat_ult_base_mult: number;
  laevat_ult_molten_mult: number;
  laevat_ult_attack_mult: number;
  laevat_burn_dur: number;
  laevat_burn_extra_scaling: number;
  laevat_sp_return: number;
  laevat_ignore_fire_res: number;

  typhoea_battle_mult: number;
  typhoea_battle_atb: number;
  typhoea_base_usp: number;
  typhoea_per_stack_usp: number;
  typhoea_burst_rate: number;
  typhoea_arrow_enhance: number;
  typhoea_float_atk_up: number;
  typhoea_ult_rain_mult: number;

  jue_wisd_battle_mult: number;
  jue_will_battle_mult: number;

  zhuang_per_hit: number;
  zhuang_ult_per_hit: number;
  zhuang_ult_attack_mult: number;
  zhuang_conduct_bonus: number;
  zhuang_ult_conduct_bonus: number;
  zhuang_final_rate: number;
  zhuang_sp_return: number;
  zhuang_usp_per_sword: number;

  avywen_base_mult: number;
  avywen_per_lance_mult: number;
  avywen_strong_lance_mult: number;

  yvonne_consume_base_mult: number;
  yvonne_per_layer_mult: number;
  yvonne_usp_base: number;
  yvonne_usp_per_layer: number;
  yvonne_sp_return: number;
  yvonne_ult_dur: number;
  yvonne_ult_shot_mult: number;
  yvonne_ult_finisher_mult: number;
  yvonne_cryst_crit_dmg: number;
  yvonne_ult_p5_atk_up: number;
  yvonne_ult_p5_crit_dmg: number;

  tang_water_mult: number;
  tang_tornado_mult: number;
  tang_sp_return_1: number;
  tang_sp_return_2: number;
  tang_vuln_1: number;
  tang_vuln_2: number;

  ardelia_vuln: number;
  antal_vuln: number;
  xaihi_amp: number;
  liino_atk_up: number;
  liino_toggle_poise: number;
  jsspsi_ink_rate: number;
  jsspsi_ink_dur: number;
  bounda_bomb_dur: number;
  bounda_bomb_mult: number;
  lastrite_sp_return: number;
  lastrite_usp: number;
  lastrite_infuse_dur: number;
  arclight_consume_mult: number;
  arclight_consume_atb: number;
  wulfgard_consume_mult: number;
  pograni_sp_return: number;
  lifeng_vuln: number;
  lifeng_vuln_max_break: number;
  lifeng_knockdown_proc_mult: number;
  minghe_enhanced_mult: number;
  minghe_yinlei_mult: number;
  minghe_crush_amp: number;
  minghe_team_arts: number;
  minghe_arts_yinlei_rate: number;
  minghe_conduct_dur: number;
  mifu_s1_mult: number;
  mifu_s2_mult: number;
  mifu_s3_mult: number;
  mifu_s3_talent_mult: number;
  mifu_vuln: number;
  mifu_vuln_dur: number;
  mifu_p3_atk_up: number;
  rossi_base_mult: number;
  rossi_break_bonus_mult: number;
  rossi_base_usp: number;
  rossi_break_usp: number;
  rossi_sp_return: number;
  rossi_claw_dot_mult: number;
  rossi_claw_dur: number;
  rossi_claw_vuln: number;
  rossi_boil_mult: number;
  rossi_combo1_mult: number;
  rossi_combo2_base_mult: number;
  rossi_combo2_per_layer_mult: number;
  rossi_combo2_crit_rate: number;
  rossi_combo2_crit_dmg: number;
  purrche_counter_mult: number;
  mimino_combo_det_mult: number;
  mimino_combo_amp: number;
  mimino_cancel_mult: number;
  mimino_cancel_amp: number;
  mimino_cancel_poise: number;
  camille_vuln: number;
  generic_sp_return: number;

  // Operator-specific resolved Combo Skill parameters
  jue_prison_det_mult: number;
  jue_touch_mult: number;
  jue_boom_mult: number;
  jue_sp_return_wisd: number;
  jue_dur_wisd: number;
  jue_dur_will: number;
  jue_vuln_base: number;
  jue_vuln_per_will: number;
  jue_vuln_will_cap: number;

  jsspsi_combo_base_mult: number;
  jsspsi_combo_per_layer_mult: number;
  jsspsi_p2_base_atk: number;
  jsspsi_p2_per_layer_atk: number;
  jsspsi_p2_dur: number;

  camille_hunt_mult: number;
  camille_hunt_atb: number;
  camille_hunt_usp: number;
  camille_hunt_poise: number;

  perlica_conduct_dur: number;
  zhuang_ult_combo_mult: number;
  zhuang_usp_per_pulse: number;

  lastrite_combo_usp_base: number;
  lastrite_combo_usp_per_layer: number;
  lastrite_combo_base_mult: number;
  lastrite_combo_per_layer_mult: number;

  estella_frozen_bonus_mult: number;
  estella_vuln: number;

  // Operator-specific resolved Ultimate Skill parameters
  sweetpie_food_atb: number;
  typhoea_arrows_given: number;
  laevat_ult_dur: number;
  endmin_crystal_break_mult: number;
  aglina_vuln_base: number;
  aglina_vuln_per_break: number;

  jue_cluster_mult: number;
  jue_array_dur: number;
  jue_corrupt_dur: number;
  jue_p2_wisd_mult: number;
  jue_p2_will_mult: number;
  jue_p2_poise: number;

  tang_field_mult: number;
  tang_natural_wave_mult: number;
  tang_plunge_wave_mult: number;
  tang_plunge_poise: number;
  tang_graphic_dur: number;

  bounda_boom_bonus: number;
  camille_hunt_dur: number;
  xaihi_amp_base: number;
  xaihi_amp_per_wisd: number;
  xaihi_amp_cap: number;
  liino_high_song_dur: number;
  liino_ult_atk_up: number;
  liino_amp_per_will: number;
  antal_amp: number;
  jsspsi_amp: number;
  lastrite_ult_refund_usp: number;
  zhuang_ult_dur: number;
  yvonne_base_ult_mult: number;
  yvonne_frozen_bonus_mult: number;
  lifeng_combo_bonus_mult: number;
  rossi_ult_crit_dmg: number;
  akekuri_ult_atb: number;
  mimino_vuln_base: number;
  mimino_vuln_per_will: number;
  mimino_vuln_cap: number;
}

export function weaponRefineFromRanks(
  ranks: readonly [number, number, number]
): 1 | 2 | 3 | 4 | 5 | 6 {
  const r = Math.round((ranks[2] ?? 4) - 3);
  return Math.max(1, Math.min(6, r)) as 1 | 2 | 3 | 4 | 5 | 6;
}

export function weaponRanksFromRefine(
  refine: 1 | 2 | 3 | 4 | 5 | 6
): [number, number, number] {
  return [9, 9, 3 + refine];
}

/**
 * Exact multi-source panel stat calculation following official TableCfg BattleConst.
 * Optional `squadContext` enables cross-operator passive aura talents (e.g. 洁尔佩塔 信使的歌声 +7%/+12% 充能效率).
 */
export function computeOperatorPanelStats(
  loadout: OperatorCombatLoadout,
  squadContext?: readonly (string | OperatorCombatLoadout)[]
): OperatorPanelStats | null {
  const op = COMBAT_CATALOG.operators[loadout.operatorName];
  if (!op) return null;

  const lvIdx = Math.max(0, Math.min(89, Math.round(loadout.level) - 1));
  const baseOpAtk = op.baseCurves.atk[lvIdx] ?? 300;
  let hp = op.baseCurves.hp[lvIdx] ?? 5000;
  const rawAttrs: Record<AttrKey, number> = {
    str: op.baseCurves.str[lvIdx] ?? 100,
    agi: op.baseCurves.agi[lvIdx] ?? 100,
    wisd: op.baseCurves.wisd[lvIdx] ?? 100,
    will: op.baseCurves.will[lvIdx] ?? 100,
  };

  for (let s = 0; s < Math.min(4, loadout.elite); s++) {
    rawAttrs[op.mainAttr] += op.attrNodeBonuses[s] ?? 0;
  }

  let ultCostMult = 1.0;
  let potentialComboCdDelta = 0;
  const potLv = Math.max(0, Math.min(5, Math.round(loadout.potential ?? 0)));

  const pctAttrs: Record<AttrKey, number> = {
    str: 0,
    agi: 0,
    wisd: 0,
    will: 0,
  };

  let permanentAtkPct = loadout.extraAtkPct / 100;
  let flatAtk = 0;
  let critRate = 0.05 + loadout.extraCritRate / 100;
  const critDmg = 0.5 + loadout.extraCritDmg / 100;
  let ultChargeEff = 1.0 + loadout.extraUltCharge / 100;
  let artsIntensity = loadout.extraArtsIntensity;
  let comboCdReduction = 0;
  let poiseBonus = 0;
  let brokenDmgBonus = 0;
  let normalAttackDmgBonus = 0;
  let battleSkillDmgBonus = 0;
  let comboSkillDmgBonus = 0;
  let ultSkillDmgBonus = 0;
  let allSkillDmgBonus = 0;
  let allDmgBonus = 0;
  let spellDmgBonus = 0;
  const elemDmgBonus: Record<CombatElement, number> = {
    Physical: 0,
    Fire: 0,
    Pulse: 0,
    Cryst: 0,
    Natural: 0,
  };
  elemDmgBonus[op.element] += loadout.extraElemDmg / 100;

  // Cross-operator field passive aura: 洁尔佩塔 信使的歌声 (近卫=1 / 术师=5 / 辅助=6 终结技充能效率+7%, P3加强至+12%)
  const aglinaEntry = squadContext?.find((item) =>
    typeof item === "string"
      ? item === "洁尔佩塔"
      : item.operatorName === "洁尔佩塔"
  );
  if (aglinaEntry && [1, 5, 6].includes(op.profession)) {
    const aglinaPot =
      typeof aglinaEntry === "string" ? 0 : (aglinaEntry.potential ?? 0);
    ultChargeEff += aglinaPot >= 3 ? 0.12 : 0.07;
  }

  // Operator Potentials P1..P5 permanent attribute & parameter modifiers
  if (potLv > 0 && op.potentials) {
    for (const p of op.potentials) {
      if (p.level > potLv) continue;
      if (p.ultCostMult && p.ultCostMult > 0) {
        ultCostMult *= p.ultCostMult;
      }
      if (p.comboCdDelta) {
        potentialComboCdDelta += p.comboCdDelta;
      }
      for (const am of p.attrMods ?? []) {
        switch (am.attr) {
          case "Str":
            rawAttrs.str += am.value;
            break;
          case "Agi":
            rawAttrs.agi += am.value;
            break;
          case "Wisd":
            rawAttrs.wisd += am.value;
            break;
          case "Will":
            rawAttrs.will += am.value;
            break;
          case "MaxHp":
            if (am.value < 5) hp *= 1 + am.value;
            else hp += am.value;
            break;
          case "CriticalRate":
            critRate += am.value;
            break;
          case "NormalAttackDamageIncrease":
            normalAttackDmgBonus += am.value;
            break;
          case "NormalSkillDamageIncrease":
            battleSkillDmgBonus += am.value;
            break;
          case "PhysicalDamageIncrease":
            elemDmgBonus.Physical += am.value;
            break;
          case "FireDamageIncrease":
            elemDmgBonus.Fire += am.value;
            break;
          case "PulseDamageIncrease":
            elemDmgBonus.Pulse += am.value;
            break;
          case "CrystDamageIncrease":
            elemDmgBonus.Cryst += am.value;
            break;
          case "NaturalDamageIncrease":
            elemDmgBonus.Natural += am.value;
            break;
          case "PhysicalAndSpellInflictionEnhance":
            artsIntensity += am.value;
            break;
        }
      }
    }
  }

  // Weapon base ATK + 3 passive skills
  const wpn = COMBAT_CATALOG.weapons[loadout.weaponId];
  const wLvIdx = Math.max(0, Math.min(89, Math.round(loadout.weaponLevel) - 1));
  const baseWeaponAtk = wpn ? (wpn.baseAtk[wLvIdx] ?? 400) : 0;
  let weaponSkillId = "";
  let weaponSkillBb: Record<string, number> = {};

  if (wpn) {
    wpn.skills.forEach((sk, idx) => {
      const rank = Math.max(
        1,
        Math.min(sk.ranks.length, Math.round(loadout.weaponRanks[idx] ?? 4))
      );
      const bb = sk.ranks[rank - 1] ?? {};
      if (idx === 2) {
        weaponSkillId = sk.id;
        weaponSkillBb = bb;
      }

      const firstClause = sk.rawDesc.split(/[。\n]/)[0] ?? "";
      const isPermKey = (key: string): boolean => {
        if (idx < 2) return true;
        if (
          firstClause.includes("施放") ||
          firstClause.includes("造成") ||
          firstClause.includes("受到") ||
          firstClause.includes("消耗") ||
          firstClause.includes("通过")
        ) {
          return false;
        }
        return firstClause.includes(`{${key}`);
      };

      if (bb.str && isPermKey("str")) rawAttrs.str += bb.str;
      if (bb.agi && isPermKey("agi")) rawAttrs.agi += bb.agi;
      if (bb.wisd && isPermKey("wisd")) rawAttrs.wisd += bb.wisd;
      if (bb.will && isPermKey("will")) rawAttrs.will += bb.will;
      if (bb.mainattr && isPermKey("mainattr")) rawAttrs[op.mainAttr] += bb.mainattr;
      if (bb.primary_attr_up && isPermKey("primary_attr_up")) {
        pctAttrs[op.mainAttr] += bb.primary_attr_up;
      }
      if (bb.second_attr_up && isPermKey("second_attr_up")) {
        pctAttrs[op.subAttr] += bb.second_attr_up;
      }
      if (bb.all_attr_up && isPermKey("all_attr_up")) {
        pctAttrs.str += bb.all_attr_up;
        pctAttrs.agi += bb.all_attr_up;
        pctAttrs.wisd += bb.all_attr_up;
        pctAttrs.will += bb.all_attr_up;
      }

      const addWeaponAtkBonus = (val: number) => {
        if (val < 2) permanentAtkPct += val;
        else flatAtk += val;
      };
      if (bb.atk && isPermKey("atk")) addWeaponAtkBonus(bb.atk);
      if (bb.atk_up && isPermKey("atk_up")) addWeaponAtkBonus(bb.atk_up);
      if (bb.atk_up1 && isPermKey("atk_up1")) addWeaponAtkBonus(bb.atk_up1);
      if (bb.crirate && isPermKey("crirate")) critRate += bb.crirate;
      if (bb.crit_up && isPermKey("crit_up")) critRate += bb.crit_up;
      if (bb.usgs && isPermKey("usgs")) ultChargeEff += bb.usgs;
      if (bb.usp && isPermKey("usp")) ultChargeEff += bb.usp;
      if (bb.ultimate_gain_up && isPermKey("ultimate_gain_up")) {
        ultChargeEff += bb.ultimate_gain_up;
      }
      if (bb.physpell && isPermKey("physpell")) artsIntensity += bb.physpell;
      if (bb.phy_spell_up && isPermKey("phy_spell_up")) {
        artsIntensity += bb.phy_spell_up;
      }
      if (bb.poise_up && isPermKey("poise_up")) poiseBonus += bb.poise_up;

      if (bb.phydam && isPermKey("phydam")) elemDmgBonus.Physical += bb.phydam;
      if (bb.phy_dmg_up && isPermKey("phy_dmg_up")) {
        elemDmgBonus.Physical += bb.phy_dmg_up;
      }
      if (bb.phy_damage_up && isPermKey("phy_damage_up")) {
        elemDmgBonus.Physical += bb.phy_damage_up;
      }
      if (bb.firedam && isPermKey("firedam")) elemDmgBonus.Fire += bb.firedam;
      if (bb.fire_dmg_up && isPermKey("fire_dmg_up")) {
        elemDmgBonus.Fire += bb.fire_dmg_up;
      }
      if (bb.electrondam && isPermKey("electrondam")) {
        elemDmgBonus.Pulse += bb.electrondam;
      }
      if (bb.pulse_dmg_up && isPermKey("pulse_dmg_up")) {
        elemDmgBonus.Pulse += bb.pulse_dmg_up;
      }
      if (bb.crystdam && isPermKey("crystdam")) elemDmgBonus.Cryst += bb.crystdam;
      if (bb.cryst_dmg_up && isPermKey("cryst_dmg_up")) {
        elemDmgBonus.Cryst += bb.cryst_dmg_up;
      }
      if (bb.naturaldam && isPermKey("naturaldam")) {
        elemDmgBonus.Natural += bb.naturaldam;
      }
      if (bb.nature_dmg_up && isPermKey("nature_dmg_up")) {
        elemDmgBonus.Natural += bb.nature_dmg_up;
      }
      if (bb.spelldam && isPermKey("spelldam")) spellDmgBonus += bb.spelldam;
      if (bb.spell_dmg_up && isPermKey("spell_dmg_up")) {
        spellDmgBonus += bb.spell_dmg_up;
      }
      if (bb.normal_atk_up && isPermKey("normal_atk_up")) {
        normalAttackDmgBonus += bb.normal_atk_up;
      }
      if (bb.combo_dmg_up && isPermKey("combo_dmg_up")) {
        comboSkillDmgBonus += bb.combo_dmg_up;
      }
      if (bb.dmg_up && isPermKey("dmg_up")) {
        allSkillDmgBonus += bb.dmg_up;
      }
    });
  }

  // 4 T4 Equipment Pieces (+0..+3 forging)
  const suitCounts = new Map<string, number>();
  const forgeIdx = Math.max(0, Math.min(3, loadout.equipForge));
  for (const eid of loadout.equipIds) {
    const eq = EQUIP_BY_ID.get(eid);
    if (!eq) continue;
    if (eq.suitId) {
      suitCounts.set(eq.suitId, (suitCounts.get(eq.suitId) ?? 0) + 1);
    }
    for (const m of eq.mods) {
      const val = m.values[forgeIdx] ?? m.values[0] ?? 0;
      switch (m.attr) {
        case "Str":
          rawAttrs.str += val;
          break;
        case "Agi":
          rawAttrs.agi += val;
          break;
        case "Wisd":
          rawAttrs.wisd += val;
          break;
        case "Will":
          rawAttrs.will += val;
          break;
        case "Main":
          if (val < 2) pctAttrs[op.mainAttr] += val;
          else rawAttrs[op.mainAttr] += val;
          break;
        case "Sub":
          if (val < 2) pctAttrs[op.subAttr] += val;
          else rawAttrs[op.subAttr] += val;
          break;
        case "Atk":
          if (val < 2) permanentAtkPct += val;
          else flatAtk += val;
          break;
        case "MaxHp":
          if (val < 5) hp *= 1 + val;
          else hp += val;
          break;
        case "CriticalRate":
          critRate += val;
          break;
        case "UltimateSpGainScalar":
          ultChargeEff += val;
          break;
        case "PhysicalAndSpellInflictionEnhance":
          artsIntensity += val;
          break;
        case "NormalAttackDamageIncrease":
          normalAttackDmgBonus += val;
          break;
        case "NormalSkillDamageIncrease":
          battleSkillDmgBonus += val;
          break;
        case "ComboSkillDamageIncrease":
          comboSkillDmgBonus += val;
          break;
        case "UltimateSkillDamageIncrease":
          ultSkillDmgBonus += val;
          break;
        case "AllSkillDamageIncrease":
          allSkillDmgBonus += val;
          break;
        case "SpellDamageIncrease":
          spellDmgBonus += val;
          break;
        case "PhysicalDamageIncrease":
          elemDmgBonus.Physical += val;
          break;
        case "FireAndNaturalDamageIncrease":
          elemDmgBonus.Fire += val;
          elemDmgBonus.Natural += val;
          break;
        case "CrystAndPulseDamageIncrease":
          elemDmgBonus.Cryst += val;
          elemDmgBonus.Pulse += val;
          break;
        case "DamageToBrokenUnitIncrease":
          brokenDmgBonus += val;
          break;
      }
    }
  }

  let activeSuit: CombatEquipSuit | null = null;
  for (const [sid, cnt] of suitCounts.entries()) {
    const suit = COMBAT_CATALOG.suits[sid];
    if (suit && cnt >= suit.equipCount) {
      activeSuit = suit;
      break;
    }
  }

  if (activeSuit) {
    const bb = activeSuit.bb;
    if (bb.str_up) rawAttrs.str += bb.str_up;
    if (bb.agi_up) rawAttrs.agi += bb.agi_up;
    if (bb.wisd_up) rawAttrs.wisd += bb.wisd_up;
    if (bb.will_up) rawAttrs.will += bb.will_up;
    if (bb.hp_up) hp += bb.hp_up;
    if (bb.comboskill_cooldown) {
      comboCdReduction += Math.max(0, 1 - bb.comboskill_cooldown);
    }
    if (bb.ultimate_gain_up) ultChargeEff += bb.ultimate_gain_up;
    if (bb.phy_spell_up && activeSuit.id !== "suit_spellburst") {
      artsIntensity += bb.phy_spell_up;
    }
    if (bb.crit_up) critRate += bb.crit_up;
    if (bb.poise_up) poiseBonus += bb.poise_up;

    if (activeSuit.id === "suit_agi01" && bb.phy_dmg_up) {
      elemDmgBonus.Physical += bb.phy_dmg_up;
    } else if (activeSuit.id === "suit_wisd01" && bb.spell_dmg_up) {
      spellDmgBonus += bb.spell_dmg_up;
    } else if (activeSuit.id === "suit_atk01" && bb.dmg_up) {
      allSkillDmgBonus += bb.dmg_up;
    } else if (
      [
        "suit_atk02",
        "suit_attri01",
        "suit_crush_fracture",
        "suit_expend_spell01",
        "suit_poise01",
      ].includes(activeSuit.id) &&
      bb.atk_up
    ) {
      permanentAtkPct += bb.atk_up;
    } else if (activeSuit.id === "suit_burst01" && bb.skill_dmg_up) {
      allSkillDmgBonus += bb.skill_dmg_up;
    } else if (activeSuit.id === "suit_generaltype" && bb.dmg_up) {
      allDmgBonus += bb.dmg_up;
    } else if (activeSuit.id === "suit_spellburst" && bb.spell_dmg_up) {
      spellDmgBonus += bb.spell_dmg_up;
    }
  }

  const str = Math.floor(rawAttrs.str * (1 + pctAttrs.str));
  const agi = Math.floor(rawAttrs.agi * (1 + pctAttrs.agi));
  const wisd = Math.floor(rawAttrs.wisd * (1 + pctAttrs.wisd));
  const will = Math.floor(rawAttrs.will * (1 + pctAttrs.will));
  const finalAttrs: Record<AttrKey, number> = { str, agi, wisd, will };

  // Operator permanent passive panel talents
  if (op.name === "黎风" && loadout.elite >= 1) {
    const rate =
      (loadout.elite >= 2 ? 0.0015 : 0.001) +
      ((loadout.potential ?? 0) >= 3 ? 0.0005 : 0);
    permanentAtkPct += (wisd + will) * rate;
  }
  if (op.name === "佩丽卡" && loadout.elite >= 1) {
    brokenDmgBonus += loadout.elite >= 2 ? 0.3 : 0.2;
  }

  const mainStatVal = finalAttrs[op.mainAttr];
  const subStatVal = finalAttrs[op.subAttr];
  const { atkRateOfMain, atkRateOfSub } = COMBAT_CATALOG.battleConst;
  const abilityAtkScalar =
    mainStatVal * atkRateOfMain + subStatVal * atkRateOfSub;
  const baseAtkTotal = baseOpAtk + baseWeaponAtk;
  const panelAtk =
    (baseAtkTotal * (1 + permanentAtkPct) + flatAtk) * (1 + abilityAtkScalar);

  hp += str * 5;
  const activeStance =
    op.name === "诀" ? (wisd >= will ? "阵诀 智" : "阵诀 意") : null;

  const baseUltCost = Math.max(60, op.skills.ultimate.ultCost || 100);
  const effectiveUltCost = Math.round(baseUltCost * ultCostMult * 10) / 10;

  return {
    operatorName: op.name,
    element: op.element,
    mainAttr: op.mainAttr,
    subAttr: op.subAttr,
    baseOpAtk: Math.round(baseOpAtk),
    baseWeaponAtk,
    baseAtkTotal: Math.round(baseAtkTotal),
    hp: Math.round(hp),
    str,
    agi,
    wisd,
    will,
    mainStatVal,
    subStatVal,
    abilityAtkScalar,
    permanentAtkPct,
    flatAtk,
    panelAtk,
    critRate: Math.max(0, Math.min(1, critRate)),
    critDmg,
    ultChargeEff,
    effectiveUltCost,
    potentialComboCdDelta,
    artsIntensity: Math.round(artsIntensity),
    comboCdReduction,
    poiseBonus,
    brokenDmgBonus,
    normalAttackDmgBonus,
    battleSkillDmgBonus,
    comboSkillDmgBonus,
    ultSkillDmgBonus,
    allSkillDmgBonus,
    allDmgBonus,
    spellDmgBonus,
    elemDmgBonus,
    activeSuit,
    activeStance,
    weaponSkillId,
    weaponSkillBb,
  };
}

/**
 * Compiles all resolved skill multipliers, SP/USP parameters, poise values, and cooldowns
 * for an operator loadout at its current skill levels and potential.
 */
export function compileOperatorSkillSpec(
  loadout: OperatorCombatLoadout,
  panel?: OperatorPanelStats | null
): CompiledSkillCoeffs {
  const opName = loadout.operatorName;
  const op = COMBAT_CATALOG.operators[opName];
  const pot = loadout.potential ?? 0;

  // 1. Attack chain, plunge & finisher
  const atkLvIdx = Math.max(0, Math.min(11, loadout.skillLevels[0] - 1));
  let attackMult = 0;
  let attackPoise = 17;
  let attackAtb = 19;
  let attackSegments = 0;
  let plungeMult = 1.8;
  let finisherMult = 9.0;
  if (op) {
    for (const sub of op.skills.attack.subSkills) {
      const sbb = sub.levels[atkLvIdx] ?? {};
      if (sub.id.includes("plunging")) {
        plungeMult = sbb.display_atk_scale ?? sbb.atk_scale ?? 1.8;
        continue;
      }
      if (sub.id.includes("power")) {
        finisherMult = sbb.atk_scale ?? 9.0;
        continue;
      }
      if (sub.id.startsWith("attack")) {
        attackSegments += 1;
      }
      attackMult += sbb.display_atk_scale ?? sbb.atk_scale ?? 0;
      if (sbb.poise || sbb.attack_poise) {
        attackPoise = sbb.poise ?? sbb.attack_poise;
      }
      if (sbb.atb) attackAtb = sbb.atb;
    }
  }
  if (attackSegments <= 0) attackSegments = 4;
  if (attackMult <= 0) attackMult = 3.2;

  // Per-weapon-class & per-segment-count realistic Endfield normal attack chain + Final Strike duration
  const wpnType = op?.weaponType ?? 1;
  let attackDur = 2.85;
  if (wpnType === 3) {
    // Greatsword / Heavy Brush: weighty cleaves + heavy final strike
    attackDur =
      attackSegments <= 3
        ? 2.95
        : attackSegments === 4
          ? attackPoise >= 22
            ? 3.45
            : 3.3
          : 3.15;
  } else if (wpnType === 5) {
    // Polearm
    attackDur = attackSegments <= 4 ? 2.85 : 3.05;
  } else if (wpnType === 2) {
    // Arts Unit
    attackDur = attackSegments <= 4 ? 2.8 : 3.05;
  } else if (wpnType === 6) {
    // Dual Pistols / Rotary Gun
    attackDur = attackSegments <= 4 ? 2.6 : 2.9;
  } else {
    // 1H Sword
    attackDur =
      attackSegments <= 3 ? 2.35 : attackSegments === 4 ? 2.55 : 2.8;
  }

  // 2. Battle skill
  const bLv = loadout.skillLevels[1];
  const bbb = getSkillBlackboard(op?.skills.battle, 0, bLv, opName, pot, "battle");
  const bSub1 = getSkillBlackboard(op?.skills.battle, 1, bLv, opName, pot, "battle");
  const bSub2 = getSkillBlackboard(op?.skills.battle, 2, bLv, opName, pot, "battle");
  let battleMult =
    bbb.atk_scale_display ??
    bbb.display_atk_scale ??
    (bbb.atk_scale ?? 0) + (bbb.atk_scale2 ?? 0) + (bbb.atk_scale_1 ?? 0);

  if (opName === "洁尔佩塔") {
    battleMult =
      (bbb.display_atk_scale_pull ?? 2.19) + (bbb.atk_scale_explosion ?? 1.3);
  } else if (opName === "别礼") {
    battleMult = bbb.atk_scale ?? 3.2;
  } else if (opName === "骏卫") {
    battleMult = (bbb.atk_scale ?? 1.92) + (bbb.atk_scale2 ?? 2.38);
  } else if (opName === "黎风") {
    battleMult = (bbb.atk_scale ?? 0.86) * 2 + (bbb.atk_scale2 ?? 2.68);
  } else if (opName === "艾尔黛拉") {
    battleMult = bbb.atk_scale ?? 3.2;
  } else if (opName === "安塔尔") {
    battleMult = bbb.atk_scale ?? 2.0;
  } else if (opName === "梨诺") {
    battleMult = bbb.display_atk_scale ?? 2.4;
  } else if (opName === "祀") {
    battleMult = bbb.display_atk_scale ?? 1.0;
  } else if (opName === "阿列什") {
    battleMult = bbb.atk_scale ?? 4.5;
  } else if (opName === "弧光") {
    battleMult = bbb.atk_scale ?? 1.01;
  } else if (opName === "狼卫") {
    battleMult = bbb.display_atk_scale ?? 2.3;
  } else if (opName === "管理员") {
    battleMult = bbb.atk_scale ?? 3.5;
  } else if (opName === "明河") {
    battleMult = bbb.display_atk_scale ?? 3.5;
  } else if (opName === "弭弗") {
    battleMult = bbb.atk_scale ?? 1.5;
  } else if (opName === "噗切娜") {
    battleMult = 0;
  } else if (opName === "米米诺") {
    battleMult = bbb.atk_scale ?? 1.0;
  }

  const typhoeaF1 =
    opName === "提弗洛斯"
      ? getSkillBlackboard(op?.skills.battle, 3, bLv, opName, pot, "battle")
      : {};
  const typhoeaF5 =
    opName === "提弗洛斯"
      ? getSkillBlackboard(op?.skills.battle, 7, bLv, opName, pot, "battle")
      : {};

  // 3. Combo skill
  const cLv = loadout.skillLevels[2];
  const cbb = getSkillBlackboard(op?.skills.combo, 0, cLv, opName, pot, "combo");
  const cbb2 =
    opName === "卡缪" || opName === "洛茜"
      ? getSkillBlackboard(op?.skills.combo, 1, cLv, opName, pot, "combo")
      : {};
  let comboMult =
    cbb.display_atk_scale ??
    cbb.atk_scale_display ??
    (cbb.atk_scale ?? 0) + (cbb.atk_scale2 ?? 0) + (cbb.atk_scale_boom ?? 0);
  let comboUsp = cbb.usp ?? cbb.usp_normal ?? 10;
  let comboAtb = cbb.atb ?? 0;

  if (opName === "小刻") {
    comboMult = cbb.atk_scale ?? 0.7;
    comboAtb = cbb.atb ?? 12;
    comboUsp = cbb.usp ?? 5;
  } else if (opName === "提弗洛斯") {
    comboMult = (cbb.atk_scale ?? 2.0) + (cbb.atk_scale_persistent ?? 1.0) * 3;
  } else if (opName === "梨诺") {
    comboMult = cbb.display_atk_scale ?? 3.6;
    comboUsp = cbb.usp ?? 20;
  } else if (opName === "米米诺") {
    comboMult = cbb.display_atk_scale ?? 3.2;
  } else if (opName === "弭弗") {
    comboMult = cbb.display_atk_scale ?? 2.5;
  } else if (opName === "卡缪") {
    comboMult = (cbb.display_atk_scale ?? 3.0) * (pot >= 3 ? 1.3 : 1.0);
    comboAtb = Math.round((cbb.atb ?? 20) * 10) / 10;
  } else if (opName === "莱万汀") {
    comboMult = cbb.atk_scale ?? 5.4;
    comboUsp = cbb.usp_1_display ?? 25;
  } else if (opName === "管理员") {
    comboMult = cbb.atk_scale ?? 1.0;
  } else if (opName === "洁尔佩塔") {
    comboMult = cbb.atk_scale ?? 3.15;
  } else if (opName === "佩丽卡") {
    comboMult = cbb.atk_scale ?? 1.8;
  } else if (opName === "艾尔黛拉") {
    comboMult = (cbb.atk_scale ?? 1.0) + (cbb.atk_scale_boom ?? 2.5);
  } else if (opName === "艾维文娜") {
    comboMult = cbb.atk_scale ?? 3.8;
  } else if (opName === "庄方宜") {
    comboMult = cbb.atk_scale ?? 3.6;
  } else if (opName === "汤汤") {
    comboMult = cbb.atk_scale ?? 2.4;
  } else if (opName === "伊冯") {
    comboMult =
      (cbb.atk_scale_tick ?? 1.0) * (cbb.maxcnt ?? 4) +
      (cbb.atk_scale_boom ?? 2.0);
    comboUsp = (cbb.usp ?? 10) + (cbb.usp_extra ?? 10);
  } else if (opName === "赛希") {
    comboMult = cbb.atk_scale ?? 2.4;
  } else if (opName === "弧光") {
    comboMult = cbb.display_atk_scale ?? 3.5;
    comboAtb = cbb.atb ?? 10;
    comboUsp = cbb.usp ?? 5;
  } else if (opName === "大潘") {
    comboMult = cbb.atk_scale ?? 6.5;
  } else if (opName === "骏卫") {
    comboMult =
      (cbb.atk_scale ?? 0.95) +
      (cbb.atk_scale2 ?? 1.22) +
      (cbb.atk_scale4 ?? 2.97);
    comboAtb = Math.round((cbb.atb4 ?? 23) * (cbb.atb_ratio ?? 1));
  } else if (opName === "黎风") {
    comboMult = (cbb.atk_scale ?? 1.05) + (cbb.atk_scale2 ?? 3.75);
  } else if (opName === "明河") {
    comboMult = cbb.display_atk_scale ?? 3.6;
  } else if (opName === "洛茜") {
    comboMult = cbb.atk_scale ?? 1.5;
    comboUsp = cbb.usp ?? 10;
  } else if (opName === "噗切娜") {
    comboMult =
      (cbb.atk_scale_boom ?? 3.0) * (pot >= 3 ? 1.2 : 1.0) +
      (cbb.display_atk_scale_blackhole ?? 1.5) * 0.5;
    comboUsp = cbb.usp ?? cbb.display_usp ?? 10;
  } else if (opName === "埃特拉") {
    comboMult = cbb.atk_scale ?? 3.6;
  } else if (opName === "陈千语") {
    comboMult = cbb.atk_scale ?? 2.7;
  } else if (opName === "狼卫") {
    comboMult = cbb.atk_scale ?? 1.35;
  } else if (opName === "萤石") {
    comboMult = cbb.atk_scale ?? 3.8;
    comboAtb = cbb.atb ?? 10;
  } else if (opName === "安塔尔") {
    comboMult = cbb.atk_scale ?? 3.4;
  }

  let potComboCdDelta = panel?.potentialComboCdDelta ?? 0;
  if (panel == null && pot > 0 && op?.potentials) {
    for (const p of op.potentials) {
      if (p.level <= pot && p.comboCdDelta) {
        potComboCdDelta += p.comboCdDelta;
      }
    }
  }
  const comboBaseCd = Math.max(
    1.5,
    getSkillCooldown(op?.skills.combo, cLv) + potComboCdDelta
  );

  // 4. Ultimate skill
  const uLv = loadout.skillLevels[3];
  const ubb = getSkillBlackboard(
    op?.skills.ultimate,
    0,
    uLv,
    opName,
    pot,
    "ultimate"
  );
  const ubb2 =
    opName === "诀"
      ? getSkillBlackboard(op?.skills.ultimate, 1, uLv, opName, pot, "ultimate")
      : {};
  let ultMult =
    ubb.display_atk_scale ??
    (ubb.atk_scale ?? 0) +
      (ubb.atk_scale_1 ?? 0) +
      (ubb.atk_scale_2 ?? 0) +
      (ubb.atk_scale_3 ?? 0) +
      (ubb.atk_scale1 ?? 0) +
      (ubb.atk_scale2 ?? 0) +
      (ubb.atk_scale3 ?? 0) +
      (ubb.atk_scale4 ?? 0);
  let ultAtb = ubb.atb ?? 0;

  if (opName === "小刻") {
    ultMult =
      (ubb.atk_scale ?? 1.6) +
      (ubb.atk_scale_2 ?? 2.0) +
      (ubb.atk_scale_3 ?? 2.4);
    ultAtb = ubb.atb ?? 30;
  } else if (opName === "提弗洛斯") {
    const p5Mult = ubb.potential_damge_up ?? (pot >= 5 ? 1.2 : 1.0);
    ultMult =
      ((ubb.atk_scale_main ?? 3.0) + (ubb.atk_scale_center ?? 2.0)) * p5Mult;
  } else if (
    opName === "莱万汀" ||
    opName === "伊冯" ||
    opName === "赛希" ||
    opName === "安塔尔" ||
    opName === "庄方宜" ||
    opName === "秋栗"
  ) {
    ultMult = 0;
  } else if (opName === "管理员") {
    ultMult = ubb.atk_scale ?? 8.0;
  } else if (opName === "洁尔佩塔") {
    ultMult = ubb.atk_scale ?? 7.5;
  } else if (opName === "诀") {
    ultMult = ubb.atk_scale ?? 1.8;
  } else if (opName === "汤汤") {
    ultMult = ubb.display_atk_scale ?? 3.2;
  } else if (opName === "萤石") {
    ultMult =
      (ubb.atk_scale1 ?? 2.5) +
      (ubb.atk_scale2 ?? 2.5) +
      (ubb.atk_scale3 ?? 2.5) +
      (ubb.atk_scale4 ?? 2.5);
  } else if (opName === "卡缪") {
    ultMult = ubb.display_atk_scale ?? 6.0;
    ultAtb = ubb.atb ?? 40;
  } else if (opName === "弭弗") {
    ultMult = (ubb.atk_scale ?? 2.03) + (ubb.atk_scale2 ?? 4.97);
  } else if (opName === "明河") {
    ultMult =
      (ubb.display_atk_scale ?? 1.75) +
      (ubb.atk_scale2 ?? 5.0) +
      (ubb.atk_scale3 ?? 7.5);
  } else if (opName === "梨诺") {
    ultMult = (ubb.atk_scale_2 ?? 6.4) + (ubb.display_atk_scale ?? 3.2);
  } else if (opName === "祀") {
    ultMult = (ubb.atk_scale ?? 0.4) * 8 + (ubb.atk_scale_2 ?? 1.8);
  } else if (opName === "别礼") {
    ultMult = (ubb.atk_scale ?? 4.0) * 2 + (ubb.atk_scale2 ?? 8.0);
  } else if (opName === "弧光") {
    ultMult = (ubb.atk_scale1 ?? 3.5) + (ubb.atk_scale2 ?? 5.5);
  } else if (opName === "艾维文娜") {
    ultMult = ubb.atk_scale ?? 9.5;
  } else if (opName === "黎风") {
    ultMult = (ubb.atk_scale1 ?? 4.0) + (ubb.atk_scale2 ?? 4.0);
  } else if (opName === "大潘") {
    ultMult = (ubb.atk_scale_loop ?? 0.5) * 6 + (ubb.atk_scale_end ?? 4.0);
  } else if (opName === "骏卫") {
    ultMult = ubb.atk_scale_rush ?? 3.0;
  } else if (opName === "陈千语") {
    ultMult = (ubb.atk_scale1 ?? 0.81) * 6 + (ubb.atk_scale2 ?? 10.23);
  } else if (opName === "洛茜") {
    ultMult =
      ((ubb.display_atk_scale_1_max ?? 6.0) +
        (ubb.atk_scale_2 ?? 2.5) +
        (ubb.atk_scale_3 ?? 7.5)) *
      (ubb.potential_5_damage_scale ?? 1.0);
  } else if (opName === "米米诺") {
    ultMult =
      ((ubb.atk_scale ?? 2.4) + (ubb.display_atk_scale ?? 13.2)) *
      (pot >= 5 ? 1.2 : 1.0);
  } else if (opName === "阿列什") {
    ultMult = ubb.atk_scale ?? 9.8;
    ultAtb = ubb.atb ?? 25;
  } else if (opName === "噗切娜") {
    ultMult =
      (ubb.atk_scale ?? 3.0) * 2 +
      (ubb.atk_scale_ult ?? 6.0) * (pot >= 5 ? 1.2 : 1.0) * 0.5;
  } else if (opName === "狼卫") {
    ultMult = ubb.display_atk_scale ?? 3.6;
  }

  let laevatUltAtkMult = 10.44;
  if (opName === "莱万汀" && op) {
    let sum = 0;
    for (let i = 1; i <= 4; i++) {
      const uSub = getSkillBlackboard(
        op.skills.ultimate,
        i,
        uLv,
        opName,
        pot,
        "ultimate"
      );
      sum += uSub.display_atk_scale ?? uSub.atk_scale ?? 0;
    }
    if (sum > 0) laevatUltAtkMult = sum * (pot >= 5 ? 1.2 : 1.0);
  }

  let zhuangUltAtkMult = 6.6;
  if (opName === "庄方宜" && op) {
    let sum = 0;
    for (let i = 1; i <= 3; i++) {
      const zSub = getSkillBlackboard(
        op.skills.ultimate,
        i,
        uLv,
        opName,
        pot,
        "ultimate"
      );
      sum += zSub.display_atk_scale ?? zSub.atk_scale ?? 0;
    }
    if (sum > 0) zhuangUltAtkMult = sum;
  }

  const elite = loadout.elite ?? 4;
  const typhoeaP5Mult = ubb.potential_damge_up ?? (pot >= 5 ? 1.2 : 1.0);

  return {
    attack_phys: Boolean(op?.skills.attack.desc.includes("物理伤害")),
    battle_phys: Boolean(op?.skills.battle.desc.includes("物理伤害")),
    combo_phys: Boolean(op?.skills.combo.desc.includes("物理伤害")),
    ult_phys: Boolean(op?.skills.ultimate.desc.includes("物理伤害")),

    attack_mult: attackMult,
    attack_poise: attackPoise,
    attack_atb: attackAtb,
    attack_segments: attackSegments,
    attack_dur: attackDur,
    plunge_mult: plungeMult,
    finisher_mult: finisherMult,

    battle_sp_cost: op?.skills.battle.spCost || 100,
    battle_mult: battleMult,
    battle_poise: bbb.display_poise ?? bbb.poise2 ?? bbb.poise ?? 10,

    combo_base_cd: comboBaseCd,
    combo_mult: comboMult,
    combo_poise: cbb.display_poise ?? cbb.poise ?? 8,
    combo_usp: comboUsp,
    combo_atb: comboAtb,

    ult_base_cost: Math.max(60, op?.skills.ultimate.ultCost || 100),
    ult_cd: op?.skills.ultimate.cd || 15,
    ult_mult: ultMult,
    ult_poise: ubb.poise2 ?? ubb.display_poise ?? ubb.poise3 ?? ubb.poise ?? 20,
    ult_atb: ultAtb,

    sweetpie_base_mult: bbb.atk_scale_display ?? 3.0,
    sweetpie_per_weapon_mult: bbb.atk_scale_per_weapon ?? 1.0,
    sweetpie_burn_dur: bbb.duration_burning ?? 5,

    laevat_base_mult:
      (bbb.atk_scale ?? 1.4) + (bbb.atk_scale_2 ?? 0.14) * (bbb.count ?? 4),
    laevat_molten_mult: (bbb.atk_scale_3 ?? 7.7) * (bbb.ratio ?? 1.0),
    laevat_molten_usp: bbb.extra_usp ?? 100,
    laevat_ult_base_mult: (bSub1.atk_scale ?? 3.3) + (bSub1.atk_scale_2 ?? 3.7),
    laevat_ult_molten_mult: (bSub1.atk_scale_3 ?? 9.0) * (bSub1.ratio ?? 1.0),
    laevat_ult_attack_mult: laevatUltAtkMult,
    laevat_burn_dur: bSub1.duration ?? bbb.duration ?? 5,
    laevat_burn_extra_scaling:
      bSub1.extra_scaling ?? bbb.extra_scaling ?? (pot >= 3 ? 1.5 : 1.0),
    laevat_sp_return: bSub1.atb ?? bbb.atb ?? (pot >= 1 ? 20 : 0),
    laevat_ignore_fire_res: elite >= 3 ? 20 : elite >= 1 ? 15 : 10,

    typhoea_battle_mult:
      (bbb.atk_scale ?? 0.5) +
      (typhoeaF1.atk_scale_base ?? 0.65) * 4 +
      (typhoeaF5.atk_scale_base ?? 1.0),
    typhoea_battle_atb: typhoeaF5.atb ?? 23,
    typhoea_base_usp: typhoeaF5.usp_recover ?? 12,
    typhoea_per_stack_usp: typhoeaF1.usp_recover ?? 12,
    typhoea_burst_rate:
      (typhoeaF1.enchence_burst_damage_rate ?? 1.3) *
      (typhoeaF1.potential_damage_rate ?? (pot >= 5 ? 1.1 : 1.0)),
    typhoea_arrow_enhance: elite >= 3 ? 1.6 : elite >= 1 ? 1.4 : 1.2,
    typhoea_float_atk_up: bbb.atk_up ?? (pot >= 1 ? 0.18 : 0),
    typhoea_ult_rain_mult: (ubb.atk_scale_center ?? 2.0) * 5.5 * typhoeaP5Mult,

    jue_wisd_battle_mult: bbb.atk_scale_wisd ?? 5.0,
    jue_will_battle_mult: bbb.atk_scale_will ?? 3.0,

    zhuang_per_hit: bbb.atk_scale ?? 0.45,
    zhuang_ult_per_hit: bSub1.atk_scale ?? 0.81,
    zhuang_ult_attack_mult: zhuangUltAtkMult,
    zhuang_conduct_bonus: bbb.atk_up_per_conduct ?? 0.09,
    zhuang_ult_conduct_bonus:
      bSub1.atk_up_per_conduct ?? bbb.atk_up_per_conduct ?? 0.18,
    zhuang_final_rate: bbb.final_rate ?? 6.0,
    zhuang_sp_return: bbb.atb_return ?? 0,
    zhuang_usp_per_sword: bbb.usp_extra ?? 6,

    avywen_base_mult: bbb.atk_scale ?? 1.5,
    avywen_per_lance_mult: bbb.atk_scale_lance ?? 1.68,
    avywen_strong_lance_mult: bbb.atk_scale_lance_ult ?? 4.32,

    yvonne_consume_base_mult: (bbb.atk_scale ?? 2.5) + (bbb.atk_scale2 ?? 1.5),
    yvonne_per_layer_mult: bbb.atk_scale_layer ?? 2.0,
    yvonne_usp_base: bbb.usp_base ?? 10,
    yvonne_usp_per_layer: bbb.usp_layer ?? 30,
    yvonne_sp_return: bbb.atb_return ?? (pot >= 4 ? 10 : 0),
    yvonne_ult_dur: ubb.duration ?? 7.0,
    yvonne_ult_shot_mult: ubb.atk_scale1 ?? 0.2,
    yvonne_ult_finisher_mult: ubb.atk_scale2 ?? 3.0,
    yvonne_cryst_crit_dmg:
      (elite >= 3 ? 0.2 : elite >= 2 ? 0.1 : 0) + (pot >= 3 ? 0.1 : 0),
    yvonne_ult_p5_atk_up: ubb.atk_up ?? (pot >= 5 ? 0.1 : 0),
    yvonne_ult_p5_crit_dmg: ubb.crit_dmg_up ?? (pot >= 5 ? 0.3 : 0),

    tang_water_mult: bbb.display_atk_scale1 ?? 1.8,
    tang_tornado_mult: bbb.display_atk_scale2 ?? 3.0,
    tang_sp_return_1: bbb.atb_return ?? 20,
    tang_sp_return_2: bbb.atb_return_02 ?? 40,
    tang_vuln_1: (bbb.rate_spellvulnerable ?? 0.05) + 0.05,
    tang_vuln_2: (bbb.rate_spellvulnerable_02 ?? 0.1) + 0.05,

    ardelia_vuln: bbb.rate_vul_base ?? 0.2,
    antal_vuln: bbb.rate ?? 0.1,
    xaihi_amp: bbb.atk_up ?? 0.15,
    liino_atk_up: bbb.atk_up ?? 0.1,
    liino_toggle_poise: bbb.display_poise ?? 3,
    jsspsi_ink_rate: bbb.ink_damage_rate ?? 0.13,
    jsspsi_ink_dur: bbb.duration ?? 20,
    bounda_bomb_dur: (bbb.duration ?? 3.0) + 1.5,
    bounda_bomb_mult: bbb.atk_scale ?? 4.2,
    lastrite_sp_return: bbb.atb ?? 30,
    lastrite_usp: bbb.usp ?? 16,
    lastrite_infuse_dur: bbb.duration ?? 15,
    arclight_consume_mult: (bbb.atk_scale ?? 1.01) + (bbb.atk_scale2 ?? 4.05),
    arclight_consume_atb: bbb.atb ?? 40,
    wulfgard_consume_mult:
      (bbb.display_atk_scale ?? 2.3) + (bbb.atk_scale_plus ?? 8.5),
    pograni_sp_return: bbb.atb_return ?? 0,
    lifeng_vuln: bbb.phy_resist_down ?? 0.12,
    lifeng_vuln_max_break: bbb.num ?? (pot >= 1 ? 2 : 0),
    lifeng_knockdown_proc_mult: elite >= 3 ? 1.0 : elite >= 2 ? 0.5 : 0,
    minghe_enhanced_mult: bSub1.display_atk_scale ?? 7.0,
    minghe_yinlei_mult: elite >= 2 ? 3.3 : elite >= 1 ? 2.2 : 0,
    minghe_crush_amp: pot >= 1 ? 0.4 : elite >= 1 ? 0.2 : 0,
    minghe_team_arts:
      (elite >= 3 ? 45 : elite >= 2 ? 30 : 0) + (pot >= 5 ? 15 : 0),
    minghe_arts_yinlei_rate:
      (elite >= 3 ? 0.006 : elite >= 2 ? 0.004 : 0) * (pot >= 5 ? 1.2 : 1.0),
    minghe_conduct_dur: 10 + (elite >= 2 ? 6 : elite >= 1 ? 4 : 0),
    mifu_s1_mult: bbb.atk_scale ?? 1.5,
    mifu_s2_mult: (bSub1.display_atk_scale ?? 2.0) * (pot >= 5 ? 1.1 : 1.0),
    mifu_s3_mult: bSub2.atk_scale ?? 6.0,
    mifu_s3_talent_mult: elite >= 2 ? 1.2 : elite >= 1 ? 1.1 : 1.0,
    mifu_vuln: (cbb.rate ?? 0.05) + (cbb.extra_effect ?? 0),
    mifu_vuln_dur: (cbb.duration ?? 16) + (cbb.extra_time ?? 0),
    mifu_p3_atk_up: cbb.potential_addattack_effect ?? (pot >= 3 ? 0.06 : 0),
    rossi_base_mult: bbb.atk_scale_1 ?? 1.92,
    rossi_break_bonus_mult: bbb.atk_scale_3 ?? 2.88,
    rossi_base_usp: bbb.usp_1 ?? 15,
    rossi_break_usp: bbb.usp_2 ?? 10,
    rossi_sp_return: bbb.atb_return ?? (pot >= 1 ? 10 : 0),
    rossi_claw_dot_mult: elite >= 2 ? 0.3 : elite >= 1 ? 0.25 : 0,
    rossi_claw_dur: elite >= 2 ? 25 : 15,
    rossi_claw_vuln: elite >= 2 ? 0.12 : elite >= 1 ? 0.06 : 0,
    rossi_boil_mult:
      (elite >= 3 ? 0.24 : elite >= 2 ? 0.12 : 0) + (pot >= 3 ? 0.08 : 0),
    rossi_combo1_mult: cbb.atk_scale ?? 1.5,
    rossi_combo2_base_mult: cbb2.atk_scale_s ?? 3.0,
    rossi_combo2_per_layer_mult: cbb2.damage_add ?? 1.8,
    rossi_combo2_crit_rate: cbb2.crit_increase_rate ?? 0.25,
    rossi_combo2_crit_dmg: cbb2.crit_damage_increase_rate ?? 0.5,
    purrche_counter_mult: bSub2.atk_scale ?? bbb.display_atk_scale ?? 4.0,
    mimino_combo_det_mult: (bbb.atk_scale2 ?? 2.0) * (pot >= 3 ? 1.2 : 1.0),
    mimino_combo_amp: bbb.physical_enhance2 ?? 0.1,
    mimino_cancel_mult: bSub1.atk_scale ?? 1.0,
    mimino_cancel_amp: bSub1.physical_enhance ?? 0.07,
    mimino_cancel_poise: bSub1.poise ?? 10,
    camille_vuln: bbb.vulnerable_scale ?? 0.07,
    generic_sp_return: bbb.atb_return_base ?? bbb.atb_return_1 ?? 30,

    jue_prison_det_mult:
      (cbb.atk_scale_boom ?? 1.2) + (cbb.display_atk_scale_laser_wisd ?? 5.0),
    jue_touch_mult: cbb.atk_scale_touch ?? 0.8,
    jue_boom_mult: cbb.atk_scale_boom ?? 1.2,
    jue_sp_return_wisd: cbb.atb_return_wisd ?? 30,
    jue_dur_wisd: cbb.duration ?? 4,
    jue_dur_will: cbb.duration_will ?? 6,
    jue_vuln_base: cbb.rate_pre ?? 0.04,
    jue_vuln_per_will: cbb.spell_vul_per_will ?? 0.000125,
    jue_vuln_will_cap: cbb.max_spell_vul_will ?? 0.08,

    jsspsi_combo_base_mult:
      (cbb.atk_scale ?? 0.4) * 10 + (cbb.atk_scale2 ?? 3.5),
    jsspsi_combo_per_layer_mult: cbb.atk_scale2_1 ?? 1.0,
    jsspsi_p2_base_atk: cbb.potential2_base ?? 0,
    jsspsi_p2_per_layer_atk: cbb.potential2_enhance ?? 0.03,
    jsspsi_p2_dur: cbb.potential2_duration ?? 10,

    camille_hunt_mult: (cbb2.display_atk_scale_2 ?? 5.0) * (pot >= 3 ? 1.3 : 1.0),
    camille_hunt_atb:
      Math.round(((cbb2.atb ?? 20) + (cbb2.atb_ex ?? 20)) * 10) / 10,
    camille_hunt_usp: cbb2.usp ?? 10,
    camille_hunt_poise: cbb2.display_poise_ex ?? 20,

    perlica_conduct_dur: cbb.duration ?? 5,
    zhuang_ult_combo_mult: 5.4,
    zhuang_usp_per_pulse: cbb.usp_extra ?? 10,

    lastrite_combo_usp_base: cbb.usp_base ?? 40,
    lastrite_combo_usp_per_layer: cbb.usp ?? 15,
    lastrite_combo_base_mult: (cbb.atk_scale ?? 1.6) + (cbb.atk_scale2 ?? 1.6),
    lastrite_combo_per_layer_mult: cbb.atk_scale3 ?? 2.4,

    estella_frozen_bonus_mult: cbb.atk_scale2 ?? 6.3,
    estella_vuln: cbb.rate ?? 0.15,

    sweetpie_food_atb: (ubb.atb_food ?? 10) * 2,
    typhoea_arrows_given: ubb.arrow_num_given ?? 2,
    laevat_ult_dur: ubb.duration ?? 15,
    endmin_crystal_break_mult: ubb.originum_ult_break_scale ?? 6.0,
    aglina_vuln_base: ubb.spell_vulnerable_rate ?? 0.3,
    aglina_vuln_per_break: ubb.spell_vulnerable_perstack ?? 0.1,

    jue_cluster_mult:
      ubb.display_atk_scale_laser ?? (ubb.atk_scale_laser ?? 0.45) * 8,
    jue_array_dur: ubb.duration ?? 20,
    jue_corrupt_dur: ubb.duration2 ?? 15,
    jue_p2_wisd_mult: ubb2.atk_scale ?? 14.4,
    jue_p2_will_mult: ubb2.atk_scale_will ?? 3.6,
    jue_p2_poise: ubb2.poise ?? 10,

    tang_field_mult: ubb.display_atk_scale ?? 3.2,
    tang_natural_wave_mult: ubb.atk_scale_2 ?? 4.0,
    tang_plunge_wave_mult: ubb.atk_scale_3 ?? 7.0,
    tang_plunge_poise: ubb.poise3 ?? 20,
    tang_graphic_dur: ubb.display_duration ?? 4.0,

    bounda_boom_bonus: ubb.boom_up ?? 0.3,
    camille_hunt_dur: ubb.duration ?? 15,
    xaihi_amp_base: ubb.atk_up ?? 0.24,
    xaihi_amp_per_wisd: ubb.wisd_up ?? 0.0003,
    xaihi_amp_cap: ubb.wisd_max ?? 0.36,
    liino_high_song_dur: ubb.ultmusic_duration ?? 15,
    liino_ult_atk_up: ubb.atk_up ?? 0.1,
    liino_amp_per_will: ubb.will_up ?? 0.0004,
    antal_amp: ubb.rate ?? 0.2,
    jsspsi_amp: ubb.enhance_final ?? 0.36,
    lastrite_ult_refund_usp: ubb.usp ?? 10,
    zhuang_ult_dur: ubb.duration ?? 25,
    yvonne_base_ult_mult: 4.0 + (ubb.atk_scale2 ?? 3.0),
    yvonne_frozen_bonus_mult: ubb.atk_scale_extra ?? 6.0,
    lifeng_combo_bonus_mult: ubb.atk_scale3 ?? 6.0,
    rossi_ult_crit_dmg:
      (ubb.crit_damage_up_to_bleed ?? 0.6) +
      (ubb.potential_5_critical_damage ?? 0),
    akekuri_ult_atb: ubb.atb_display ?? 80,
    mimino_vuln_base: (ubb.vulnerable_physical ?? 0.1) * (pot >= 5 ? 1.2 : 1.0),
    mimino_vuln_per_will: (ubb.will_up ?? 0.0002) * (pot >= 5 ? 1.2 : 1.0),
    mimino_vuln_cap: (ubb.will_max ?? 0.22) * (pot >= 5 ? 1.2 : 1.0),
  };
}
