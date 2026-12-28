export interface PickFileOptions {
  accept?: string;
  multiple?: boolean;
}

/**
 * Opens the native file picker via an ephemeral off-screen file input element
 * and cleans up the DOM element as soon as the user selects or cancels.
 */
export function pickFiles(options: PickFileOptions = {}): Promise<File[]> {
  return new Promise((resolve) => {
    if (typeof document === "undefined") {
      resolve([]);
      return;
    }
    const input = document.createElement("input");
    input.type = "file";
    if (options.accept) input.accept = options.accept;
    if (options.multiple) input.multiple = true;
    input.style.position = "fixed";
    input.style.left = "-9999px";
    input.style.opacity = "0";

    let settled = false;
    let focusTimer: ReturnType<typeof setTimeout> | null = null;

    const finish = (files: File[]) => {
      if (settled) return;
      settled = true;
      if (focusTimer != null) clearTimeout(focusTimer);
      window.removeEventListener("focus", handleWindowFocus);
      input.remove();
      resolve(files);
    };

    const handleWindowFocus = () => {
      focusTimer = setTimeout(() => {
        if (!settled) {
          finish(input.files ? Array.from(input.files) : []);
        }
      }, 300);
    };

    input.addEventListener("change", () => {
      finish(input.files ? Array.from(input.files) : []);
    });
    input.addEventListener("cancel", () => {
      finish([]);
    });

    document.body.appendChild(input);
    window.addEventListener("focus", handleWindowFocus, { once: true });
    input.click();
  });
}

export async function pickJsonFile(): Promise<File | null> {
  const files = await pickFiles({ accept: ".json,application/json" });
  return files[0] ?? null;
}

export function downloadJson(filename: string, data: unknown): void {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
