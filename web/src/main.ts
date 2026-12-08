import init from "./wasm/brickrail_wasm";
import { draw, Viewport } from "./canvas";
import { BrowserHost } from "./host";
import { Session } from "./session";
import { startPerf, type Timed } from "./perf";
import { DrawTool, EraseTool, SelectTool, type Tool } from "./tools";
import type {
  BlockID,
  DirectedTrackID,
  LayoutCommand,
  DirectedBlockID,
  Point,
  TrainData,
  TrainID,
} from "./types";

await init();
const session = await Session.connect(new BrowserHost());

const canvas = document.getElementById("canvas") as HTMLCanvasElement;
const toolbar = document.getElementById("toolbar")!;
const viewport = new Viewport();
const timed: Timed = new URLSearchParams(location.search).has("perf")
  ? startPerf(canvas)
  : (_, work) => work();

const select = new SelectTool(session);
const tools: Record<string, Tool | null> = {
  Select: select,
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
    // The selection belongs to the Select tool and goes when it is put down.
    select.select(null);
    active = name;
    render();
  }),
);
const undo = button("Undo", () => void session.command("Undo"));
const redo = button("Redo", () => void session.command("Redo"));

// What can be done with the selection: a section becomes a block, a block
// is removed. Each shows only while there is something for it to act on.
const addBlockCommand = (section: DirectedTrackID[]): LayoutCommand => ({
  AddBlock: {
    name: null,
    section,
    aligned: { passthrough_speed: null },
    against: { passthrough_speed: null },
  },
});
const addBlock = button("Add block", async () => {
  const selection = select.selection();
  if (selection?.kind !== "section") return;
  const { section } = selection;
  await session.command(addBlockCommand(section));
  // The section is a block now: keep it selected as one.
  const ends = [section[0].track, section[section.length - 1].track];
  const added = session.view().blocks.find((block) => {
    const { tracks } = block;
    return ends.includes(tracks[0]) && ends.includes(tracks[tracks.length - 1]);
  });
  if (added) select.select({ kind: "block", block: added.id });
  render();
});
const removeBlock = button("Remove block", async () => {
  const selection = select.selection();
  if (selection?.kind !== "block") return;
  await session.command({ RemoveBlock: selection.block });
  render();
});

// A selected block that is no train's home takes one: a train that has no
// home yet, or else a new one. The train whose home the selected block is
// can be reversed, which swaps its travel direction, or removed.
const selectedBlock = (): BlockID | null => {
  const selection = select.selection();
  return selection?.kind === "block" ? selection.block : null;
};
const homeTrain = (block: BlockID | null): [TrainID, TrainData] | null =>
  [...session.trains()].find(([, data]) => data.home?.block === block) ?? null;
const placeTrain = button("Place train", () => {
  const block = selectedBlock();
  if (block === null) return;
  const trains = session.trains();
  const [train, data] = [...trains].find(([, data]) => !data.home) ?? [
    Math.max(-1, ...trains.keys()) + 1,
    { name: `Train ${trains.size + 1}`, strategy: null },
  ];
  const home: DirectedBlockID = { block, direction: "Aligned" };
  void session.command({ SetTrain: { train, data: { ...data, home } } });
});
const reverseTrain = button("Reverse train", () => {
  const [train, data] = homeTrain(selectedBlock()) ?? [];
  if (train === undefined || !data?.home) return;
  const home: DirectedBlockID = {
    block: data.home.block,
    direction: data.home.direction === "Aligned" ? "Against" : "Aligned",
  };
  void session.command({ SetTrain: { train, data: { ...data, home } } });
});
const removeTrain = button("Remove train", () => {
  const placed = homeTrain(selectedBlock());
  if (placed) void session.command({ SetTrain: { train: placed[0], data: null } });
});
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
    const selection = select.selection();
    const section = selection?.kind === "section" ? selection.section : null;
    const refused = section && session.check(addBlockCommand(section));
    addBlock.hidden = !section;
    addBlock.disabled = Boolean(refused);
    addBlock.title = refused ? `Rejected: ${JSON.stringify(refused)}` : "";
    removeBlock.hidden = selection?.kind !== "block";
    const placed = homeTrain(selectedBlock());
    placeTrain.hidden = selection?.kind !== "block" || placed !== null;
    reverseTrain.hidden = removeTrain.hidden = placed === null;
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

// The primary button, a finger or a pen works the active tool, and pans
// under the Pan tool, which is how a device without a middle button moves
// the view. The middle button pans whatever tool is active, also in the
// middle of a tool's gesture, which goes on where it was once the button is
// let go: the layout stays put under the pointer while it pans.
const PRIMARY = 1;
const MIDDLE = 4;
let gesture: { kind: "tool" | "pan" | "pinch"; last: Point } | null = null;
// Two fingers move the view whatever tool is active: the layout stays under
// both, so spreading them zooms and moving them together pans. The second
// finger takes back what the first had begun with the tool, and once two
// have been down the tool gets nothing until all are lifted.
const touches = new Map<number, Point>();
let pinch: { centre: Point; spread: number } | null = null;
function pinchNow(): { centre: Point; spread: number } | null {
  const [a, b] = [...touches.values()];
  if (!a || !b) return null;
  return {
    centre: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2],
    spread: Math.hypot(a[0] - b[0], a[1] - b[1]),
  };
}
function touchLifted(event: PointerEvent): boolean {
  touches.delete(event.pointerId);
  if (gesture?.kind !== "pinch") return false;
  pinch = pinchNow();
  if (touches.size === 0) gesture = null;
  render();
  return true;
}
canvas.addEventListener("pointerdown", (event) => {
  if (event.pointerType === "touch") {
    touches.set(event.pointerId, screenPoint(event));
    if (touches.size === 2) {
      canvas.setPointerCapture(event.pointerId);
      if (gesture?.kind === "tool") tools[active]?.cancel();
      tools[active]?.hover(null);
      gesture = { kind: "pinch", last: screenPoint(event) };
      pinch = pinchNow();
      render();
      return;
    }
  }
  if (gesture || (event.button !== 0 && event.button !== 1)) return;
  // The middle button would otherwise start the browser's autoscroll.
  event.preventDefault();
  canvas.setPointerCapture(event.pointerId);
  const tool = event.button === 0 ? tools[active] : null;
  gesture = { kind: tool ? "tool" : "pan", last: screenPoint(event) };
  if (tool) timed("input", () => tool.down(viewport.toLayout(gesture!.last)));
  render();
});
// A middle button pressed during a gesture raises no pointerdown of its own.
canvas.addEventListener("mousedown", (event) => {
  if (event.button === 1) event.preventDefault();
});
canvas.addEventListener("pointermove", (event) => {
  const point = screenPoint(event);
  if (touches.has(event.pointerId)) touches.set(event.pointerId, point);
  if (gesture?.kind === "pinch") {
    const next = pinchNow();
    if (pinch && next) {
      viewport.pan(
        next.centre[0] - pinch.centre[0],
        next.centre[1] - pinch.centre[1],
      );
      if (pinch.spread > 0 && next.spread > 0) {
        viewport.zoom(next.spread / pinch.spread, next.centre);
      }
      pinch = next;
      render();
    }
    return;
  }
  if (!gesture) {
    timed("input", () => tools[active]?.hover(viewport.toLayout(point)));
    render();
    return;
  }
  if (gesture.kind === "tool" && !(event.buttons & PRIMARY)) {
    // The primary button was let go while the middle one is still held: no
    // pointerup comes yet, so the tool's gesture ends here and panning goes
    // on.
    timed("input", () => tools[active]?.up());
    gesture.kind = "pan";
  }
  if (gesture.kind === "tool" && !(event.buttons & MIDDLE)) {
    timed("input", () => tools[active]?.move(viewport.toLayout(point)));
  } else {
    viewport.pan(point[0] - gesture.last[0], point[1] - gesture.last[1]);
  }
  gesture.last = point;
  render();
});
canvas.addEventListener("pointerup", (event) => {
  if (touchLifted(event)) return;
  if (gesture?.kind === "tool") timed("input", () => tools[active]?.up());
  gesture = null;
  render();
});
canvas.addEventListener("pointerleave", () => {
  tools[active]?.hover(null);
  render();
});
canvas.addEventListener("pointercancel", (event) => {
  if (touchLifted(event)) return;
  if (gesture?.kind === "tool") tools[active]?.cancel();
  gesture = null;
  render();
});
// A mouse wheel zooms. A touchpad pans with two fingers and zooms with a
// pinch, which the browser reports as a wheel with the control key held.
// Both arrive as wheel events and nothing says which device sent one, so it
// is told from the numbers: a mouse wheel turns in whole notches, of 120 in
// the legacy `wheelDeltaY`, and only vertically. A touchpad's movement now
// and then looks like a notch, so once a run of events is a touchpad's it
// stays one until the events pause.
const WHEEL_RUN_GAP = 150;
let wheelRun = { touchpad: false, last: -Infinity };
function fromTouchpad(event: WheelEvent): boolean {
  if (event.timeStamp - wheelRun.last > WHEEL_RUN_GAP) wheelRun.touchpad = false;
  wheelRun.last = event.timeStamp;
  const legacy = (event as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY;
  const notches =
    event.deltaMode !== WheelEvent.DOM_DELTA_PIXEL ||
    (event.deltaX === 0 &&
      event.deltaY !== 0 &&
      (legacy === undefined
        ? Number.isInteger(event.deltaY) && Math.abs(event.deltaY) >= 50
        : legacy % 120 === 0));
  if (!notches) wheelRun.touchpad = true;
  return wheelRun.touchpad;
}
canvas.addEventListener(
  "wheel",
  (event) => {
    event.preventDefault();
    const point = screenPoint(event);
    const touchpad = fromTouchpad(event);
    if (touchpad && !event.ctrlKey) {
      viewport.pan(-event.deltaX, -event.deltaY);
    } else {
      // A pinch reports far smaller numbers than a wheel's notch.
      viewport.zoom(Math.exp(-event.deltaY / (touchpad ? 100 : 400)), point);
    }
    // The layout moved under a pointer that stayed where it was.
    const tool = tools[active];
    if (gesture?.kind === "tool") {
      timed("input", () => tool?.move(viewport.toLayout(point)));
    } else if (!gesture) {
      timed("input", () => tool?.hover(viewport.toLayout(point)));
    }
    render();
  },
  { passive: false },
);

render();
