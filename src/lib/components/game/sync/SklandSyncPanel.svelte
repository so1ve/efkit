<script lang="ts">
  import {
    AlertCircle,
    Check,
    Copy,
    ExternalLink,
    FileUp,
    KeyRound,
    LogOut,
    QrCode,
    RefreshCw,
    Smartphone,
  } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import SegmentedControl, {
    type SegmentedOption,
  } from "#lib/components/ui/SegmentedControl.svelte";
  import {
    exchangeAccountTokenForCred,
    fetchEndfieldAccountBundle,
    fetchEndfieldRoles,
    HG_LOGIN_URL,
    HG_TOKEN_INFO_URL,
    isCredentialExpiredCode,
    pollSklandQrStatus,
    requestSklandQrSession,
    SKLAND_APP_OPEN_URL,
    SKLAND_CONSOLE_SNIPPET,
    SKLAND_WEB_URL,
    SklandClientError,
    verifySklandCredential,
    type SklandCredential,
    type SklandEndfieldRole,
    type SklandRegion,
  } from "#lib/domains/integrations/skland-client";
  import {
    parseSklandSyncData,
    type SklandApplyOptions,
    type SklandSyncPreview,
  } from "#lib/domains/integrations/skland-parser";
  import {
    applySklandSync,
    ensureIntegrationCatalogs,
  } from "#lib/stores/archive-actions";
  import { pickJsonFile } from "#lib/utils/file";
  import SklandPreviewCard from "./SklandPreviewCard.svelte";

  type AuthMode = "qr" | "cred" | "hg-token" | "raw-json";
  type QrState = "idle" | "creating" | "waiting" | "scanned" | "expired";

  let {
    active = true,
    onApplied,
  }: {
    active?: boolean;
    onApplied?: () => void;
  } = $props();

  const REGION_OPTIONS: readonly SegmentedOption<SklandRegion>[] = [
    { value: "cn", label: "国服 森空岛" },
    { value: "global", label: "国际服 Skport" },
  ];

  let region = $state<SklandRegion>("cn");
  let authMode = $state<AuthMode>("qr");

  const authOptions = $derived<readonly SegmentedOption<AuthMode>[]>([
    {
      value: "qr",
      label: "App 扫码",
      icon: QrCode,
      disabled: region !== "cn",
      title: region === "cn" ? "使用森空岛 App 扫码授权" : "扫码登录仅支持国服森空岛",
    },
    { value: "cred", label: "cred 凭证", icon: KeyRound },
    { value: "hg-token", label: "通行证 Token" },
    { value: "raw-json", label: "原始 JSON" },
  ]);

  let credInput = $state("");
  let hgTokenInput = $state("");
  let rawJsonInput = $state("");

  let credential = $state<SklandCredential | null>(null);
  let userId = $state("");
  let roles = $state<SklandEndfieldRole[]>([]);
  let selectedRoleKey = $state("");
  let preview = $state<SklandSyncPreview | null>(null);

  let busy = $state(false);
  let busyLabel = $state("");
  let errorMsg = $state<string | null>(null);

  let qrState = $state<QrState>("idle");
  let qrScanId = $state("");
  let qrDataUrl = $state("");
  let qrSessionSeq = 0;

  function roleKeyOf(r: SklandEndfieldRole): string {
    return `${r.serverId}:${r.roleId}`;
  }

  function clearSession() {
    credential = null;
    userId = "";
    roles = [];
    selectedRoleKey = "";
    preview = null;
    errorMsg = null;
    qrScanId = "";
    qrDataUrl = "";
    qrState = "idle";
  }

  function handleRegionChange(next: SklandRegion) {
    if (next === region) return;
    region = next;
    if (next !== "cn" && authMode === "qr") {
      authMode = "cred";
    }
    clearSession();
  }

  function handleAuthModeChange(next: AuthMode) {
    if (next === authMode) return;
    authMode = next;
    errorMsg = null;
    if (next !== "qr") {
      qrScanId = "";
      qrDataUrl = "";
      qrState = "idle";
    }
  }

  async function startQrSession() {
    const seq = ++qrSessionSeq;
    qrState = "creating";
    qrScanId = "";
    qrDataUrl = "";
    errorMsg = null;
    try {
      const [session, qrMod] = await Promise.all([
        requestSklandQrSession(),
        import("qrcode"),
      ]);
      if (seq !== qrSessionSeq) return;
      const dataUrl = await qrMod.default.toDataURL(session.scanUrl, {
        width: 192,
        margin: 1,
        errorCorrectionLevel: "M",
        color: { dark: "#111317", light: "#ffffff" },
      });
      if (seq !== qrSessionSeq) return;
      qrScanId = session.scanId;
      qrDataUrl = dataUrl;
      qrState = "waiting";
    } catch (err) {
      if (seq !== qrSessionSeq) return;
      qrState = "idle";
      errorMsg = err instanceof Error ? err.message : "二维码创建失败，请稍后重试";
    }
  }

  // Auto-create QR once when entering QR mode on CN
  $effect(() => {
    if (
      active &&
      region === "cn" &&
      authMode === "qr" &&
      !credential &&
      !preview &&
      qrState === "idle" &&
      !errorMsg
    ) {
      void startQrSession();
    }
  });

  // Poll active QR session cleanly and abort on tab/modal close or unmount
  $effect(() => {
    const shouldPoll =
      active &&
      region === "cn" &&
      authMode === "qr" &&
      !credential &&
      !preview &&
      Boolean(qrScanId) &&
      (qrState === "waiting" || qrState === "scanned");
    if (!shouldPoll) return;

    const currentScanId = qrScanId;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const pollOnce = async () => {
      if (cancelled) return;
      try {
        const res = await pollSklandQrStatus(currentScanId);
        if (cancelled) return;
        if (res.status === "waiting") {
          qrState = "waiting";
          timer = setTimeout(() => void pollOnce(), 2200);
        } else if (res.status === "scanned") {
          qrState = "scanned";
          timer = setTimeout(() => void pollOnce(), 1600);
        } else if (res.status === "expired") {
          qrState = "expired";
          qrScanId = "";
        } else if (res.status === "ready") {
          qrScanId = "";
          qrState = "idle";
          await completeLogin({
            region: "cn",
            cred: res.cred,
            token: res.token,
            userId: res.userId,
          });
        }
      } catch (err) {
        if (cancelled) return;
        qrState = "expired";
        qrScanId = "";
        errorMsg = err instanceof Error ? err.message : "扫码状态查询失败，请刷新二维码";
      }
    };

    timer = setTimeout(() => void pollOnce(), 2000);
    return () => {
      cancelled = true;
      if (timer !== null) clearTimeout(timer);
    };
  });

  async function completeLogin(nextCred: SklandCredential) {
    busy = true;
    busyLabel = "读取绑定角色...";
    errorMsg = null;
    try {
      const bound = await fetchEndfieldRoles(nextCred);
      credential = nextCred;
      userId = bound.userId;
      roles = bound.roles;
      if (bound.roles.length === 0) {
        errorMsg = "该账号未绑定《明日方舟：终末地》角色，请确认区服或账号是否正确";
        return;
      }
      const def = bound.roles.find((r) => r.isDefault) ?? bound.roles[0]!;
      selectedRoleKey = roleKeyOf(def);
      if (bound.roles.length === 1) {
        await fetchSelectedRoleData(nextCred, def, bound.userId);
      }
    } catch (err) {
      if (err instanceof SklandClientError && isCredentialExpiredCode(err.code)) {
        clearSession();
      }
      errorMsg = err instanceof Error ? err.message : "获取绑定角色失败";
    } finally {
      busy = false;
      busyLabel = "";
    }
  }

  async function fetchSelectedRoleData(
    activeCred = credential,
    overrideRole?: SklandEndfieldRole,
    overrideUserId = userId,
  ) {
    if (!activeCred) return;
    const role =
      overrideRole ?? roles.find((r) => roleKeyOf(r) === selectedRoleKey) ?? roles[0];
    if (!role) return;

    busy = true;
    busyLabel = "拉取森空岛干员、武器与仓库数据...";
    errorMsg = null;
    try {
      const [bundle] = await Promise.all([
        fetchEndfieldAccountBundle(activeCred, role, overrideUserId),
        ensureIntegrationCatalogs(),
      ]);
      preview = parseSklandSyncData({
        cardDetail: bundle.cardDetail,
        userGameData: bundle.userGameData,
      });
    } catch (err) {
      if (err instanceof SklandClientError && isCredentialExpiredCode(err.code)) {
        clearSession();
      }
      errorMsg = err instanceof Error ? err.message : "拉取角色数据失败";
    } finally {
      busy = false;
      busyLabel = "";
    }
  }

  async function handleCredSubmit() {
    if (!credInput.trim() || busy) return;
    busy = true;
    busyLabel = "验证凭证...";
    errorMsg = null;
    try {
      const verified = await verifySklandCredential(credInput, region);
      await completeLogin(verified);
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : "凭证验证失败";
      busy = false;
      busyLabel = "";
    }
  }

  async function handleHgTokenSubmit() {
    if (!hgTokenInput.trim() || busy) return;
    busy = true;
    busyLabel = "换取森空岛凭证...";
    errorMsg = null;
    try {
      const exchanged = await exchangeAccountTokenForCred(hgTokenInput.trim(), region);
      await completeLogin({
        region: exchanged.region,
        cred: exchanged.cred,
        token: exchanged.token,
        userId: exchanged.userId,
      });
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : "通行证 Token 换取失败";
      busy = false;
      busyLabel = "";
    }
  }

  async function handleRawJsonParse(text = rawJsonInput) {
    if (!text.trim() || busy) return;
    busy = true;
    busyLabel = "解析森空岛 JSON...";
    errorMsg = null;
    try {
      const parsed: unknown = JSON.parse(text.trim());
      await ensureIntegrationCatalogs();
      preview = parseSklandSyncData({ cardDetail: parsed });
    } catch (err) {
      errorMsg =
        err instanceof SyntaxError
          ? "JSON 格式无效，请确认内容完整未被截断"
          : err instanceof Error
            ? err.message
            : "未能解析森空岛数据";
    } finally {
      busy = false;
      busyLabel = "";
    }
  }

  async function handlePickRawJson() {
    const file = await pickJsonFile();
    if (!file) return;
    const text = await file.text();
    rawJsonInput = text;
    await handleRawJsonParse(text);
  }

  async function copySnippet() {
    try {
      await navigator.clipboard.writeText(SKLAND_CONSOLE_SNIPPET);
      toast.success("已复制控制台提取脚本，在森空岛网页版 F12 控制台粘贴回车即可");
    } catch {
      toast.error("剪贴板写入失败，请手动复制脚本");
    }
  }

  async function handleApplyPreview(options: SklandApplyOptions) {
    if (!preview || busy) return;
    busy = true;
    busyLabel = "写入本地数据...";
    try {
      const ok = await applySklandSync(preview, options);
      if (ok) {
        preview = null;
        onApplied?.();
      }
    } finally {
      busy = false;
      busyLabel = "";
    }
  }
</script>

<div class="sk-wrap">
  <ProgressBar active={busy} label={busyLabel || "请求中"} class="sk-progress" />

  {#if preview}
    <SklandPreviewCard
      {preview}
      {busy}
      resetLabel={credential ? "重选角色" : "重新输入"}
      onApply={handleApplyPreview}
      onReset={() => (preview = null)}
    />
  {:else if credential}
    <div class="sk-session-bar">
      <div class="sk-session-meta">
        <span class="ef-badge ef-badge--ok">
          <Check size={11} />
          已连接{region === "cn" ? "国服森空岛" : "国际服 Skport"}
        </span>
        <span class="sk-hint">凭证仅保存在当前页面内存，关闭页面即失效</span>
      </div>
      <button type="button" class="ef-btn ef-btn--xs" disabled={busy} onclick={clearSession}>
        <LogOut size={12} />
        <span>清除凭证</span>
      </button>
    </div>

    {#if roles.length > 0}
      <div class="ef-list">
        {#each roles as role (roleKeyOf(role))}
          {const key = $derived(roleKeyOf(role))}
          {const selected = $derived(selectedRoleKey === key)}
          <label class={["sk-role-option", selected && "is-selected"]}>
            <input
              type="radio"
              name="skland-role"
              value={key}
              checked={selected}
              onchange={() => (selectedRoleKey = key)}
            />
            <div class="sk-role-main">
              <strong>{role.nickname}</strong>
              <span class="ef-badge">{role.serverName}</span>
              {#if role.level != null}
                <span class="ef-badge tabular-nums">Lv.{role.level}</span>
              {/if}
              {#if role.isDefault}
                <span class="ef-badge ef-badge--accent">默认</span>
              {/if}
            </div>
            <span class="sk-role-uid tabular-nums">UID {role.roleId}</span>
          </label>
        {/each}
      </div>

      <div class="sk-actions">
        <button
          type="button"
          class="ef-btn ef-btn--primary"
          disabled={busy || !selectedRoleKey}
          onclick={() => void fetchSelectedRoleData()}
        >
          <RefreshCw size={14} />
          <span>{busy ? busyLabel || "拉取中..." : "拉取角色数据"}</span>
        </button>
      </div>
    {/if}
  {:else}
    <div class="sk-controls">
      <SegmentedControl
        value={region}
        options={REGION_OPTIONS}
        ariaLabel="选择服务器区域"
        onchange={handleRegionChange}
      />
      <SegmentedControl
        value={authMode}
        options={authOptions}
        ariaLabel="选择同步方式"
        onchange={handleAuthModeChange}
      />
    </div>

    {#if authMode === "qr"}
      <div class="sk-qr-layout">
        <div class="sk-qr-box" aria-busy={qrState === "creating"}>
          {#if qrDataUrl}
            <img
              src={qrDataUrl}
              alt="森空岛 App 登录二维码"
              width="192"
              height="192"
              class={["sk-qr-img", qrState === "expired" && "is-expired"]}
            />
          {:else}
            <div class="sk-qr-placeholder">
              <QrCode size={28} />
              <span>{qrState === "creating" ? "生成中..." : "点击刷新"}</span>
            </div>
          {/if}
        </div>

        <div class="sk-qr-side">
          <div class="sk-qr-status">
            {#if qrState === "scanned"}
              <span class="ef-badge ef-badge--ok">已扫码</span>
              <strong>请在手机森空岛 App 中确认授权</strong>
            {:else if qrState === "expired"}
              <span class="ef-badge ef-badge--warn">已过期</span>
              <strong>二维码已失效，请点击刷新重新生成</strong>
            {:else if qrState === "waiting"}
              <span class="ef-badge ef-badge--accent">等待扫码</span>
              <strong>打开森空岛 App 扫一扫确认登录</strong>
            {:else}
              <strong>准备森空岛扫码会话</strong>
            {/if}
          </div>

          <p class="sk-hint">
            扫码仅用于向官方换取本次会话凭证，EFKit 服务端与本地存储均不保存你的账号凭据。
          </p>

          <div class="sk-inline-btns">
            <button
              type="button"
              class="ef-btn ef-btn--sm"
              disabled={busy || qrState === "creating"}
              onclick={() => void startQrSession()}
            >
              <RefreshCw size={13} />
              <span>刷新二维码</span>
            </button>
            <a
              href={SKLAND_APP_OPEN_URL}
              target="_blank"
              rel="noopener noreferrer"
              class="ef-btn ef-btn--sm"
            >
              <Smartphone size={13} />
              <span>打开森空岛 App</span>
            </a>
          </div>
        </div>
      </div>
    {:else if authMode === "cred"}
      <div class="sk-form">
        <div class="sk-inline-btns">
          <a
            href={SKLAND_WEB_URL[region]}
            target="_blank"
            rel="noopener noreferrer"
            class="ef-btn ef-btn--sm"
          >
            <ExternalLink size={13} />
            <span>1. 打开{region === "cn" ? "森空岛" : "Skport"}网页版</span>
          </a>
          <button type="button" class="ef-btn ef-btn--sm" onclick={() => void copySnippet()}>
            <Copy size={13} />
            <span>2. 复制控制台提取脚本</span>
          </button>
        </div>

        <label class="sk-field">
          <span class="sk-label">粘贴 cred 或 cred,token</span>
          <textarea
            bind:value={credInput}
            rows="3"
            spellcheck="false"
            autocomplete="off"
            placeholder="在森空岛网页版 F12 控制台粘贴运行提取脚本，然后把复制结果粘贴到这里"
            class="ef-input sk-textarea"
          ></textarea>
        </label>

        <div class="sk-actions">
          <span class="sk-hint">直连官方接口读取，凭证仅留在当前内存</span>
          <button
            type="button"
            class="ef-btn ef-btn--primary"
            disabled={busy || !credInput.trim()}
            onclick={() => void handleCredSubmit()}
          >
            <RefreshCw size={14} />
            <span>{busy ? busyLabel || "验证中..." : "验证并拉取"}</span>
          </button>
        </div>
      </div>
    {:else if authMode === "hg-token"}
      <div class="sk-form">
        <div class="sk-inline-btns">
          <a
            href={HG_LOGIN_URL[region]}
            target="_blank"
            rel="noopener noreferrer"
            class="ef-btn ef-btn--sm"
          >
            <ExternalLink size={13} />
            <span>1. 登录{region === "cn" ? "鹰角通行证" : "Gryphline"}</span>
          </a>
          <a
            href={HG_TOKEN_INFO_URL[region]}
            target="_blank"
            rel="noopener noreferrer"
            class="ef-btn ef-btn--sm"
          >
            <ExternalLink size={13} />
            <span>2. 打开 Token 页面并全选复制</span>
          </a>
        </div>

        <label class="sk-field">
          <span class="sk-label">粘贴通行证 Token 或整段返回 JSON</span>
          <textarea
            bind:value={hgTokenInput}
            rows="3"
            spellcheck="false"
            autocomplete="off"
            placeholder={'支持直接粘贴整段 {"code":0,"data":{"content":"..."}} 或纯 content 字符串'}
            class="ef-input sk-textarea"
          ></textarea>
        </label>

        <div class="sk-actions">
          <span class="sk-hint">通过无状态代理换取会话 cred，服务端零日志零存储</span>
          <button
            type="button"
            class="ef-btn ef-btn--primary"
            disabled={busy || !hgTokenInput.trim()}
            onclick={() => void handleHgTokenSubmit()}
          >
            <RefreshCw size={14} />
            <span>{busy ? busyLabel || "换取中..." : "换取并拉取"}</span>
          </button>
        </div>
      </div>
    {:else}
      <div class="sk-form">
        <div class="sk-inline-btns">
          <button
            type="button"
            class="ef-btn ef-btn--sm"
            disabled={busy}
            onclick={() => void handlePickRawJson()}
          >
            <FileUp size={13} />
            <span>选择 JSON 文件</span>
          </button>
          <span class="sk-hint">支持 card/detail 或 user-game-data 原始返回，无需登录</span>
        </div>

        <label class="sk-field">
          <span class="sk-label">粘贴森空岛接口返回 JSON</span>
          <textarea
            bind:value={rawJsonInput}
            rows="5"
            spellcheck="false"
            placeholder="粘贴浏览器开发者工具或第三方脚本保存的森空岛终末地 JSON..."
            class="ef-input sk-textarea"
          ></textarea>
        </label>

        <div class="sk-actions">
          <button
            type="button"
            class="ef-btn ef-btn--primary"
            disabled={busy || !rawJsonInput.trim()}
            onclick={() => void handleRawJsonParse()}
          >
            <span>解析并预览</span>
          </button>
        </div>
      </div>
    {/if}
  {/if}

  {#if errorMsg}
    <div role="alert" class="ef-banner ef-banner--danger">
      <AlertCircle size={14} />
      <span>{errorMsg}</span>
    </div>
  {/if}
</div>

<style>
  .sk-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  :global(.sk-progress) {
    margin: -0.85rem -0.85rem -0.25rem;
    width: calc(100% + 1.7rem);
  }
  .sk-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .sk-session-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  .sk-session-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .sk-qr-layout {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1rem;
    padding: 0.5rem 0;
  }
  @media (min-width: 540px) {
    .sk-qr-layout {
      flex-direction: row;
      align-items: flex-start;
    }
  }
  .sk-qr-box {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 196px;
    height: 196px;
    flex-shrink: 0;
    padding: 2px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-strong);
    background: #ffffff;
    overflow: hidden;
  }
  .sk-qr-img {
    display: block;
    width: 192px;
    height: 192px;
    image-rendering: pixelated;
  }
  .sk-qr-img.is-expired {
    opacity: 0.25;
  }
  .sk-qr-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.375rem;
    color: #525760;
    font-size: 0.75rem;
  }
  .sk-qr-side {
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
    min-width: 0;
    flex: 1;
  }
  .sk-qr-status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.8125rem;
    color: var(--ink);
  }
  .sk-form {
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
  }
  .sk-inline-btns {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .sk-field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .sk-label {
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .sk-textarea {
    height: auto;
    min-height: 4.5rem;
    padding: 0.5rem 0.625rem;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.75rem;
    line-height: 1.5;
    resize: vertical;
  }
  .sk-hint {
    margin: 0;
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.5;
  }
  .sk-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .sk-role-option {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    padding: 0.625rem 0.75rem;
    cursor: pointer;
  }
  .sk-role-option.is-selected {
    background: var(--accent-bg);
  }
  .sk-role-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
    font-size: 0.8125rem;
    color: var(--ink);
    flex: 1;
    min-width: 0;
  }
  .sk-role-uid {
    font-size: 0.6875rem;
    color: var(--ink-muted);
    flex-shrink: 0;
  }
</style>
