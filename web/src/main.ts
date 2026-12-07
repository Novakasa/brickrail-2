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
    timed("draw", () => draw(canvas, viewport, session.view()));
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

let dragging = false;
canvas.addEventListener("pointerdown", (event) => {
  canvas.setPointerCapture(event.pointerId);
  dragging = true;
  timed("input", () =>
    tools[active]?.down(viewport.toLayout(screenPoint(event))),
  );
  render();
});
canvas.addEventListener("pointermove", (event) => {
  if (!dragging) return;
  const tool = tools[active];
  if (tool) timed("input", () => tool.move(viewport.toLayout(screenPoint(event))));
  else viewport.pan(event.movementX, event.movementY);
  render();
});
canvas.addEventListener("pointerup", () => {
  dragging = false;
  timed("input", () => tools[active]?.up());
  render();
});
canvas.addEventListener("pointercancel", () => {
  dragging = false;
  tools[active]?.cancel();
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
