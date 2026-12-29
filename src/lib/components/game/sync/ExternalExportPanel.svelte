<script lang="ts">
  import { Check, Copy, Download, ExternalLink, Link2 } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import type { EndfieldIsShareExport } from "#lib/domains/integrations/endfield-is";
  import {
    buildCurrentEndfieldIsShare,
    exportFullArchive,
    exportRiicRoster,
    exportRiicWorkspace,
  } from "#lib/stores/archive-actions";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";

  let endfieldIsShare = $state<EndfieldIsShareExport | null>(null);
  let loadingShare = $state(false);
  let copiedLink = $state(false);
  let exportingRiic = $state(false);

  $effect(() => {
    // Recompute Endfield-IS link whenever roster or dijiang config changes
    void rosterStore.roster;
    void dijiangStore.config;
    let cancelled = false;
    loadingShare = true;
    void buildCurrentEndfieldIsShare()
      .then((res) => {
        if (!cancelled) endfieldIsShare = res;
      })
      .finally(() => {
        if (!cancelled) loadingShare = false;
      });
    return () => {
      cancelled = true;
    };
  });

  async function handleExportRiic(kind: "workspace" | "roster") {
    if (exportingRiic) return;
    exportingRiic = true;
    try {
      if (kind === "workspace") await exportRiicWorkspace();
      else await exportRiicRoster();
    } finally {
      exportingRiic = false;
    }
  }

  async function copyEndfieldIsUrl() {
    if (!endfieldIsShare) return;
    try {
      await navigator.clipboard.writeText(endfieldIsShare.url);
      copiedLink = true;
      toast.success("已复制 Endfield-IS 分享链接");
      setTimeout(() => (copiedLink = false), 1800);
    } catch {
      toast.error("剪贴板写入失败，请手动复制上方链接");
    }
  }
</script>

<div class="ex-wrap">
  <div class="ef-list">
    <div class="ex-row">
      <div class="ex-info">
        <div class="ex-head">
          <strong>EFKit 完整本地档案</strong>
          <span class="ef-badge">efkit-profile.json</span>
        </div>
        <span class="ex-meta">
          包含干员名册、武器库、材料仓库、养成规划、基质联刷、战斗排轴与帝江号排班全部数据。
        </span>
      </div>
      <div class="ex-btns">
        <button type="button" class="ef-btn ef-btn--primary ef-btn--sm" onclick={exportFullArchive}>
          <Download size={13} />
          <span>导出档案</span>
        </button>
      </div>
    </div>

    <div class="ex-row">
      <div class="ex-info">
        <div class="ex-head">
          <strong>RIIC-Web / 可露希尔基建终端</strong>
          <span class="ef-badge">双向互通</span>
        </div>
        <span class="ex-meta">
          导出兼容 RIIC-Web 的帝江号工作区（含干员精阶、基建技能节点、设施等级与配方）或纯名册文件。
        </span>
      </div>
      <div class="ex-btns">
        <button
          type="button"
          class="ef-btn ef-btn--sm"
          disabled={exportingRiic}
          onclick={() => void handleExportRiic("workspace")}
        >
          <Download size={13} />
          <span>导出工作区</span>
        </button>
        <button
          type="button"
          class="ef-btn ef-btn--sm"
          disabled={exportingRiic}
          onclick={() => void handleExportRiic("roster")}
        >
          <Download size={13} />
          <span>仅导出名册</span>
        </button>
      </div>
    </div>

    <div class="ex-row ex-row--stack">
      <div class="ex-info">
        <div class="ex-head">
          <strong>Endfield-IS 分享链接</strong>
          {#if endfieldIsShare}
            <span class="ef-badge tabular-nums">{endfieldIsShare.operatorCount} 名干员</span>
          {/if}
        </div>
        <span class="ex-meta">
          生成含当前持有干员、精阶、制造配方与培养方向的 #config 分享链接，可直接导入或打开 Endfield-IS。
        </span>
      </div>

      <div class="ex-share-bar">
        <div class="ex-share-input-wrap">
          <Link2 size={13} class="ex-share-icon" />
          <input
            type="text"
            readonly
            aria-label="Endfield-IS 分享链接"
            value={loadingShare && !endfieldIsShare ? "正在生成链接..." : (endfieldIsShare?.url ?? "")}
            class="ef-input ex-share-input"
            onclick={(e) => e.currentTarget.select()}
          />
        </div>
        <div class="ex-btns">
          <button
            type="button"
            class="ef-btn ef-btn--sm"
            disabled={!endfieldIsShare}
            onclick={() => void copyEndfieldIsUrl()}
          >
            {#if copiedLink}
              <Check size={13} />
              <span>已复制</span>
            {:else}
              <Copy size={13} />
              <span>复制链接</span>
            {/if}
          </button>
          {#if endfieldIsShare}
            <a
              href={endfieldIsShare.url}
              target="_blank"
              rel="noopener noreferrer"
              class="ef-btn ef-btn--sm"
            >
              <ExternalLink size={13} />
              <span>在 Endfield-IS 打开</span>
            </a>
          {/if}
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .ex-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .ex-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.625rem 0.875rem;
    padding: 0.75rem;
  }
  .ex-row--stack {
    flex-direction: column;
    align-items: stretch;
  }
  .ex-row--stack .ex-info {
    flex: 0 0 auto;
  }
  .ex-info {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
    flex: 1 1 16rem;
  }
  .ex-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.8125rem;
    color: var(--ink);
  }
  .ex-meta {
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.5;
  }
  .ex-btns {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
    flex-shrink: 0;
  }
  .ex-share-bar {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  @media (min-width: 560px) {
    .ex-share-bar {
      flex-direction: row;
      align-items: center;
    }
  }
  .ex-share-input-wrap {
    position: relative;
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
  }
  :global(.ex-share-icon) {
    position: absolute;
    left: 0.5rem;
    color: var(--ink-muted);
    pointer-events: none;
  }
  .ex-share-input {
    width: 100%;
    padding-left: 1.75rem;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
</style>
