<script lang="ts">
  import { ArrowRight, Trash2 } from "@lucide/svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import type { RecognizedInventoryHit, RecognizedRosterHit } from "#lib/domains/vision/scanner";
  import { ELITE_LABELS, rarityColorVar } from "#lib/utils/format";
  import ItemIconBox from "./ItemIconBox.svelte";
  import LevelInput from "./LevelInput.svelte";
  import OperatorAvatar from "./OperatorAvatar.svelte";

  let {
    kind,
    invHits = $bindable<RecognizedInventoryHit[]>([]),
    rosterHits = $bindable<RecognizedRosterHit[]>([]),
    totalSelected,
    onClear,
  }: {
    kind: "inventory" | "roster";
    invHits?: RecognizedInventoryHit[];
    rosterHits?: RecognizedRosterHit[];
    totalSelected: number;
    onClear: () => void;
  } = $props();
</script>

<div class="vis-results">
  <div class="vis-res-head">
    <span class="vis-res-title">识别结果校对（已选 {totalSelected} 项，黄框数字建议顺手核对）</span>
    <button type="button" class="vis-clear-btn" onclick={onClear}>
      <Trash2 size={12} />
      清空重扫
    </button>
  </div>

  {#if kind === "inventory"}
    <div class="vis-list">
      {#each invHits as hit, idx (hit.itemId)}
        <div class={["vis-row", !hit.selected && "is-dim"]}>
          <div class="vis-row-left">
            <input
              type="checkbox"
              checked={hit.selected}
              onchange={(e) => {
                invHits[idx].selected = (e.currentTarget as HTMLInputElement).checked;
                invHits[idx].userEdited = true;
              }}
            />
            <img src={hit.cropDataUrl} alt="截图切片" class="vis-crop" />
            <ArrowRight size={12} />
            <ItemIconBox icon={hit.icon} name={hit.name} rarity={hit.rarity} />
            <div class="vis-info">
              <div class="ef-trunc vis-name">{hit.name}</div>
              <div class="vis-score tabular-nums">匹配度 {Math.round(hit.matchScore * 100)}%</div>
            </div>
          </div>
          <div class="vis-row-right">
            <input
              type="number"
              min={0}
              step={hit.itemId === "item_gold" ? 0.1 : 1}
              value={hit.count}
              class={["ef-input vis-count tabular-nums", hit.countConfidence === "low" && "is-low"]}
              oninput={(e) => {
                const v = Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0);
                invHits[idx].count = v;
                invHits[idx].countRecognized = true;
                invHits[idx].countConfidence = "high";
                invHits[idx].userEdited = true;
              }}
            />
            <span class="vis-unit">{hit.unit}</span>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <div class="vis-list">
      {#each rosterHits as hit, idx (hit.operatorId)}
        {const opLabel = $derived(OPERATOR_META[hit.operatorId].name)}
        <div class={["vis-row", !hit.selected && "is-dim"]}>
          <div class="vis-row-left">
            <input
              type="checkbox"
              checked={hit.selected}
              onchange={(e) => {
                rosterHits[idx].selected = (e.currentTarget as HTMLInputElement).checked;
                rosterHits[idx].userEdited = true;
              }}
            />
            <img src={hit.cropDataUrl} alt="截图切片" class="vis-crop" />
            <ArrowRight size={12} />
            <OperatorAvatar name={hit.operatorId} size="md" />
            <div class="vis-info">
              <div class="vis-name-row">
                <span class="ef-trunc vis-name">{opLabel}</span>
                <span class="vis-rarity tabular-nums" style:color={rarityColorVar(hit.rarity)}>
                  {hit.rarity}★
                </span>
              </div>
              <div class="vis-score tabular-nums">匹配度 {Math.round(hit.matchScore * 100)}%</div>
            </div>
          </div>
          <div class="vis-row-right">
            <div class="vis-elite-group">
              {#each ELITE_LABELS as lb, e (lb)}
                <button
                  type="button"
                  class={["vis-elite-btn", hit.elite === e && "is-active"]}
                  onclick={() => {
                    rosterHits[idx].elite = e;
                    rosterHits[idx].levelRecognized = true;
                    rosterHits[idx].levelConfidence = "high";
                    rosterHits[idx].userEdited = true;
                  }}
                >
                  {lb}
                </button>
              {/each}
            </div>
            <LevelInput
              value={hit.level}
              ariaLabel="{opLabel} 识别等级"
              onchange={(lv) => {
                rosterHits[idx].level = lv;
                rosterHits[idx].elite =
                  lv > 80
                    ? 4
                    : lv > 60
                      ? Math.max(hit.elite, 3)
                      : lv > 40
                        ? Math.max(hit.elite, 2)
                        : lv > 20
                          ? Math.max(hit.elite, 1)
                          : hit.elite;
                rosterHits[idx].levelRecognized = true;
                rosterHits[idx].levelConfidence = "high";
                rosterHits[idx].userEdited = true;
              }}
            />
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .vis-results { display: flex; flex-direction: column; gap: 0.5rem; }
  .vis-res-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.75rem; }
  .vis-res-title { font-weight: 600; color: var(--ink); }
  .vis-clear-btn { display: inline-flex; align-items: center; gap: 0.25rem; border: 0; background: transparent; color: var(--ink-muted); font-size: 0.6875rem; }
  .vis-clear-btn:hover { color: var(--danger); }
  .vis-list { border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised); overflow: hidden; }
  .vis-row {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.625rem; padding: 0.5rem 0.75rem; font-size: 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
  }
  .vis-row:last-child { border-bottom: 0; }
  .vis-row.is-dim { opacity: 0.5; }
  .vis-row-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; color: var(--ink-muted); }
  .vis-row-right { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .vis-crop { width: 2.25rem; height: 2.25rem; border-radius: 4px; border: 1px solid var(--border); object-fit: cover; flex-shrink: 0; }
  .vis-info { min-width: 0; }
  .vis-name-row { display: flex; align-items: center; gap: 0.375rem; }
  .vis-name { font-weight: 600; color: var(--ink); }
  .vis-rarity { font-weight: 700; }
  .vis-score { font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-count { width: 5rem; text-align: right; font-weight: 600; }
  .vis-count.is-low { border-color: var(--warn); background: var(--warn-bg); }
  .vis-unit { width: 1.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-elite-group {
    display: inline-flex; height: 1.75rem; padding: 2px; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface);
  }
  .vis-elite-btn {
    height: 100%; padding: 0 0.375rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted); font-size: 0.6875rem; font-weight: 600;
  }
  .vis-elite-btn.is-active { background: var(--ink); color: var(--surface); }
</style>
