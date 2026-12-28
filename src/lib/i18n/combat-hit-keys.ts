import type { AttrKey, SkillSlotKey } from "#lib/domains/combat/api.gen";
import { getCombatOperator } from "#lib/domains/combat/catalog";
import { ATTR_KEY_LABELS } from "./combat-core";

function formatUnknownKeyFallback(key: string): string {
  const trimmed = key.trim();
  if (!trimmed) return "";
  return trimmed.replace(/_/g, " ");
}

interface HitKeySpec {
  label: string;
  skillSlot?: SkillSlotKey;
  subSuffix?: string;
}

const HIT_KEY_SPECS: Record<string, HitKeySpec> = {
  attack_chain: { label: "普攻连段" },
  attack_final_strike: { label: "普攻重击" },
  attack_finisher: { label: "处决" },
  battle: { label: "战技", skillSlot: "battle" },
  combo: { label: "连携技", skillSlot: "combo" },
  ultimate: { label: "终结技", skillSlot: "ultimate" },
  plunge: { label: "下落攻击" },
  interrupt: { label: "打断蓄力失衡" },
  pool_natural_settle: { label: "真伤池自然结算" },
  si_ink_close_settle: { label: "收笔真伤结算" },
  si_ink_overwrite_settle: { label: "笔意覆写结算" },
  suit_heavy_shockwave: { label: "重装震击" },
  wpn_valiant_followup: { label: "骁勇追击" },
  reaction_burning: { label: "燃烧反应" },
  reaction_burning_tick: { label: "燃烧持续伤害" },
  reaction_conduct: { label: "导电反应" },
  reaction_corrupt: { label: "腐蚀反应" },
  reaction_crush: { label: "猛击反应" },
  reaction_fracture: { label: "碎甲反应" },
  reaction_lift_knockdown: { label: "击飞或倒地" },
  reaction_frozen: { label: "冻结反应" },
  reaction_shatter: { label: "碎冰反应" },
  reaction_spell_burst: { label: "法术爆发" },
  arcane_combo_collapse: { label: "应龙四式 坍缩", skillSlot: "combo", subSuffix: "坍缩" },
  arcane_combo_pull: { label: "应龙四式 牵引", skillSlot: "combo", subSuffix: "牵引" },
  arcane_detonate: { label: "摧玉网格 引爆囹圄", skillSlot: "battle", subSuffix: "引爆囹圄" },
  arcane_prison_laser: { label: "应龙四式 囹圄激光", skillSlot: "combo", subSuffix: "囹圄激光" },
  arcane_ult_cluster: { label: "破晦阵 集束打击", skillSlot: "ultimate", subSuffix: "集束打击" },
  arcane_ult_p2: { label: "破晦诀明" },
  arclight_battle_followup: { label: "战技 追斩", skillSlot: "battle", subSuffix: "追斩" },
  arclight_ult_hit1: { label: "终结技 初击", skillSlot: "ultimate", subSuffix: "初击" },
  arclight_ult_hit2: { label: "终结技 终击", skillSlot: "ultimate", subSuffix: "终击" },
  ardelia_combo_corrupt: { label: "连携技 腐蚀", skillSlot: "combo", subSuffix: "腐蚀" },
  argent_flow_benting: { label: "奔霆" },
  argent_flow_ult_crush: { label: "终结技 猛击", skillSlot: "ultimate", subSuffix: "猛击" },
  argent_flow_ult_dash: { label: "终结技 澄锋", skillSlot: "ultimate", subSuffix: "澄锋" },
  argent_flow_yinlei_crush: { label: "殷雷 猛击引爆" },
  avywenna_lance: { label: "战技 召回雷枪", skillSlot: "battle", subSuffix: "召回雷枪" },
  avywenna_strong_lance: { label: "战技 召回强雷枪", skillSlot: "battle", subSuffix: "召回强雷枪" },
  camille_bat_burst: { label: "战技 血翼爆发", skillSlot: "battle", subSuffix: "血翼爆发" },
  camille_hunt: { label: "追猎" },
  catcher_defense: { label: "多重战备 防御追伤" },
  catcher_wave: { label: "终结技 冲击波", skillSlot: "ultimate", subSuffix: "冲击波" },
  chen_qianyu_ult_final: { label: "终结技 终斩", skillSlot: "ultimate", subSuffix: "终斩" },
  chen_qianyu_ult_flurry: { label: "终结技 剑舞", skillSlot: "ultimate", subSuffix: "剑舞" },
  endministrator_crystal_shatter: { label: "源石结晶碎裂", skillSlot: "combo", subSuffix: "源石结晶" },
  fluorite_battle_attach: { label: "战技 挂载", skillSlot: "battle", subSuffix: "挂载" },
  fluorite_battle_explode: { label: "战技 起爆", skillSlot: "battle", subSuffix: "起爆" },
  fluorite_battle_replace: { label: "战技 替换引爆", skillSlot: "battle", subSuffix: "替换引爆" },
  laevatain_battle_finisher: { label: "战技 追加攻击", skillSlot: "battle", subSuffix: "追加攻击" },
  laevatain_battle_molten: { label: "战技 满熔火", skillSlot: "battle", subSuffix: "满熔火" },
  laevatain_battle_ult: { label: "战技 强化", skillSlot: "battle", subSuffix: "强化" },
  laevatain_pulse: { label: "战技 熔火喷发", skillSlot: "battle", subSuffix: "熔火喷发" },
  last_rite_battle_mirage: { label: "战技 幻影追击", skillSlot: "battle", subSuffix: "幻影追击" },
  last_rite_spike: { label: "连携技 冰刺", skillSlot: "combo", subSuffix: "冰刺" },
  last_rite_ult_slash_1: { label: "终结技 第1斩", skillSlot: "ultimate", subSuffix: "第1斩" },
  last_rite_ult_slash_2: { label: "终结技 第2斩", skillSlot: "ultimate", subSuffix: "第2斩" },
  last_rite_ult_slash_3: { label: "终结技 第3斩", skillSlot: "ultimate", subSuffix: "第3斩" },
  lifeng_knockdown: { label: "伏魔 倒地追伤" },
  lifeng_knockdown_bonus: { label: "伏魔 强化追伤" },
  lifeng_link: { label: "终结技 连击追击", skillSlot: "ultimate", subSuffix: "连击追击" },
  lifeng_swing: { label: "战技 挥击", skillSlot: "battle", subSuffix: "挥击" },
  lifeng_thrust: { label: "连携技 突刺", skillSlot: "combo", subSuffix: "突刺" },
  liino_fireworks: { label: "终结技 终幕礼花", skillSlot: "ultimate", subSuffix: "终幕礼花" },
  liino_high_note: { label: "终结技 高歌音浪", skillSlot: "ultimate", subSuffix: "高歌音浪" },
  liino_song_attack: { label: "战技 音符攻击", skillSlot: "battle", subSuffix: "音符攻击" },
  liino_ult_finale: { label: "终结技 终幕", skillSlot: "ultimate", subSuffix: "终幕" },
  mifu_s1: { label: "清波三艺 断云", skillSlot: "battle", subSuffix: "断云" },
  mifu_s2: { label: "清波三艺 追形", skillSlot: "battle", subSuffix: "追形" },
  mifu_s3: { label: "清波三艺 开天", skillSlot: "battle", subSuffix: "开天" },
  mifu_ult_dash: { label: "终结技 冲刺", skillSlot: "ultimate", subSuffix: "冲刺" },
  mifu_ult_slam: { label: "终结技 砸地", skillSlot: "ultimate", subSuffix: "砸地" },
  mimino_armed: { label: "强化守备单元爆破", skillSlot: "battle", subSuffix: "强化爆破" },
  mimino_cancel: { label: "区域肃清", skillSlot: "battle", subSuffix: "区域肃清" },
  mimino_deploy: { label: "区域标记", skillSlot: "battle", subSuffix: "区域标记" },
  pogranichnik_oath_final: { label: "终结技 旗队决胜", skillSlot: "ultimate", subSuffix: "旗队决胜" },
  pogranichnik_oath_hit: { label: "终结技 旗队协击", skillSlot: "ultimate", subSuffix: "旗队协击" },
  pogranichnik_slash: { label: "战技 斩击", skillSlot: "battle", subSuffix: "斩击" },
  pogranichnik_ult_oath: { label: "终结技 铁誓", skillSlot: "ultimate", subSuffix: "铁誓" },
  purrchena_headbutt: { label: "离我的朋友远点！" },
  rossi_battle_wolf: { label: "战技 狼之珀", skillSlot: "battle", subSuffix: "狼之珀" },
  rossi_bleed: { label: "斫痕 流血" },
  rossi_boil: { label: "沸血 暴击追伤" },
  rossi_combo_p2: { label: "燎影时刻 二段", skillSlot: "combo", subSuffix: "二段" },
  rossi_ult_finale: { label: "沸血终爆" },
  rossi_ult_followup: { label: "沸血追击" },
  si_ult_final: { label: "终结技 终击", skillSlot: "ultimate", subSuffix: "终击" },
  si_ult_stroke: { label: "终结技 挥毫", skillSlot: "ultimate", subSuffix: "挥毫" },
  snowshine_blizzard: { label: "终结技 寒霜持续", skillSlot: "ultimate", subSuffix: "寒霜持续" },
  tangtang_plunge_tornado: { label: "呼风水龙卷", skillSlot: "battle", subSuffix: "呼风水龙卷" },
  tangtang_tornado: { label: "战技 水龙卷", skillSlot: "battle", subSuffix: "水龙卷" },
  tangtang_ult_field: { label: "终结技 古老图形", skillSlot: "ultimate", subSuffix: "古老图形" },
  tangtang_ult_plunge_wave: { label: "终结技 强化巨浪", skillSlot: "ultimate", subSuffix: "强化巨浪" },
  tangtang_ult_wave: { label: "终结技 巨浪", skillSlot: "ultimate", subSuffix: "巨浪" },
  typhoeus_battle_aerial: { label: "战技 空射", skillSlot: "battle", subSuffix: "空射" },
  typhoeus_battle_fifth: { label: "战技 终矢", skillSlot: "battle", subSuffix: "终矢" },
  typhoeus_battle_takeoff: { label: "战技 腾跃", skillSlot: "battle", subSuffix: "腾跃" },
  typhoeus_field: { label: "连携技 荆棘箭阵", skillSlot: "combo", subSuffix: "荆棘箭阵" },
  typhoeus_ult_rain: { label: "终结技 箭雨", skillSlot: "ultimate", subSuffix: "箭雨" },
  wulfgard_battle_consume: { label: "战技 追加射击", skillSlot: "battle", subSuffix: "追加射击" },
  yvonne_battle_freeze: { label: "战技 爆破", skillSlot: "battle", subSuffix: "爆破" },
  yvonne_combo_boom: { label: "连携技 自爆", skillSlot: "combo", subSuffix: "自爆" },
  yvonne_combo_tick: { label: "连携技 脉冲", skillSlot: "combo", subSuffix: "脉冲" },
  yvonne_ult_finisher: { label: "终结技 重击", skillSlot: "ultimate", subSuffix: "重击" },
  yvonne_ult_frozen: { label: "终结技 冻结追伤", skillSlot: "ultimate", subSuffix: "冻结追伤" },
  yvonne_ult_volley: { label: "终结技 连射", skillSlot: "ultimate", subSuffix: "连射" },
  zhuang_fangyi_battle_free: { label: "战技 免费", skillSlot: "battle", subSuffix: "免费" },
  zhuang_fangyi_battle_sword: { label: "战技 青霆剑", skillSlot: "battle", subSuffix: "青霆剑" },
  zhuang_fangyi_battle_ult: { label: "战技 天理合真", skillSlot: "battle", subSuffix: "天理合真" },
};

export function formatHitKey(hitKey: string, operatorId?: string): string {
  const spec = HIT_KEY_SPECS[hitKey];
  if (spec) {
    if (spec.skillSlot && operatorId) {
      const op = getCombatOperator(operatorId);
      if (op) {
        const base = op.skills[spec.skillSlot].name;
        return spec.subSuffix ? `${base} ${spec.subSuffix}` : base;
      }
    }
    return spec.label;
  }
  return formatUnknownKeyFallback(hitKey);
}

const GEAR_STAT_LABELS: Record<string, string> = {
  wpn_base_atk: "武器基础攻击力",
  equip_base_def: "装备基础防御力",
  attr_str: "力量",
  attr_agi: "敏捷",
  attr_wisd: "智识",
  attr_will: "意志",
  pct_str: "力量百分比加成",
  pct_agi: "敏捷百分比加成",
  pct_wisd: "智识百分比加成",
  pct_will: "意志百分比加成",
  atk_pct: "常驻攻击力加成",
  atk_flat: "固定攻击力",
  hp_flat: "最大生命值",
  hp_pct: "最大生命值加成",
  crit_rate: "暴击率",
  ult_charge: "终结技充能效率",
  arts_intensity: "源石技艺强度",
  combo_cd: "连携技冷却缩减",
  poise_up: "失衡效率加成",
  heal_out: "治疗效率加成",
  dmg_red: "全类型伤害减免",
  phys_dmg: "物理伤害加成",
  fire_dmg: "灼热伤害加成",
  pulse_dmg: "电磁伤害加成",
  cryst_dmg: "寒冷伤害加成",
  nat_dmg: "自然伤害加成",
  spell_dmg: "法术伤害加成",
  all_dmg: "全类型伤害加成",
  normal_atk_dmg: "普通攻击伤害加成",
  battle_skill_dmg: "战技伤害加成",
  combo_skill_dmg: "连携技伤害加成",
  ult_skill_dmg: "终结技伤害加成",
  all_skill_dmg: "全技能伤害加成",
  broken_dmg: "对失衡目标伤害加成",
};

const GEAR_ATTR_BY_KEY: Record<string, { attr: AttrKey; isPct: boolean }> = {
  attr_str: { attr: "str", isPct: false },
  attr_agi: { attr: "agi", isPct: false },
  attr_wisd: { attr: "wisd", isPct: false },
  attr_will: { attr: "will", isPct: false },
  pct_str: { attr: "str", isPct: true },
  pct_agi: { attr: "agi", isPct: true },
  pct_wisd: { attr: "wisd", isPct: true },
  pct_will: { attr: "will", isPct: true },
};

export function formatGearStatLabel(
  key: string,
  mainAttr?: AttrKey,
  subAttr?: AttrKey,
): string {
  const attrMeta = GEAR_ATTR_BY_KEY[key];
  if (attrMeta) {
    const zh = ATTR_KEY_LABELS[attrMeta.attr];
    if (attrMeta.isPct) {
      if (attrMeta.attr === mainAttr) return `${zh}加成 (主能力%)`;
      if (attrMeta.attr === subAttr) return `${zh}加成 (副能力%)`;
      return `${zh}百分比加成`;
    }
    if (attrMeta.attr === mainAttr) return `${zh} (主能力)`;
    if (attrMeta.attr === subAttr) return `${zh} (副能力)`;
    return zh;
  }
  return GEAR_STAT_LABELS[key] ?? formatUnknownKeyFallback(key);
}
