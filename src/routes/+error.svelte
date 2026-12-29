<script lang="ts">
  import { page } from "$app/state";
  import { resolve } from "$app/paths";
  import { AlertTriangle, Home, RotateCcw } from "@lucide/svelte";

  const status = $derived(page.status || 500);
  const message = $derived(
    page.error?.message ||
      (status === 404 ? "找不到请求的页面或干员条目。" : "页面加载时发生意外错误。")
  );
</script>

<svelte:head>
  <title>{status} | EFKit</title>
</svelte:head>

<section class="err-wrap" aria-labelledby="err-heading">
  <div class="ef-panel err-card">
    <div class={["err-code-row", status >= 500 && "is-danger"]}>
      <AlertTriangle size={18} />
      <span class="font-display-num err-code">{status}</span>
    </div>
    <h1 id="err-heading" class="err-title">
      {status === 404 ? "页面不存在" : "页面发生错误"}
    </h1>
    <p class="err-msg">{message}</p>
    <div class="err-actions">
      <a class="ef-btn ef-btn--primary" href={resolve("/")}>
        <Home size={14} />
        <span>返回工具总览</span>
      </a>
      <button
        type="button"
        class="ef-btn"
        onclick={() => window.location.reload()}
      >
        <RotateCcw size={14} />
        <span>重新加载</span>
      </button>
    </div>
  </div>
</section>

<style>
  .err-wrap {
    max-width: 30rem;
    margin: 4rem auto;
    padding: 0 1rem;
  }
  .err-card {
    padding: 1.5rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .err-code-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--warn);
  }
  .err-code-row.is-danger {
    color: var(--danger);
  }
  .err-code {
    font-size: 2rem;
    font-weight: 700;
    line-height: 1;
    color: var(--ink);
  }
  .err-title {
    margin: 0;
    font-size: 1rem;
    font-weight: 700;
    color: var(--ink);
  }
  .err-msg {
    margin: 0;
    font-size: 0.8125rem;
    line-height: 1.6;
    color: var(--ink-secondary);
  }
  .err-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-top: 0.25rem;
  }
</style>
