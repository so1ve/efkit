<script lang="ts">
  let {
    active = false,
    value = null,
    variant = "edge",
    fixedTop = false,
    label = "正在加载",
    class: className = "",
  }: {
    active?: boolean;
    value?: number | null;
    variant?: "edge" | "inline";
    fixedTop?: boolean;
    label?: string;
    class?: string;
  } = $props();

  const isDeterminate = $derived(typeof value === "number" && Number.isFinite(value));
  const clampedValue = $derived(
    isDeterminate ? Math.max(0, Math.min(100, Math.round(value as number))) : null,
  );
</script>

<div
  class={[
    "ef-progress",
    variant === "inline" && "ef-progress--inline",
    fixedTop && "ef-progress--fixed",
    active && "is-active",
    className,
  ]}
  role={active ? "progressbar" : undefined}
  aria-label={active ? label : undefined}
  aria-hidden={active ? undefined : "true"}
  aria-valuemin={active && isDeterminate ? 0 : undefined}
  aria-valuemax={active && isDeterminate ? 100 : undefined}
  aria-valuenow={active && clampedValue != null ? clampedValue : undefined}
>
  <span
    class={[
      "ef-progress-fill",
      active && !isDeterminate && "ef-progress-bar",
      isDeterminate && "ef-progress-fill--determinate",
    ]}
    style:width={isDeterminate ? `${clampedValue}%` : undefined}
  ></span>
</div>
