import init from "./wasm/brickrail_wasm";
import { offers, shortcutOf } from "./actions";
import { animated, draw, Viewport } from "./canvas";
import { BrowserHost } from "./host";
import { Interaction, type Pointer } from "./interaction";
import { mountPanels } from "./panels";
import { Session } from "./session";
import { startPerf, type Timed } from "./perf";
import { onThemeChange, showThemeKnobs } from "./theme";
import type { Point } from "./types";

await init();
const session = await Session.connect(new BrowserHost());
const ui = new Interaction(session);
ui.confirm = (question) => window.confirm(question);
// A layout the host opens takes the place of the one shown: what was
// selected or under way names nothing in it.
session.onOpened = () => ui.reset();

const canvas = document.getElementById("canvas") as HTMLCanvasElement;
const viewport = new Viewport();
const timed: Timed = new URLSearchParams(location.search).has("perf")
  ? startPerf(canvas)
  : (_, work) => work();

const panelsChanged = mountPanels(document.getElementById("panels")!, {
  session,
  interaction: ui,
});
// What the panels show is decided from this much, and they are told only
// when it changes: a pointer moving over the canvas leaves them be.
let panelsShow = "";

// Someone who asked for less motion gets a still picture.
const stillOnly = window.matchMedia("(prefers-reduced-motion: reduce)");
let scheduled = false;
function render() {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame((now) => {
    scheduled = false;
    const control = session.controlView();
    const moves = !stillOnly.matches && animated(control);
    timed("draw", () =>
      draw(
        canvas,
        viewport,
        session.view(),
        ui.highlights(),
        ui.removed(),
        ui.overlay(),
        control,
        session.placed(),
        moves ? now : null,
      ),
    );
    // What moves with time is drawn again each frame, for as long as it does.
    if (moves) render();
    const shown = JSON.stringify([
      session.version,
      session.name,
      session.dirty,
      ui.selection(),
      ui.tool,
      ui.prompt(),
      session.canUndo,
      session.canRedo,
      session.rejection,
    ]);
    if (shown !== panelsShow) {
      panelsShow = shown;
      panelsChanged();
    }
  });
}
session.onChange = ui.onChange = render;
onThemeChange(render);
if (new URLSearchParams(location.search).has("theme")) showThemeKnobs();
window.addEventListener("resize", render);

// How far off an element a press still reaches it, on the screen: a finger
// covers more than a mouse pointer points at.
const REACH = { mouse: 4, touch: 14 };
const pointer = (event: PointerEvent | WheelEvent, at: Point): Pointer => {
  const touch = "pointerType" in event && event.pointerType === "touch";
  return {
    point: viewport.toLayout(at),
    tolerance: (touch ? REACH.touch : REACH.mouse) / viewport.scale,
  };
};

// Keys run the actions that name them as their shortcut, where the context
// offers them. Escape takes back the nearest thing: a gesture under way, a
// pick request, else the selection. W, A, S and D move the view for as long as they are held, at a
// steady speed whatever the frame rate: the keys held are what counts, not
// the key events, which repeat in steps.
const PAN_SPEED = 700;
const PAN_KEYS: Record<string, Point> = {
  w: [0, 1],
  s: [0, -1],
  a: [1, 0],
  d: [-1, 0],
};
const held = new Set<string>();
let panning: number | null = null;
function panStep(now: number) {
  const seconds = Math.min((now - (panning ?? now)) / 1000, 0.1);
  const [dx, dy] = [...held].reduce<Point>(
    ([x, y], key) => [x + PAN_KEYS[key][0], y + PAN_KEYS[key][1]],
    [0, 0],
  );
  if (held.size === 0) {
    panning = null;
    return;
  }
  panning = now;
  if (dx !== 0 || dy !== 0) {
    viewport.pan(dx * PAN_SPEED * seconds, dy * PAN_SPEED * seconds);
    render();
  }
  requestAnimationFrame(panStep);
}
window.addEventListener("keyup", (event) => held.delete(event.key.toLowerCase()));
window.addEventListener("blur", () => held.clear());
window.addEventListener("keydown", (event) => {
  const target = event.target as HTMLElement | null;
  if (target?.closest("input, textarea, select")) return;
  const shortcut = shortcutOf(event);
  if (shortcut === "Escape") {
    ui.active()?.cancel();
    // A gesture under way is the nearest thing, and all that is taken back.
    if (gesture?.kind === "tool") return render();
    if (ui.prompt() !== null) ui.cancelRequest();
    else ui.select(null);
    return;
  }
  if (shortcut in PAN_KEYS) {
    held.add(shortcut);
    if (panning === null) {
      panning = performance.now();
      requestAnimationFrame(panStep);
    }
    return;
  }
  const offered = offers({ context: ui.context(), session, interaction: ui });
  const offer = offered.find(
    ({ action, reason }) => action.shortcut === shortcut && reason === null,
  );
  if (!offer || ui.prompt() !== null) return;
  event.preventDefault();
  void ui.perform(offer.effect);
});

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
      if (gesture?.kind === "tool") ui.active()?.cancel();
      ui.active()?.hover(null);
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
  const tool = event.button === 0 ? ui.active() : null;
  gesture = { kind: tool ? "tool" : "pan", last: screenPoint(event) };
  if (tool) timed("input", () => tool.down(pointer(event, gesture!.last)));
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
    timed("input", () => ui.active()?.hover(pointer(event, point)));
    render();
    return;
  }
  if (gesture.kind === "tool" && !(event.buttons & PRIMARY)) {
    // The primary button was let go while the middle one is still held: no
    // pointerup comes yet, so the tool's gesture ends here and panning goes
    // on.
    timed("input", () => ui.active()?.up());
    gesture.kind = "pan";
  }
  if (gesture.kind === "tool" && !(event.buttons & MIDDLE)) {
    timed("input", () => ui.active()?.move(pointer(event, point)));
  } else {
    viewport.pan(point[0] - gesture.last[0], point[1] - gesture.last[1]);
  }
  gesture.last = point;
  render();
});
canvas.addEventListener("pointerup", (event) => {
  if (touchLifted(event)) return;
  if (gesture?.kind === "tool") timed("input", () => ui.active()?.up());
  gesture = null;
  render();
});
canvas.addEventListener("pointerleave", () => {
  ui.active()?.hover(null);
  render();
});
canvas.addEventListener("pointercancel", (event) => {
  if (touchLifted(event)) return;
  if (gesture?.kind === "tool") ui.active()?.cancel();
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
// How far a mouse wheel turned, at 120 to the notch. `deltaY` cannot say:
// its size for one notch depends on the browser and on `deltaMode`, and
// Firefox counts in lines, 3 to the notch, for a page that reads `deltaMode`.
const LINE = 40;
const PAGE = 800;
function wheelTurn(event: WheelEvent): number {
  const legacy = (event as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY;
  if (legacy) return -legacy;
  if (event.deltaMode === WheelEvent.DOM_DELTA_LINE) return event.deltaY * LINE;
  if (event.deltaMode === WheelEvent.DOM_DELTA_PAGE) return event.deltaY * PAGE;
  return event.deltaY;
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
      viewport.zoom(Math.exp(-(touchpad ? event.deltaY / 100 : wheelTurn(event) / 670)), point);
    }
    // The layout moved under a pointer that stayed where it was.
    const tool = ui.active();
    if (gesture?.kind === "tool") {
      timed("input", () => tool?.move(pointer(event, point)));
    } else if (!gesture) {
      timed("input", () => tool?.hover(pointer(event, point)));
    }
    render();
  },
  { passive: false },
);

render();
