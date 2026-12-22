import { toast } from "svelte-sonner";

export function useClipboardCopy(resetMs = 1800) {
  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;

  async function copy(text: string, successMessage?: string): Promise<boolean> {
    if (!text) return false;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        copied = false;
        timer = null;
      }, resetMs);
      if (successMessage) {
        toast.success(successMessage);
      }
      return true;
    } catch {
      toast.error("复制到剪贴板失败，请检查浏览器权限");
      return false;
    }
  }

  return {
    get copied() {
      return copied;
    },
    copy,
  };
}
