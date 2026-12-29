<script lang="ts">
  import { Progress } from "bits-ui";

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

<Progress.Root
  value={active ? clampedValue : null}
  max={100}
  aria-label={active ? label : undefined}
  aria-hidden={active ? undefined : "true"}
  class={[
    "ef-progress",
    variant === "inline" && "ef-progress--inline",
    fixedTop && "ef-progress--fixed",
    active && "is-active",
    className,
  ]}
>
  <span
    class={[
      "ef-progress-fill",
      active && !isDeterminate && "ef-progress-bar",
      isDeterminate && "ef-progress-fill--determinate",
    ]}
    style:width={isDeterminate ? `${clampedValue}%` : undefined}
  ></span>
</Progress.Root>
