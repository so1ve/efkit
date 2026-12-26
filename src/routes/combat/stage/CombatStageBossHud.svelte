<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import EnemyAvatar from "#lib/components/game/EnemyAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
  import {
    OFFICIAL_INFLICTION_ICONS,
    resolveEnemyOfficialStatusTiles,
  } from "#lib/domains/combat/status-icons";
  import type { OperatorCombatLoadout } from "#lib/domains/combat/types";
  import { getStatusPicture } from "#lib/utils/assets/status";
  import { formatWan } from "#lib/utils/format";
  import { describeArcPath } from "./arc";

  const FOUR_ARC_SEGMENTS: ReadonlyArray<readonly [number, number]> = [
    [9, 81],
    [99, 171],
    [189, 261],
    [279, 351],
  ];

  let {
    enemyId,
    enemyName,
    enemyLevel,
    squad,
    frame,
  }: {
    enemyId: string;
    enemyName: string;
    enemyLevel: number;
    squad: readonly OperatorCombatLoadout[];
    frame: PlaybackFrameSnapshot;
  } = $props();

  const ev = $derived(frame.enemyVisual);
  const statusTiles = $derived(resolveEnemyOfficialStatusTiles(ev, squad));
  const activeInflictKind = $derived(ev.inflictElement && ev.inflictElement !== "Physical" && ev.inflictStacks > 0 ? ev.inflictElement : null);
  const consumingInflictKind = $derived(
    !activeInflictKind &&
      frame.consumedStacksFlash &&
      frame.consumedStacksFlash.element !== "Break" &&
      frame.consumedStacksFlash.element !== "Physical"
      ? frame.consumedStacksFlash.element
      : null,
  );
  const consumingBreak = $derived(
    ev.armorBreakStacks === 0 && frame.consumedStacksFlash?.element === "Break",
  );

  const ringBadges = $derived.by(() => {
    const out: Array<{ kind: keyof typeof OFFICIAL_INFLICTION_ICONS; stacks: number; consuming: boolean; k: string }> = [];
    if (activeInflictKind) out.push({ kind: activeInflictKind, stacks: ev.inflictStacks, consuming: false, k: "ai" });
    if (consumingInflictKind && frame.consumedStacksFlash) {
      out.push({ kind: consumingInflictKind, stacks: frame.consumedStacksFlash.count, consuming: true, k: "ci" });
    }
    if (ev.armorBreakStacks > 0) out.push({ kind: "Break", stacks: ev.armorBreakStacks, consuming: false, k: "ab" });
    if (consumingBreak && frame.consumedStacksFlash) {
      out.push({ kind: "Break", stacks: frame.consumedStacksFlash.count, consuming: true, k: "cb" });
    }
    return out;
  });
</script>

<div class="csbh-wrap">
  <div data-testid="official-boss-hud" class="csbh-bar">
    <div class="csbh-row">
      <EnemyAvatar {enemyId} name={enemyName} size="xs" />
      <div class="csbh-mid">
        <div class="csbh-meta">
          <span class="ef-trunc csbh-name">
            <span class="font-display-num csbh-lv">Lv.{enemyLevel}</span>{enemyName}
          </span>
          <span class="font-display-num csbh-pct tabular-nums">
            {frame.liveHpCutPct >= 100 ? `击破 ${frame.liveHpCutPct.toFixed(0)}%` : `${frame.liveHpRemainingPct.toFixed(1)}%`}
          </span>
        </div>
        <div class="csbh-hp-track">
          <div class={["csbh-hp-fill", frame.liveHpCutPct >= 100 && "is-dead"]} style:width="{frame.liveHpRemainingPct}%"></div>
        </div>
        <div class="csbh-poise">
          {#each [0, 1] as half (half)}
            {const halfFill = $derived(clamp((frame.livePoisePct - half * 50) * 2, 0, 100))}
            <div class="csbh-poise-half">
              <div class={["csbh-poise-fill", ev.isStaggered && "is-stag"]} style:width="{halfFill}%"></div>
            </div>
          {/each}
          <span class="csbh-poise-mid" aria-hidden="true"></span>
        </div>
      </div>

      <div data-testid="official-infliction-ring" class="csbh-rings">
        {#each ringBadges as b (b.k)}
          {const meta = $derived(OFFICIAL_INFLICTION_ICONS[b.kind])}
          <div class={["csbh-arc", b.consuming && "is-consuming"]} title="{meta.label} {b.stacks}层">
            <svg viewBox="0 0 32 32" aria-hidden="true">
              {#each FOUR_ARC_SEGMENTS as [a0, a1], idx (idx)}
                <path
                  d={describeArcPath(16, 16, 13.8, a0, a1)}
                  fill="none"
                  stroke={idx < b.stacks ? "#ffffff" : "rgba(255,255,255,0.2)"}
                  stroke-width={idx < b.stacks ? 2.6 : 1.7}
                  stroke-linecap="round"
                  style={idx < b.stacks ? `filter: drop-shadow(0 0 3px ${meta.accent})` : undefined}
                />
              {/each}
            </svg>
            <span class="csbh-arc-plate" style:background={meta.plateBg} style:border-color="{meta.accent}88">
              <EnhancedImg picture={getStatusPicture(meta.hudIcon)} fallbackSrc={meta.hudIcon} alt={meta.label} class="csbh-arc-ic" />
            </span>
          </div>
        {/each}
      </div>
    </div>

    {#if statusTiles.length > 0}
      <div data-testid="official-debuff-tiles" class="csbh-tiles">
        {#each statusTiles as tile, tIdx (`${tile.label}-${tIdx}`)}
          <span class="csbh-tile" title={tile.label} style:border-color={tile.accent ? `${tile.accent}88` : undefined}>
            <EnhancedImg picture={getStatusPicture(tile.icon)} fallbackSrc={tile.icon} alt={tile.label} class="csbh-tile-ic" />
            {#if tile.stackText}<span class="csbh-tile-n font-display-num">{tile.stackText}</span>{/if}
          </span>
        {/each}
      </div>
    {/if}
  </div>

  <div class="csbh-dmg tabular-nums">
    <strong class="font-display-num">{formatWan(frame.liveCumulativeDamage)}</strong>
    <span class="ef-divider-slash">/</span>
    <span class="font-display-num csbh-dps">{formatWan(frame.liveDps)}/s</span>
  </div>
</div>

<style>
  .csbh-wrap { position: relative; display: flex; width: 100%; align-items: flex-start; justify-content: space-between; gap: 0.375rem; }
  @media (min-width: 640px) { .csbh-wrap { justify-content: center; } }
  .csbh-bar { display: flex; min-width: 0; flex: 1; max-width: 208px; flex-direction: column; }
  @media (min-width: 640px) { .csbh-bar { flex: 0 0 auto; width: 332px; max-width: none; } }
  .csbh-row { display: flex; align-items: center; gap: 0.375rem; }
  .csbh-mid { min-width: 0; flex: 1; }
  .csbh-meta { display: flex; align-items: center; justify-content: space-between; gap: 0.25rem; margin-bottom: 2px; font-size: 0.656rem; line-height: 1; }
  .csbh-name { font-weight: 700; color: #fff; text-shadow: 0 1px 2px rgba(0,0,0,0.65); }
  .csbh-lv { margin-right: 4px; color: rgba(255,255,255,0.75); }
  .csbh-pct { flex-shrink: 0; font-size: 0.625rem; font-weight: 700; color: rgba(255,255,255,0.88); }
  .csbh-hp-track { height: 6.5px; width: 100%; overflow: hidden; border: 1px solid rgba(255,255,255,0.25); background: rgba(18,21,27,0.88); }
  .csbh-hp-fill { height: 100%; background: #e84a62; transition: width 75ms linear; }
  .csbh-hp-fill.is-dead { background: #38d9a9; }
  .csbh-poise { position: relative; display: grid; grid-template-columns: repeat(2, 1fr); gap: 3px; height: 3px; margin-top: 2px; }
  .csbh-poise-half { height: 100%; overflow: hidden; background: rgba(255,255,255,0.22); }
  .csbh-poise-fill { height: 100%; background: #f08c7d; }
  .csbh-poise-fill.is-stag { background: #facc15; }
  .csbh-poise-mid { position: absolute; top: 50%; left: 50%; width: 3.5px; height: 4.5px; transform: translate(-50%, -50%); border-inline: 1px solid rgba(255,255,255,0.75); }
  .csbh-rings { display: flex; min-width: 30px; flex-shrink: 0; align-items: center; gap: 2px; }
  .csbh-arc { position: relative; display: inline-flex; width: 1.875rem; height: 1.875rem; flex-shrink: 0; align-items: center; justify-content: center; transition: transform 0.14s ease; }
  .csbh-arc.is-consuming { transform: scale(1.18); }
  .csbh-arc svg { pointer-events: none; position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  .csbh-arc-plate { position: relative; display: inline-flex; width: 21px; height: 21px; align-items: center; justify-content: center; border-radius: 999px; border: 1px solid; }
  .csbh-arc-plate :global(.csbh-arc-ic) { width: 14px; height: 14px; object-fit: contain; pointer-events: none; }
  .csbh-tiles { pointer-events: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 4px; margin-top: 4px; padding-left: 1.5rem; }
  .csbh-tile { position: relative; display: inline-flex; width: 18px; height: 18px; align-items: center; justify-content: center; border-radius: 3px; border: 1px solid rgba(255,255,255,0.35); background: rgba(23,27,34,0.9); }
  .csbh-tile :global(.csbh-tile-ic) { width: 14px; height: 14px; object-fit: contain; pointer-events: none; }
  .csbh-tile-n { position: absolute; right: -2px; bottom: -2px; border-radius: 2px; background: #0e1015; padding: 0 2px; font-size: 8px; line-height: 1.1; font-weight: 800; color: #fff; box-shadow: 0 0 0 1px rgba(255,255,255,0.3); }
  .csbh-dmg { position: static; flex-shrink: 0; display: inline-flex; align-items: center; gap: 4px; border-radius: 2px; background: rgba(0,0,0,0.6); padding: 2px 6px; font-size: 0.656rem; color: rgba(255,255,255,0.85); white-space: nowrap; backdrop-filter: blur(4px); }
  @media (min-width: 640px) { .csbh-dmg { position: absolute; top: 0; right: 0; } }
  .csbh-dmg strong { font-size: 0.75rem; font-weight: 700; color: #fff; }
  .csbh-dps { font-size: 0.6875rem; font-weight: 600; color: #ebe028; }
</style>
