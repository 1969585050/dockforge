const priority = { poll: 0, docker: 1, projects: 2, all: 3 };
type Refresh = keyof typeof priority;

// 定时器复用当前请求。操作完成后的刷新必须在当前请求之后再读一次。
export function refreshQueue(read: (mode: Refresh) => Promise<void>) {
  let running: Promise<void> | undefined;
  let queued: Refresh | undefined;
  async function drain(mode: Refresh) {
    try {
      for (;;) {
        await read(mode);
        if (!queued) return;
        mode = queued;
        queued = undefined;
      }
    } finally {
      queued = undefined;
      running = undefined;
    }
  }
  return (mode: Refresh) => {
    if (!running) running = Promise.resolve().then(() => drain(mode));
    else if (mode !== "poll" && (!queued || priority[mode] > priority[queued])) queued = mode;
    return running;
  };
}
