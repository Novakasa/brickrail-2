/**
 * A diagnostic overlay, shown when the page is opened with `?perf`. It
 * watches the gap between animation frames and, for every gap over 100 ms,
 * lists how much of it this page's own code took: drawing, input handling,
 * and the rest, which is the browser's (rasterizing, compositing, garbage
 * collection, other tabs). Of drawing it tells apart the query for the slot
 * grips, which is too short to make a gap: of that it shows the last and
 * the longest besides.
 */
export type Timed = <T>(kind: "draw" | "input" | "slots", work: () => T) => T;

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

  // The slot grips are had while drawing: their time is part of drawing's.
  const spent = { draw: 0, input: 0, slots: 0 };
  const slots = { last: 0, worst: 0, asked: 0 };
  const spikes: string[] = [];
  let frames = 0;
  let last = performance.now();
  const started = last;

  const show = () => {
    overlay.textContent = [
      `canvas ${canvas.width}x${canvas.height}, pixel ratio ${window.devicePixelRatio}`,
      `slot grips: asked ${slots.asked} times, last ${slots.last.toFixed(2)} ms,` +
        ` longest ${slots.worst.toFixed(2)} ms`,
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
          ` = draw ${spent.draw.toFixed(1)} (slot grips ${spent.slots.toFixed(1)})` +
          ` + input ${spent.input.toFixed(1)}` +
          ` + browser ${other.toFixed(0)}`,
      );
    }
    spent.draw = 0;
    spent.input = 0;
    spent.slots = 0;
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
      const took = performance.now() - before;
      spent[kind] += took;
      if (kind === "slots") {
        slots.last = took;
        slots.worst = Math.max(slots.worst, took);
        slots.asked++;
      }
    }
  };
}
