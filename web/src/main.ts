import init from "./wasm/brickrail_wasm";
import { draw, Viewport } from "./canvas";
import { BrowserHost } from "./host";
import { Session } from "./session";
import { startPerf, type Timed } from "./perf";
import { DrawTool, EraseTool, type Tool } from "./tools";
import type { Point } from "./types";

await init();
const session = await Session.connect(new BrowserHost());

const canvas = document.getElementById("canvas") as HTMLCanvasElement;
const toolbar = document.getElementById("toolbar")!;
const viewport = new Viewport();
const timed: Timed = new URLSearchParams(location.search).has("perf")
  ? startPerf(canvas)
  : (_, work) => work();

const tools: Record<string, Tool | null> = {
  Draw: new DrawTool(session),
  Erase: new EraseTool(session),
  // Panning moves the view, not the layout, so it is no tool of the core's.
  Pan: null,
};
let active = "Draw";

function button(label: string, onClick: () => void): HTMLButtonElement {
  const element = document.createElement("button");
  element.textContent = label;
  element.addEventListener("click", onClick);
  toolbar.append(element);
  return element;
}

const toolButtons = Object.keys(tools).map((name) =>
  button(name, () => {
    tools[active]?.cancel();
    tools[active]?.hover(null);
    active = name;
    render();
  }),
);
const undo = button("Undo", () => void session.command("Undo"));
const redo = button("Redo", () => void session.command("Redo"));
const status = document.createElement("span");
status.id = "status";
toolbar.append(status);

let scheduled = false;
function render() {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    const highlight = tools[active]?.highlight() ?? { cells: [], tracks: [] };
    timed("draw", () => draw(canvas, viewport, session.view(), highlight));
    toolButtons.forEach((element) =>
      element.setAttribute(
        "aria-pressed",
        String(element.textContent === active),
      ),
    );
    undo.disabled = !session.canUndo;
    redo.disabled = !session.canRedo;
    status.textContent = session.rejection
      ? `Rejected: ${JSON.stringify(session.rejection)}`
      : "";
  });
}
session.onChange = render;
window.addEventListener("resize", render);

const screenPoint = (event: PointerEvent | WheelEvent): Point => [
  event.offsetX,
  event.offsetY,
];

// One gesture at a time. The middle button pans whatever tool is active; the
// primary button, a finger or a pen works the tool, and pans under the Pan
// tool, which is how a device without a middle button moves the view.
let gesture: { kind: "tool" | "pan"; last: Point } | null = null;
canvas.addEventListener("pointerdown", (event) => {
  if (gesture || (event.button !== 0 && event.button !== 1)) return;
  // The middle button would otherwise start the browser's autoscroll.
  event.preventDefault();
  canvas.setPointerCapture(event.pointerId);
  const tool = event.button === 0 ? tools[active] : null;
  gesture = { kind: tool ? "tool" : "pan", last: screenPoint(event) };
  if (tool) timed("input", () => tool.down(viewport.toLayout(gesture!.last)));
  render();
});
canvas.addEventListener("pointermove", (event) => {
  const point = screenPoint(event);
  if (!gesture) {
    timed("input", () => tools[active]?.hover(viewport.toLayout(point)));
    render();
    return;
  }
  if (gesture.kind === "tool") {
    timed("input", () => tools[active]?.move(viewport.toLayout(point)));
  } else {
    viewport.pan(point[0] - gesture.last[0], point[1] - gesture.last[1]);
  }
  gesture.last = point;
  render();
});
canvas.addEventListener("pointerup", () => {
  if (gesture?.kind === "tool") timed("input", () => tools[active]?.up());
  gesture = null;
  render();
});
canvas.addEventListener("pointerleave", () => {
  tools[active]?.hover(null);
  render();
});
canvas.addEventListener("pointercancel", () => {
  if (gesture?.kind === "tool") tools[active]?.cancel();
  gesture = null;
  render();
});
canvas.addEventListener(
  "wheel",
  (event) => {
    event.preventDefault();
    viewport.zoom(Math.exp(-event.deltaY / 400), screenPoint(event));
    render();
  },
  { passive: false },
);

render();
