import { createBirpc, type BirpcReturn } from "birpc";

const DEFAULT_RPC_TIMEOUT_MS = 120_000;

/**
 * Exposes a typed RPC service from inside a Web Worker over `globalThis` message events,
 * without casting `self` to a synthetic port type.
 */
export function exposeWorkerRpc<
  TLocal extends object,
  TRemote extends object = Record<string, never>,
>(
  api: TLocal,
  options?: { eventNames?: (keyof TRemote)[] },
): BirpcReturn<TRemote, TLocal> {
  const listeners = new WeakMap<
    (data: unknown) => void,
    (event: MessageEvent) => void
  >();

  return createBirpc<TRemote, TLocal>(api, {
    post: (data) => globalThis.postMessage(data),
    on: (fn) => {
      const handler = (event: MessageEvent) => fn(event.data);
      listeners.set(fn, handler);
      globalThis.addEventListener("message", handler);
    },
    off: (fn) => {
      const handler = listeners.get(fn);
      if (handler) {
        globalThis.removeEventListener("message", handler);
        listeners.delete(fn);
      }
    },
    ...(options?.eventNames ? { eventNames: options.eventNames } : {}),
  });
}

export interface WorkerRpcClientOptions<
  TLocal extends object = Record<string, never>,
> {
  createWorker: () => Worker;
  localApi?: TLocal;
  timeoutMs?: number;
  errorPrefix: string;
  disposeReason: string;
  onError?: (message: string) => void;
}

export interface WorkerRpcClient<
  TRemote extends object,
  TLocal extends object = Record<string, never>,
> {
  getRpc(): BirpcReturn<TRemote, TLocal>;
  dispose(reason?: string): void;
  isAlive(): boolean;
}

/**
 * Manages a lazy singleton Web Worker + `birpc` client handle with unified
 * message listener cleanup, error recovery, and explicit disposal.
 */
export function createWorkerRpcClient<
  TRemote extends object,
  TLocal extends object = Record<string, never>,
>(
  options: WorkerRpcClientOptions<TLocal>,
): WorkerRpcClient<TRemote, TLocal> {
  let handle: {
    worker: Worker;
    rpc: BirpcReturn<TRemote, TLocal>;
  } | null = null;

  const dispose = (reason = options.disposeReason): void => {
    if (!handle) return;
    const current = handle;
    handle = null;
    const err = new Error(reason);
    try {
      current.rpc.$close(err);
    } catch {
      // Ignore close errors during worker teardown
    }
    try {
      current.worker.terminate();
    } catch {
      // Ignore terminate errors during worker teardown
    }
  };

  const getRpc = (): BirpcReturn<TRemote, TLocal> => {
    if (typeof Worker === "undefined") {
      throw new Error("当前环境不支持 Web Worker");
    }
    if (!handle) {
      const worker = options.createWorker();
      const listeners = new Map<
        (data: unknown) => void,
        (event: MessageEvent) => void
      >();
      const rpc = createBirpc<TRemote, TLocal>(
        (options.localApi ?? {}) as TLocal,
        {
          post: (data) => worker.postMessage(data),
          on: (fn) => {
            const handler = (event: MessageEvent) => fn(event.data);
            listeners.set(fn, handler);
            worker.addEventListener("message", handler);
          },
          off: (fn) => {
            const handler = listeners.get(fn);
            if (handler) {
              worker.removeEventListener("message", handler);
              listeners.delete(fn);
            }
          },
          timeout: options.timeoutMs ?? DEFAULT_RPC_TIMEOUT_MS,
        },
      );
      worker.onmessageerror = () => {
        const msg = `${options.errorPrefix}结果反序列化失败，请重试`;
        dispose(msg);
        options.onError?.(msg);
      };
      worker.onerror = (event: ErrorEvent) => {
        const detail = event.message?.trim();
        const msg = detail
          ? `${options.errorPrefix}线程异常：${detail}`
          : `${options.errorPrefix}线程异常，请重试`;
        dispose(msg);
        options.onError?.(msg);
      };
      handle = { worker, rpc };
    }
    return handle.rpc;
  };

  return {
    getRpc,
    dispose,
    isAlive: () => handle !== null,
  };
}
