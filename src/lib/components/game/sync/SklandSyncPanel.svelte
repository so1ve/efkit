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
  import { RadioGroup } from "bits-ui";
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
    { value: "cn", label: "国服" },
    { value: "global", label: "国际服" },
  ];

  let region = $state<SklandRegion>("cn");
  let authModeByRegion = $state<Record<SklandRegion, AuthMode>>({
    cn: "qr",
    global: "cred",
  });
  const authMode = $derived(authModeByRegion[region]);

  const authOptions = $derived<readonly SegmentedOption<AuthMode>[]>(
    region === "cn"
      ? [
          { value: "qr", label: "App 扫码", icon: QrCode },
          { value: "cred", label: "cred 凭证", icon: KeyRound },
          { value: "hg-token", label: "通行证 Token" },
          { value: "raw-json", label: "原始 JSON" },
        ]
      : [
          { value: "cred", label: "cred 凭证", icon: KeyRound },
          { value: "hg-token", label: "通行证 Token" },
          { value: "raw-json", label: "原始 JSON" },
        ],
  );

  let credInput = $state("");
  let hgTokenInput = $state("");
  let rawJsonInput = $state("");

  let credential = $state<SklandCredential | null>(null);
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

  function displayServerOf(r: SklandEndfieldRole): string {
    if (r.channelName && (!r.serverName || r.serverName.toLowerCase() === "china")) {
      return r.channelName;
    }
    return r.serverName || r.channelName || "";
  }

  function resetQr() {
    qrSessionSeq++;
    qrScanId = "";
    qrDataUrl = "";
    qrState = "idle";
  }

  function clearSession() {
    credential = null;
    roles = [];
    selectedRoleKey = "";
    preview = null;
    errorMsg = null;
    resetQr();
  }

  function handleRegionChange(next: SklandRegion) {
    if (next === region) return;
    region = next;
    clearSession();
  }

  function handleAuthModeChange(next: AuthMode) {
    if (next === authMode) return;
    authModeByRegion = { ...authModeByRegion, [region]: next };
    errorMsg = null;
    if (next !== "qr") {
      resetQr();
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
        width: 176,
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
      qrState = "expired";
      errorMsg = err instanceof Error ? err.message : "二维码创建失败，请点击刷新重试";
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
      roles = bound.roles;
      if (bound.roles.length === 0) {
        errorMsg = "该账号未绑定《明日方舟：终末地》角色，请确认区服或账号是否正确";
        return;
      }
      const def = bound.roles.find((r) => r.isDefault) ?? bound.roles[0]!;
      selectedRoleKey = roleKeyOf(def);
      if (bound.roles.length === 1) {
        await fetchSelectedRoleData(nextCred, def);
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
  ) {
    if (!activeCred) return;
    const role =
      overrideRole ?? roles.find((r) => roleKeyOf(r) === selectedRoleKey) ?? roles[0];
    if (!role) return;

    busy = true;
    busyLabel = "拉取角色与仓库数据...";
    errorMsg = null;
    try {
      const [bundle] = await Promise.all([
        fetchEndfieldAccountBundle(activeCred, role),
        ensureIntegrationCatalogs(),
      ]);
      preview = parseSklandSyncData({
        cardDetail: bundle.cardDetail,
        materialList: bundle.materialList,
        userGameData: bundle.userGameData,
        expectedRole: {
          roleId: role.roleId,
          serverId: role.serverId,
          nickname: role.nickname,
          serverName: role.serverName,
          channelName: role.channelName,
        },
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
      toast.success("已复制提取脚本，在网页版 F12 控制台粘贴回车即可");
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
    <div class="sk-session-head">
      <div class="sk-conn-status">
        <span class="sk-dot sk-dot--ok" aria-hidden="true"></span>
        <span>已连接{region === "cn" ? "国服森空岛" : "国际服 Skport"}</span>
      </div>
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--ghost"
        disabled={busy}
        onclick={clearSession}
      >
        <LogOut size={12} />
        <span>切换账号</span>
      </button>
    </div>

    {#if roles.length === 1}
      {const role = $derived(roles[0]!)}
      <div class="sk-role-card">
        <div class="sk-role-identity">
          <strong class="sk-role-name">{role.nickname}</strong>
          <span class="sk-role-uid tabular-nums">UID {role.roleId}</span>
        </div>
        <div class="sk-role-tags">
          {#if displayServerOf(role)}
            <span class="ef-badge">{displayServerOf(role)}</span>
          {/if}
          {#if role.level != null}
            <span class="ef-badge tabular-nums">Lv.{role.level}</span>
          {/if}
        </div>
      </div>
    {:else if roles.length > 1}
      <RadioGroup.Root
        bind:value={selectedRoleKey}
        aria-label="选择终末地角色"
        class="ef-list sk-role-list"
      >
        {#each roles as role (roleKeyOf(role))}
          {const key = $derived(roleKeyOf(role))}
          {const selected = $derived(selectedRoleKey === key)}
          <RadioGroup.Item
            value={key}
            class={["sk-role-row", selected && "is-selected"]}
          >
            <span class={["sk-radio-mark", selected && "is-selected"]} aria-hidden="true">
              {#if selected}
                <Check size={11} />
              {/if}
            </span>
            <div class="sk-role-identity">
              <div class="sk-role-title">
                <strong class="sk-role-name">{role.nickname}</strong>
                {#if role.isDefault}
                  <span class="ef-badge ef-badge--accent">默认</span>
                {/if}
              </div>
              <span class="sk-role-uid tabular-nums">UID {role.roleId}</span>
            </div>
            <div class="sk-role-tags">
              {#if displayServerOf(role)}
                <span class="ef-badge">{displayServerOf(role)}</span>
              {/if}
              {#if role.level != null}
                <span class="ef-badge tabular-nums">Lv.{role.level}</span>
              {/if}
            </div>
          </RadioGroup.Item>
        {/each}
      </RadioGroup.Root>
    {/if}

    {#if errorMsg}
      <div role="alert" class="ef-banner ef-banner--danger">
        <AlertCircle size={14} />
        <span>{errorMsg}</span>
      </div>
    {/if}

    {#if roles.length > 0}
      <div class="sk-footer">
        <span class="sk-hint">凭证仅驻留内存，关闭页面即失效</span>
        <button
          type="button"
          class="ef-btn ef-btn--primary"
          disabled={busy || !selectedRoleKey}
          onclick={() => void fetchSelectedRoleData()}
        >
          <RefreshCw size={14} />
          <span>{busy ? busyLabel || "拉取中..." : errorMsg ? "重试拉取" : "拉取角色数据"}</span>
        </button>
      </div>
    {/if}
  {:else}
    <div class="sk-toolbar">
      <SegmentedControl
        value={authMode}
        options={authOptions}
        ariaLabel="选择同步方式"
        onchange={handleAuthModeChange}
      />
      <SegmentedControl
        value={region}
        options={REGION_OPTIONS}
        ariaLabel="选择服务器区域"
        onchange={handleRegionChange}
      />
    </div>

    {#if authMode === "qr"}
      <div class="sk-qr-stage">
        <div class="sk-qr-frame" aria-busy={qrState === "creating"}>
          {#if qrDataUrl}
            <img
              src={qrDataUrl}
              alt="森空岛 App 登录二维码"
              width="176"
              height="176"
              class={["sk-qr-img", qrState === "expired" && "is-expired"]}
            />
            {#if qrState === "expired"}
              <button
                type="button"
                class="sk-qr-overlay"
                disabled={busy}
                onclick={() => void startQrSession()}
              >
                <RefreshCw size={18} />
                <span>点击刷新</span>
              </button>
            {/if}
          {:else}
            <div class="sk-qr-placeholder">
              <QrCode size={24} />
              <span>{qrState === "creating" ? "生成二维码..." : "暂未生成"}</span>
            </div>
          {/if}
        </div>

        <div class="sk-qr-guide">
          <div class="sk-qr-status">
            <span
              class={[
                "sk-dot",
                qrState === "scanned"
                  ? "sk-dot--ok"
                  : qrState === "expired"
                    ? "sk-dot--warn"
                    : "sk-dot--accent",
              ]}
              aria-hidden="true"
            ></span>
            <strong>
              {#if qrState === "scanned"}
                已扫码，请在手机端确认授权
              {:else if qrState === "expired"}
                二维码已过期
              {:else if qrState === "creating"}
                正在生成二维码
              {:else}
                使用森空岛 App 扫码登录
              {/if}
            </strong>
          </div>

          <ol class="sk-steps">
            <li>打开手机端森空岛 App，使用右上角扫一扫</li>
            <li>确认授权后自动读取终末地角色与仓库数据</li>
          </ol>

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
        <div class="sk-step-strip">
          <a
            href={SKLAND_WEB_URL[region]}
            target="_blank"
            rel="noopener noreferrer"
            class="ef-btn ef-btn--sm"
          >
            <span class="ef-step-num">1</span>
            <span>打开{region === "cn" ? "森空岛" : "Skport"}网页版</span>
            <ExternalLink size={12} />
          </a>
          <button type="button" class="ef-btn ef-btn--sm" onclick={() => void copySnippet()}>
            <span class="ef-step-num">2</span>
            <span>复制控制台提取脚本</span>
            <Copy size={12} />
          </button>
        </div>

        <label class="sk-field">
          <span class="sk-label">粘贴 cred 或 cred,token</span>
          <textarea
            bind:value={credInput}
            rows="3"
            spellcheck="false"
            autocomplete="off"
            placeholder="在网页版 F12 控制台运行提取脚本后，将剪贴板内容粘贴到这里"
            class="ef-input sk-textarea"
          ></textarea>
        </label>

        {#if errorMsg}
          <div role="alert" class="ef-banner ef-banner--danger">
            <AlertCircle size={14} />
            <span>{errorMsg}</span>
          </div>
        {/if}

        <div class="sk-footer">
          <span class="sk-hint">仅用于本次会话拉取，服务端不保存凭证</span>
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
        <div class="sk-step-strip">
          <a
            href={HG_LOGIN_URL[region]}
            target="_blank"
            rel="noopener noreferrer"
            class="ef-btn ef-btn--sm"
          >
            <span class="ef-step-num">1</span>
            <span>登录{region === "cn" ? "鹰角通行证" : "Gryphline"}</span>
            <ExternalLink size={12} />
          </a>
          <a
            href={HG_TOKEN_INFO_URL[region]}
            target="_blank"
            rel="noopener noreferrer"
            class="ef-btn ef-btn--sm"
          >
            <span class="ef-step-num">2</span>
            <span>打开 Token 页面并全选复制</span>
            <ExternalLink size={12} />
          </a>
        </div>

        <label class="sk-field">
          <span class="sk-label">粘贴通行证 Token 或整段返回 JSON</span>
          <textarea
            bind:value={hgTokenInput}
            rows="3"
            spellcheck="false"
            autocomplete="off"
            placeholder={'支持整段 {"code":0,"data":{"content":"..."}} 或纯 content 字符串'}
            class="ef-input sk-textarea"
          ></textarea>
        </label>

        {#if errorMsg}
          <div role="alert" class="ef-banner ef-banner--danger">
            <AlertCircle size={14} />
            <span>{errorMsg}</span>
          </div>
        {/if}

        <div class="sk-footer">
          <span class="sk-hint">仅用于换取本次会话凭证，服务端零存储</span>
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
        <div class="sk-step-strip">
          <button
            type="button"
            class="ef-btn ef-btn--sm"
            disabled={busy}
            onclick={() => void handlePickRawJson()}
          >
            <FileUp size={13} />
            <span>选择 JSON 文件</span>
          </button>
          <span class="sk-hint">支持 card/detail 或 user-game-data 原始 JSON</span>
        </div>

        <label class="sk-field">
          <span class="sk-label">粘贴森空岛接口返回 JSON</span>
          <textarea
            bind:value={rawJsonInput}
            rows="5"
            spellcheck="false"
            placeholder="粘贴浏览器开发者工具或导出脚本保存的森空岛终末地 JSON..."
            class="ef-input sk-textarea"
          ></textarea>
        </label>

        {#if errorMsg}
          <div role="alert" class="ef-banner ef-banner--danger">
            <AlertCircle size={14} />
            <span>{errorMsg}</span>
          </div>
        {/if}

        <div class="sk-footer">
          <span class="sk-hint">纯本地解析，不发起网络请求</span>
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

    {#if authMode === "qr" && errorMsg}
      <div role="alert" class="ef-banner ef-banner--danger">
        <AlertCircle size={14} />
        <span>{errorMsg}</span>
      </div>
    {/if}

    {#if authMode === "qr"}
      <p class="sk-footnote">凭证仅驻留当前页面内存，服务端不保存任何账号凭据。</p>
    {/if}
  {/if}
</div>

<style>
  .sk-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.875rem;
  }
  :global(.sk-progress) {
    margin: -0.85rem -0.85rem -0.35rem;
    width: calc(100% + 1.7rem);
  }
  .sk-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .sk-session-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .sk-conn-status {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .sk-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .sk-dot--ok {
    background: var(--ok);
  }
  .sk-dot--accent {
    background: var(--accent-bright);
  }
  .sk-dot--warn {
    background: var(--warn);
  }
  .sk-role-card {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.625rem 1rem;
    padding: 0.875rem 1rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  :global(.sk-role-row) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    padding: 0.75rem 0.875rem;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
    transition: background-color var(--motion-fast) ease;
  }
  :global(.sk-role-row:hover) {
    background: var(--surface-subtle);
  }
  :global(.sk-role-row[data-state="checked"]) {
    background: color-mix(in srgb, var(--accent-bg) 55%, var(--surface-raised));
  }
  .sk-radio-mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1rem;
    height: 1rem;
    flex-shrink: 0;
    border-radius: 999px;
    border: 1.5px solid var(--border-strong);
    background: var(--surface);
    color: var(--accent-ink);
  }
  .sk-radio-mark.is-selected {
    border-color: var(--accent-bright);
    background: var(--accent-bright);
  }
  .sk-role-identity {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
    flex: 1;
  }
  .sk-role-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .sk-role-name {
    font-size: 0.9375rem;
    font-weight: 700;
    color: var(--ink);
    line-height: 1.25;
  }
  .sk-role-uid {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.75rem;
    color: var(--ink-secondary);
    line-height: 1.3;
  }
  .sk-role-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
    flex-shrink: 0;
  }
  .sk-qr-stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1.125rem;
    padding: 1rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  @media (min-width: 540px) {
    .sk-qr-stage {
      flex-direction: row;
      align-items: center;
      padding: 1.125rem 1.25rem;
    }
  }
  .sk-qr-frame {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 184px;
    height: 184px;
    flex-shrink: 0;
    padding: 4px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-strong);
    background: #ffffff;
    overflow: hidden;
  }
  .sk-qr-img {
    display: block;
    width: 176px;
    height: 176px;
    image-rendering: pixelated;
    transition: opacity var(--motion-fast) ease;
  }
  .sk-qr-img.is-expired {
    opacity: 0.16;
  }
  .sk-qr-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.375rem;
    border: 0;
    background: rgba(17, 19, 23, 0.72);
    color: #ffffff;
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }
  .sk-qr-overlay:hover:not(:disabled) {
    background: rgba(17, 19, 23, 0.84);
  }
  .sk-qr-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.375rem;
    color: #525760;
    font-size: 0.75rem;
  }
  .sk-qr-guide {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    min-width: 0;
    flex: 1;
  }
  .sk-qr-status {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.875rem;
    color: var(--ink);
  }
  .sk-steps {
    margin: 0;
    padding-left: 1.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.75rem;
    color: var(--ink-secondary);
    line-height: 1.5;
  }
  .sk-form {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .sk-step-strip,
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
    min-height: 4.75rem;
    padding: 0.55rem 0.675rem;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.75rem;
    line-height: 1.5;
    resize: vertical;
  }
  .sk-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 0.75rem;
    padding-top: 0.25rem;
  }
  .sk-hint {
    margin: 0;
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.45;
  }
  .sk-footnote {
    margin: 0;
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.45;
  }
</style>
