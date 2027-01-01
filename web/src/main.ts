import init from "./wasm/brickrail_wasm";
import { offered, shortcutOf } from "./actions";
import { animated, draw, Viewport } from "./canvas";
import { BrowserHost, type Host } from "./host";
import { Interaction, type Pointer } from "./interaction";
import { mountDaemonUnreachable, mountPanels } from "./panels";
import { Session } from "./session";
import { SocketHost } from "./socket-host";
import { startPerf, type Timed } from "./perf";
import { onThemeChange, showThemeKnobs } from "./theme";
import type { Point } from "./types";

/**
 * The host of this page: the daemon named by `?daemon=host:port`, else the
 * one that served the page, else the browser itself. A daemon that was
 * named and is not reached has nothing stand in for it: the page says so
 * and this never answers.
 */
async function findHost(): Promise<Host> {
  const named = new URLSearchParams(location.search).get("daemon");
  if (named !== null) {
    const daemon = await SocketHost.open(named);
    if (daemon !== null) return daemon;
    mountDaemonUnreachable(document.getElementById("panels")!, named);
    return new Promise(() => {});
  }
  const served = location.protocol.startsWith("http") ? location.host : null;
  return (served && (await SocketHost.open(served))) || new BrowserHost();
}

await init();
const session = await Session.connect(await findHost());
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
    frame(now);
  });
}
/** Draws the frame of a time and tells the panels what changed. */
function frame(now: number) {
  const control = session.controlView();
  const shown = ui.shown();
  const moves = !stillOnly.matches && animated(control);
  timed("draw", () =>
    draw(
      canvas,
      viewport,
      ui.view(),
      shown.highlights,
      shown.removed,
      shown.overlay,
      shown.handles,
      // The canvas shows the one layer.
      (low, high) => ui.slotHandles(low, high, 0, timed),
      control,
      session.placed(),
      moves ? now : null,
    ),
  );
  // What moves with time is drawn again each frame, for as long as it does.
  if (moves) render();
  const panelsNow = JSON.stringify([
    session.version,
    session.name,
    session.hasUnsavedChanges,
    shown.selection,
    shown.request,
    shown.refusal,
    shown.hint,
    session.layoutIsVirtualOnly,
    session.canUndo,
    session.canRedo,
    session.rejection,
  ]);
  if (panelsNow !== panelsShow) {
    panelsShow = panelsNow;
    panelsChanged();
  }
}
session.onChange = ui.onChange = render;
onThemeChange(render);
if (new URLSearchParams(location.search).has("theme")) showThemeKnobs();
// The canvas also changes size where a side panel opens or shuts. It is
// drawn again at once, before the browser paints: a frame later, the old
// picture would show for one frame stretched to the new size.
new ResizeObserver(() => frame(performance.now())).observe(canvas);

// How far off a handle a press still reaches it, on the screen: a finger
// covers more than a mouse pointer points at.
const REACH = { mouse: 4, touch: 14 };
const pointer = (event: PointerEvent | WheelEvent, at: Point): Pointer => {
  const touch = "pointerType" in event && event.pointerType === "touch";
  return {
    point: viewport.toLayout(at),
    tolerance: (touch ? REACH.touch : REACH.mouse) / viewport.scale,
    // The canvas shows the one layer.
    layer: 0,
  };
};

// Keys run the actions that name them as their shortcut, where they are
// offered. Escape takes back the nearest thing: a press on the layout, else
// what the interaction has nearest. W, A, S and D move the view for as long as they are held, at a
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
    // A press on the layout is the nearest thing, and all that is taken
    // back; what the pointer does until it is let go is nothing.
    if (gesture?.kind === "act") cancelPress();
    else ui.input("Back");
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
  const offer = offered(ui).find(
    (offer) => offer.shortcut === shortcut && offer.reason === null,
  );
  if (!offer || ui.shown().request !== null) return;
  event.preventDefault();
  ui.run(offer.action);
});

const screenPoint = (event: PointerEvent | WheelEvent): Point => [
  event.offsetX,
  event.offsetY,
];

// A press on the layout is told apart here, and the interaction is handed
// what it is: a tap if the pointer is let go where it went down, and a drag
// from where it went down once it has moved off there.
let press: { down: Pointer; dragging: boolean } | null = null;
function pressMoved(now: Pointer) {
  if (!press) return;
  if (!press.dragging) {
    const [dx, dy] = [now.point[0] - press.down.point[0], now.point[1] - press.down.point[1]];
    if (Math.hypot(dx, dy) <= now.tolerance) return;
    press.dragging = true;
    ui.input({ DragBegin: press.down });
  }
  ui.input({ DragMove: now });
}
function pressLifted() {
  if (!press) return;
  const { down, dragging } = press;
  press = null;
  ui.input(dragging ? "DragEnd" : { Tap: down });
}
function cancelPress() {
  if (press?.dragging) ui.input("Cancel");
  press = null;
  render();
}

// The primary button, a finger or a pen acts on the layout. The middle
// button pans, also in the middle of a gesture on the layout, which goes on
// where it was once the button is let go: the layout stays put under the
// pointer while it pans.
const PRIMARY = 1;
const MIDDLE = 4;
let gesture: { kind: "act" | "pan" | "pinch"; last: Point } | null = null;
// Two fingers move the view: the layout stays under both, so spreading them
// zooms and moving them together pans. The second finger takes back what
// the first had begun on the layout, and once two have been down the layout
// gets nothing until all are lifted.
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
      cancelPress();
      ui.input({ Hover: null });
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
  const acts = event.button === 0;
  gesture = { kind: acts ? "act" : "pan", last: screenPoint(event) };
  if (acts) press = { down: pointer(event, gesture.last), dragging: false };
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
    timed("input", () => ui.input({ Hover: pointer(event, point) }));
    return;
  }
  if (gesture.kind === "act" && !(event.buttons & PRIMARY)) {
    // The primary button was let go while the middle one is still held: no
    // pointerup comes yet, so the gesture on the layout ends here and
    // panning goes on.
    timed("input", pressLifted);
    gesture.kind = "pan";
  }
  if (gesture.kind === "act" && !(event.buttons & MIDDLE)) {
    timed("input", () => pressMoved(pointer(event, point)));
  } else {
    viewport.pan(point[0] - gesture.last[0], point[1] - gesture.last[1]);
  }
  gesture.last = point;
  render();
});
canvas.addEventListener("pointerup", (event) => {
  if (touchLifted(event)) return;
  if (gesture?.kind === "act") timed("input", pressLifted);
  gesture = null;
  render();
});
canvas.addEventListener("pointerleave", () => ui.input({ Hover: null }));
canvas.addEventListener("pointercancel", (event) => {
  if (touchLifted(event)) return;
  if (gesture?.kind === "act") cancelPress();
  gesture = null;
  render();
});
// A mouse wheel zooms. A touchpad pans with two fingers and zooms with a
// pinch, which the browser reports as a wheel with the control key held.
// Both arrive as wheel events and nothing says which device sent one, so it
// is told from the numbers: a mouse wheel turns in notches, of 120 or more in
// the legacy `wheelDeltaY`, and only vertically. A notch is 120 in a browser
// and 180 in the desktop app's webview on Linux, so half notches count. A
// touchpad's movement now and then looks like a notch, so once a run of
// events is a touchpad's it stays one until the events pause.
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
        : Math.abs(legacy) >= 120 && legacy % 60 === 0));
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
    if (gesture?.kind === "act") {
      timed("input", () => pressMoved(pointer(event, point)));
    } else if (!gesture) {
      timed("input", () => ui.input({ Hover: pointer(event, point) }));
    }
    render();
  },
  { passive: false },
);

render();
