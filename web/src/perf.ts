/**
 * A diagnostic overlay, shown when the page is opened with `?perf`. It
 * watches the gap between animation frames and, for every gap over 100 ms,
 * lists how much of it this page's own code took: drawing, input handling,
 * and the rest, which is the browser's (rasterizing, compositing, garbage
 * collection, other tabs).
 */
export type Timed = <T>(kind: "draw" | "input", work: () => T) => T;

export function startPerf(canvas: HTMLCanvasElement): Timed {
  const overlay = document.createElement("pre");
  overlay.style.cssText =
    "position:fixed;left:8px;bottom:8px;margin:0;padding:6px 8px;" +
    "background:#000c;color:#fff;font:12px monospace;cursor:pointer";
  overlay.title = "Click to copy";
  overlay.addEventListener("click", () => {
    void navigator.clipboard.writeText(overlay.textContent ?? "").then(() => {
      copied = true;
      show();
    });
  });
  document.body.append(overlay);
  let copied = false;

  const spent = { draw: 0, input: 0 };
  const spikes: string[] = [];
  let frames = 0;
  let last = performance.now();
  const started = last;

  const show = () => {
    overlay.textContent = [
      `canvas ${canvas.width}x${canvas.height}, pixel ratio ${window.devicePixelRatio}`,
      `${frames} frames, ${spikes.length} gaps over 100 ms (newest first):`,
      ...spikes.slice(0, 10),
      copied ? "(copied)" : "(click to copy)",
    ].join("\n");
    copied = false;
  };

  const tick = (now: number) => {
    const gap = now - last;
    last = now;
    frames++;
    if (gap > 100 && !document.hidden) {
      const other = gap - spent.draw - spent.input;
      spikes.unshift(
        `at ${((now - started) / 1000).toFixed(1)}s: ${gap.toFixed(0)} ms` +
          ` = draw ${spent.draw.toFixed(1)} + input ${spent.input.toFixed(1)}` +
          ` + browser ${other.toFixed(0)}`,
      );
    }
    spent.draw = 0;
    spent.input = 0;
    if (frames % 30 === 0 || gap > 100) show();
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  show();

  return (kind, work) => {
    const before = performance.now();
    try {
      return work();
    } finally {
      spent[kind] += performance.now() - before;
    }
  };
}
