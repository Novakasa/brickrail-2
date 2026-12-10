import type { Highlight, Overlay, Role } from "./interaction";
import { signal, tone, trainTone } from "./theme";
import type {
  ConnectionShape,
  ControlView,
  ElementShape,
  LayoutView,
  Point,
  Rail,
  Shape,
  TrackConnectionID,
  TrainControl,
} from "./types";

/**
 * Where the layout sits on the screen. Layout coordinates have north as +y;
 * the screen has y downward.
 */
export class Viewport {
  /** Screen pixels per cell. */
  scale = 48;
  /** The screen position of the layout's origin. */
  origin: Point = [200, 300];

  toLayout([x, y]: Point): Point {
    return [
      (x - this.origin[0]) / this.scale,
      -(y - this.origin[1]) / this.scale,
    ];
  }

  pan(dx: number, dy: number) {
    this.origin = [this.origin[0] + dx, this.origin[1] + dy];
  }

  /** Zooms by `factor`, keeping the layout point under `at` where it is. */
  zoom(factor: number, at: Point) {
    const next = Math.min(200, Math.max(8, this.scale * factor));
    const k = next / this.scale;
    this.origin = [
      at[0] - (at[0] - this.origin[0]) * k,
      at[1] - (at[1] - this.origin[1]) * k,
    ];
    this.scale = next;
  }
}

/**
 * The most pixels the canvas is given. Above some size the browser stalls
 * for hundreds of milliseconds presenting a frame, so a large window is drawn
 * at less than the screen's resolution and scaled up. `?megapixels=`
 * overrides it.
 */
const MAX_PIXELS =
  1e6 * Number(new URLSearchParams(location.search).get("megapixels") ?? 3);

/** The radius a marker is drawn with. */
const MARKER_SHOWN = 0.07;

/** A marker's colour on the canvas; `None` is the wildcard. */
const MARKER_COLORS: Record<string, string> = {
  Red: "#d64533",
  Yellow: "#e8c12f",
  Green: "#3f9b4b",
  Blue: "#2f6fd0",
  Cyan: "#37b8c8",
  White: "#ffffff",
  Black: "#111111",
};

/** A shape's parts as a path, each band along its line and each disc whole. */
function trace(ctx: CanvasRenderingContext2D, shape: Shape, grow: number) {
  for (const part of shape.parts) {
    if ("Disc" in part) {
      const { centre, radius } = part.Disc;
      ctx.beginPath();
      ctx.arc(centre[0], centre[1], radius + grow, 0, 2 * Math.PI);
      ctx.fill();
      continue;
    }
    const { line, half_width } = part.Band;
    ctx.lineWidth = 2 * (half_width + grow);
    ctx.beginPath();
    ctx.moveTo(...line[0]);
    // A line of one point is a dot: a round cap needs somewhere to go.
    for (const point of line.length > 1 ? line.slice(1) : line) {
      ctx.lineTo(...point);
    }
    ctx.stroke();
  }
}

/** How far beyond its shape the rim that marks an element reaches. */
const RIM = 0.04;
/** The same for a block, whose band is long: a thinner rim marks it as well. */
const BLOCK_RIM = 0.02;

/**
 * The ring that marks what is hovered or selected: a line around the
 * element's shape with a gap between the two, so that it shows around a
 * shape of any tone. How wide the gap is, and the line for each look; an
 * element selected and hovered at once has the widest. The same for
 * everything on the canvas, in three sizes: a block's, whose band is long,
 * a train's capsule, which has a panel to fit in, and any other element's.
 */
type Ring = { gap: number; hovered: number; selected: number; both: number };
const RING: Ring = { gap: 0.015, hovered: 0.018, selected: 0.03, both: 0.04 };
const BLOCK_RING: Ring = { gap: 0.012, hovered: 0.015, selected: 0.025, both: 0.035 };
const CAPSULE_RING: Ring = { gap: 0.01, hovered: 0.015, selected: 0.025, both: 0.032 };
/**
 * How far the rim of a candidate reaches: as wide as the line of a selection
 * ring, which is enough for a rim that is painted over everything, and the same for
 * every kind of element. A press on the rim chooses the
 * candidate as one on its shape does, whatever the pointer's own reach.
 */
export const CANDIDATE_RIM = RING.selected;

/** How wide a train's home ring is, and how wide while the train is marked. */
const HOME_WIDTH = 0.02;
const HOME_WIDTH_MARKED = 0.032;

/**
 * A train's home: a ring in the train's colour in the panel of its home
 * block, as large as the train's shape, the largest of the marks at a place
 * in a panel. The end of the panel it is at is the end of the block the
 * train's sensor stops at. The panel shows inside it, over any rim.
 */
function drawHomeTrain(
  ctx: CanvasRenderingContext2D,
  id: number,
  shape: Shape,
  marked: boolean,
) {
  const [part] = shape.parts;
  if (!part || !("Disc" in part)) return;
  const { centre, radius } = part.Disc;
  const width = marked ? HOME_WIDTH_MARKED : HOME_WIDTH;
  ctx.fillStyle = tone("panel");
  ctx.strokeStyle = trainTone(id);
  ctx.lineWidth = width;
  ctx.beginPath();
  ctx.arc(centre[0], centre[1], radius - width / 2, 0, 2 * Math.PI);
  ctx.fill();
  ctx.stroke();
}

/** Which ring the roles an element carries give it, if any. */
function ringLook(carried: Set<Role>): "hovered" | "selected" | "both" | null {
  const [hovered, selected] = [carried.has("hovered"), carried.has("selected")];
  return hovered && selected ? "both" : selected ? "selected" : hovered ? "hovered" : null;
}

/**
 * Marks the elements that carry a role, around their shape: what is hovered
 * or selected with a ring, what an edit adds with a rim in its colour. Each is
 * the shape grown a little, painted before the element itself,
 * which then covers all of it but the rim. Neighbouring elements cover one
 * another's rims where they meet, so one line runs around them all. An
 * element with no drawing of its own, a switch or an open end, shows as its
 * whole shape. Blocks lie under everything else and are rimmed before the
 * rest: `blocks` says which of the two to do. While control runs a train
 * is marked on its capsule and by its wider home ring: `trains` says
 * whether trains get a ring here besides.
 */
function drawRims(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  highlights: Highlight[],
  blocks: boolean,
  trains: boolean,
) {
  const roles = new Map<string, Set<Role>>();
  for (const { element, role } of highlights) {
    if ("Block" in element !== blocks) continue;
    if ("Train" in element && !trains) continue;
    const key = JSON.stringify(element);
    roles.set(key, (roles.get(key) ?? new Set()).add(role));
  }
  if (roles.size === 0) return;
  const ring = blocks ? BLOCK_RING : RING;
  const marked = view.elements.flatMap(({ element, shape }) => {
    const carried = roles.get(JSON.stringify(element));
    return carried ? [{ shape, carried, look: ringLook(carried) }] : [];
  });
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = ctx.fillStyle = signal("added");
  for (const { shape, carried } of marked) {
    if (carried.has("added")) trace(ctx, shape, blocks ? BLOCK_RIM : RIM);
  }
  // The lines, the hovered below the selected, and then the gaps of both,
  // which take the lines' inner part away.
  for (const painted of ["hovered", "selected", "both"] as const) {
    ctx.strokeStyle = ctx.fillStyle = tone(painted === "hovered" ? "hover" : "strong");
    for (const { shape, look } of marked) {
      if (look === painted) trace(ctx, shape, ring.gap + ring[painted]);
    }
  }
  ctx.strokeStyle = ctx.fillStyle = tone("ground");
  for (const { shape, look } of marked) {
    if (look) trace(ctx, shape, ring.gap);
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** Where the candidates' rims are painted before they go over the canvas. */
const scratch = document.createElement("canvas");

/**
 * Marks the candidates, over everything else: each with a rim around its
 * shape that leaves the shape itself clear, so that what is to be chosen
 * shows through it. The rims are painted apart, each shape grown and then
 * cut out of it, and laid over the canvas as one.
 */
function drawCandidates(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  highlights: Highlight[],
  color: string,
) {
  const candidates = new Set(
    highlights
      .filter(({ role }) => role === "candidate")
      .map(({ element }) => JSON.stringify(element)),
  );
  if (candidates.size === 0) return;
  const shapes = view.elements.filter(({ element }) =>
    candidates.has(JSON.stringify(element)),
  );
  const { width, height } = ctx.canvas;
  if (scratch.width !== width || scratch.height !== height) {
    scratch.width = width;
    scratch.height = height;
  }
  const over = scratch.getContext("2d")!;
  over.setTransform(1, 0, 0, 1, 0, 0);
  over.clearRect(0, 0, width, height);
  over.setTransform(ctx.getTransform());
  over.lineCap = over.lineJoin = "round";
  over.strokeStyle = over.fillStyle = color;
  for (const { shape } of shapes) {
    // Each in turn, in element order from the bottom, so that a block cut
    // out takes nothing of the rim of a marker that lies on it.
    over.globalCompositeOperation = "source-over";
    trace(over, shape, CANDIDATE_RIM);
    over.globalCompositeOperation = "destination-out";
    trace(over, shape, 0);
  }
  over.globalCompositeOperation = "source-over";
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.drawImage(scratch, 0, 0);
  ctx.restore();
}

/**
 * The shapes of the connections by their ids, in two lots: those a train
 * can pass, and the branches of switches that are not set to them.
 */
type Shapes = Record<"set" | "unset", Map<string, ConnectionShape>>;
const shapesOf = new WeakMap<LayoutView, Shapes>();
function connectionShapes(view: LayoutView): Shapes {
  let shapes = shapesOf.get(view);
  if (!shapes) {
    shapes = { set: new Map(), unset: new Map() };
    for (const { id, shape, set } of view.connections) {
      if (shape) shapes[set ? "set" : "unset"].set(JSON.stringify(id), shape);
    }
    shapesOf.set(view, shapes);
  }
  return shapes;
}

/**
 * Strokes the rail of those of `connections` that are of one lot, in the
 * context's current style: the ones a train can pass, or the branches of
 * switches not set to them.
 */
function strokeConnections(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  connections: TrackConnectionID[],
  lot: "set" | "unset",
) {
  const shapes = connectionShapes(view)[lot];
  ctx.beginPath();
  for (const id of connections) {
    const shape = shapes.get(JSON.stringify(id));
    if (!shape) continue;
    ctx.moveTo(...shape.from);
    if (shape.radius > 0) ctx.arcTo(...shape.corner, ...shape.to, shape.radius);
    ctx.lineTo(...shape.to);
  }
  ctx.stroke();
}

/** Strokes lines along the rail in the context's current style. */
function strokeRails(ctx: CanvasRenderingContext2D, rails: Rail[]) {
  ctx.beginPath();
  for (const [first, ...rest] of rails) {
    ctx.moveTo(...first);
    for (const point of rest) ctx.lineTo(...point);
  }
  ctx.stroke();
}

/** How a train is marked while control runs. */
type TrainLook = "plain" | "hovered" | "selected";

/** The look of each train that is hovered or selected, by its id. */
function trainLooks(highlights: Highlight[]): Map<number, TrainLook> {
  const looks = new Map<number, TrainLook>();
  for (const { element, role } of highlights) {
    if (!("Train" in element)) continue;
    if (role === "selected") looks.set(element.Train, "selected");
    else if (role === "hovered" && !looks.has(element.Train)) {
      looks.set(element.Train, "hovered");
    }
  }
  return looks;
}

/** How wide the inner part of the rail is. */
const INNER_WIDTH = 0.1;
/**
 * How much wider than the rail's inner part a train's is, by its look. Even
 * the widest stays well inside the outer part.
 */
const INNER_GROW: Record<TrainLook, number> = {
  plain: 0,
  hovered: 0.025,
  selected: 0.05,
};
/** How wide a block's band is under the rail. */
const BLOCK_WIDTH = 0.4;

/** The outer part of the rail is this wide. */
const OUTER_WIDTH = 0.24;

/**
 * What control state says of each train, as the inner part of the rail in
 * the train's colour. Two kinds, one stronger than the other: every track
 * that is locked for the train, pale, and over that the stretch the train is
 * in, in full colour. For a train that stands that is the whole section of
 * its block; for one that drives it is up to the marker it is driving
 * toward, from the marker before that one. A hovered train's inner parts are wider and a
 * selected train's wider still. Marked trains are painted last, over the
 * others.
 *
 * On a branch its switch is not set to the colour is cut as the inner
 * part of such a branch is, by the outer part of the branch the switch is
 * set to: it shows along the branch and on into the switch, and does not
 * run through unbroken. Each kind is drawn whole before the next, so that
 * nothing of one is drawn over the other only in part, which would leave a
 * seam.
 */
function drawHeld(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  control: ControlView,
  looks: Map<number, TrainLook>,
) {
  const order: TrainLook[] = ["plain", "hovered", "selected"];
  const trains = control.trains
    .map((train) => ({ train, look: looks.get(train.id) ?? "plain" }))
    .sort((a, b) => order.indexOf(a.look) - order.indexOf(b.look));
  const cuts = switchCuts(view);
  ctx.lineCap = ctx.lineJoin = "round";
  for (const kind of ["held", "stretch"] as const) {
    for (const lot of ["set", "unset"] as const) {
      ctx.save();
      if (lot === "unset" && cuts) ctx.clip(cuts, "evenodd");
      for (const { train, look } of trains) {
        ctx.lineWidth = INNER_WIDTH + INNER_GROW[look];
        ctx.strokeStyle = trainTone(train.id, kind);
        strokeConnections(ctx, view, train[kind], lot);
      }
      ctx.restore();
    }
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** The middle of a connection's rail as a line of points, its bend in short steps. */
function centreline({ from, corner, to, radius }: ConnectionShape): Point[] {
  const toward = (a: Point, b: Point): Point => {
    const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    return [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
  };
  const [d1, d2] = [toward(corner, from), toward(corner, to)];
  // Half the angle between the two legs of the corner.
  const half = Math.acos(Math.max(-1, Math.min(1, d1[0] * d2[0] + d1[1] * d2[1]))) / 2;
  if (radius <= 0 || half < 1e-3 || half > Math.PI / 2 - 1e-3) return [from, to];
  // Where the bend leaves the first leg, and the middle of its circle.
  const reach = radius / Math.tan(half);
  const starts: Point = [corner[0] + d1[0] * reach, corner[1] + d1[1] * reach];
  const ends: Point = [corner[0] + d2[0] * reach, corner[1] + d2[1] * reach];
  const between = toward([0, 0], [d1[0] + d2[0], d1[1] + d2[1]]);
  const away = radius / Math.sin(half);
  const middle: Point = [corner[0] + between[0] * away, corner[1] + between[1] * away];
  const first = Math.atan2(starts[1] - middle[1], starts[0] - middle[0]);
  let turn = Math.atan2(ends[1] - middle[1], ends[0] - middle[0]) - first;
  if (turn > Math.PI) turn -= 2 * Math.PI;
  if (turn < -Math.PI) turn += 2 * Math.PI;
  const steps = 8;
  const bend = Array.from({ length: steps + 1 }, (_, i): Point => {
    const angle = first + (turn * i) / steps;
    return [middle[0] + radius * Math.cos(angle), middle[1] + radius * Math.sin(angle)];
  });
  return [from, ...bend, to];
}

/** The area a connection's rail covers at a width, as an outline to clip to. */
function band(shape: ConnectionShape, width: number): Path2D {
  const line = centreline(shape).filter(
    (point, i, all) => i === 0 || Math.hypot(point[0] - all[i - 1][0], point[1] - all[i - 1][1]) > 1e-6,
  );
  const side = (sign: number) =>
    line.map(([x, y], i): Point => {
      const [before, after] = [line[Math.max(i - 1, 0)], line[Math.min(i + 1, line.length - 1)]];
      const length = Math.hypot(after[0] - before[0], after[1] - before[1]) || 1;
      const [ax, ay] = [(after[0] - before[0]) / length, (after[1] - before[1]) / length];
      return [x - ay * sign * (width / 2), y + ax * sign * (width / 2)];
    });
  const outline = new Path2D();
  [...side(1), ...side(-1).reverse()].forEach(([x, y], i) =>
    i === 0 ? outline.moveTo(x, y) : outline.lineTo(x, y),
  );
  outline.closePath();
  return outline;
}

/**
 * Where the inner part of a branch its switch is not set to may show: all
 * but the outer part alone of each branch a switch is set to beside one it
 * is not set to, which is the area of its rail at the outer part's width
 * less that at the inner part's. One outline to clip to by the even-odd
 * rule, or none where every switch branch is set.
 *
 * Two branches of a switch leave the same track through the same slot: a
 * connection that a train can pass and that shares both with one it cannot
 * is such a branch.
 */
const cutsOf = new WeakMap<LayoutView, Path2D | null>();
function switchCuts(view: LayoutView): Path2D | null {
  let cuts = cutsOf.get(view);
  if (cuts !== undefined) return cuts;
  const ends = ({ from, corner, to }: ConnectionShape) => [`${corner}|${from}`, `${corner}|${to}`];
  const unset = new Set(
    view.connections.flatMap(({ shape, set }) => (shape && !set ? ends(shape) : [])),
  );
  cuts = null;
  for (const { shape, set } of view.connections) {
    if (!shape || !set || !ends(shape).some((end) => unset.has(end))) continue;
    if (!cuts) {
      cuts = new Path2D();
      cuts.rect(-1e5, -1e5, 2e5, 2e5);
    }
    cuts.addPath(band(shape, OUTER_WIDTH));
    cuts.addPath(band(shape, INNER_WIDTH));
  }
  cutsOf.set(view, cuts);
  return cuts;
}

/**
 * How wide a block's panel is: twice the half width the core gives it.
 */
const PANEL_WIDTH = 0.26;
/** The radius of the ring of the trains heading for a block, and its width. */
const GOAL_RADIUS = 0.06;
const GOAL_WIDTH = 0.02;
/** About how many dashes the ring has. */
const GOAL_DASHES = 6;
/** How much of each dash's share of the ring is gap. */
const GOAL_GAP = 0.36;

/**
 * Each block's panel: a pill on the edge of the block, where the trains
 * that have to do with the block show.
 */
function drawPanels(ctx: CanvasRenderingContext2D, view: LayoutView) {
  const panels = view.blocks.flatMap(({ panel }) => (panel ? [panel] : []));
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = tone("band");
  ctx.lineWidth = PANEL_WIDTH;
  strokeRails(ctx, panels);
  ctx.strokeStyle = tone("panel");
  ctx.lineWidth = PANEL_WIDTH - 0.04;
  strokeRails(ctx, panels);
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/**
 * Where each train's plan leads, in the panels: a dashed ring in the panel
 * of every block of its destination, at the end the train's sensor is to
 * stop at, or at both where either end will do. Trains heading for the same place share the one ring, its dashes
 * theirs in turn, in the order of their ids. The ring has about
 * `GOAL_DASHES` dashes however many trains share it, and one for each train
 * at the least.
 */
function drawPanelMarks(ctx: CanvasRenderingContext2D, control: ControlView) {
  const rings = new Map<string, { at: Point; trains: number[] }>();
  for (const train of control.trains) {
    for (const at of train.goals) {
      const key = `${at[0]},${at[1]}`;
      const ring = rings.get(key) ?? { at, trains: [] };
      ring.trains.push(train.id);
      rings.set(key, ring);
    }
  }
  ctx.lineWidth = GOAL_WIDTH;
  for (const { at, trains } of rings.values()) {
    const each = Math.max(1, Math.round(GOAL_DASHES / trains.length));
    const share = (2 * Math.PI * GOAL_RADIUS) / (each * trains.length);
    const dash = share * (1 - GOAL_GAP);
    trains.forEach((id, turn) => {
      ctx.strokeStyle = trainTone(id);
      ctx.setLineDash([dash, share * trains.length - dash]);
      ctx.lineDashOffset = -turn * share;
      ctx.beginPath();
      ctx.arc(at[0], at[1], GOAL_RADIUS, 0, 2 * Math.PI);
      ctx.stroke();
    });
  }
  ctx.setLineDash([]);
  ctx.lineDashOffset = 0;
}

/** About how far apart the arrows of a route are, along the rail. */
const ARROW_SPACING = 0.5;
/** How long an arrow is, from its base to its tip. */
const ARROW_LENGTH = 0.05;
/** How far to either side of the rail's middle an arrow's base reaches. */
const ARROW_HALF_WIDTH = 0.034;
/** How far ahead of its place an arrow's base lies: half the gap between two arrows of a place. */
const ARROW_SET_OFF = 0.012;
/** How far along its route from the marker a train awaits its arrows fade out over. */
const ARROW_FADE_OVER = 6;
/** How strong the faded arrows are: those far ahead, and those behind the train. */
const ARROW_FAINTEST = 0.25;
/** How many strengths the arrows of a route come in. */
const ARROW_STRENGTHS = 16;
/** How strong the arrows of the stretch a train is in are between pulses. */
const ARROW_RESTING = 0.3;
/** How many arrows apart the pulses along that stretch are. */
const PULSE_EVERY = 3;
/** How many arrows to either side of its middle a pulse reaches: at 1, an arrow dims as the next lights. */
const PULSE_REACH = 1;
/** How many arrows on a pulse moves a second, for a train at each speed. */
const PULSE_SPEED = { Slow: 3.5, Cruise: 6, Fast: 9 };

/**
 * Whether anything drawn of this control state moves with time: a train
 * drives at some speed, and pulses run along the stretch it is in.
 */
export function animated(control: ControlView | null): boolean {
  return (
    control?.trains.some(
      (train) => train.speed !== null && train.route_awaited > train.route_behind,
    ) ?? false
  );
}

/**
 * The way each driving train goes, as arrows in the colour of the rail's
 * outer part, pointing the way the train travels: all of its committed
 * legs from the last marker it passed, and the track behind that which it
 * still holds. They are small enough to lie wholly in the inner part of the
 * rail. From that marker to the one the train awaits pulses run along
 * them the way the train travels, the faster the faster it drives, each
 * arrow lighting to full strength as one comes and dimming as it goes;
 * `now`, in milliseconds, says where the pulses are, and with none they
 * stand still at full strength. On from the awaited marker the arrows fade
 * with the way along the route; those behind the marker the train passed
 * are as faint as the farthest.
 *
 * An arrow is a filled triangle, its base across the rail just ahead of its
 * place and its tip further ahead. A connection has the same places for
 * arrows whichever way it is travelled, spread evenly along it. Where a
 * route passes a connection both ways, the two arrows of a place thus stand
 * back to back, a small gap between their bases.
 */
function drawRoutes(ctx: CanvasRenderingContext2D, control: ControlView, now: number | null) {
  ctx.fillStyle = tone("ink");
  for (const train of control.trains) {
    // The arrows of each strength, drawn together: the faintest first.
    const paths = Array.from({ length: ARROW_STRENGTHS }, () => new Path2D());
    // How far along the route from the awaited marker the line begins.
    let ahead = 0;
    // How many arrows of the stretch, from the passed marker on, came before.
    let within = 0;
    const speed = train.speed && PULSE_SPEED[train.speed];
    // How many arrows on the pulses have moved.
    const moved = now !== null && speed ? (now / 1000) * speed : null;
    // How lit the next arrow of the stretch is by a pulse, from not at all to wholly.
    const lit = () => {
      if (moved === null) return 1;
      const past = mod(within++ - moved, PULSE_EVERY);
      const near = Math.max(0, 1 - Math.min(past, PULSE_EVERY - past) / PULSE_REACH);
      return near * near * (3 - 2 * near);
    };
    train.route.forEach((line, at) => {
      const lengths = line
        .slice(1)
        .map((to, i) => Math.hypot(to[0] - line[i][0], to[1] - line[i][1]));
      const whole = lengths.reduce((sum, length) => sum + length, 0);
      const count = Math.max(1, Math.round(whole / ARROW_SPACING));
      // How far along the line the next arrow's base lies.
      const place = (n: number) => ((n + 0.5) * whole) / count;
      let n = 0;
      let before = 0;
      for (let i = 1; i < line.length && n < count; i++) {
        const [from, length] = [line[i - 1], lengths[i - 1]];
        if (length === 0) continue;
        const [ax, ay] = [(line[i][0] - from[0]) / length, (line[i][1] - from[1]) / length];
        for (; n < count && place(n) <= before + length; n++) {
          // The middle of the base, its two ends and the tip.
          const along = place(n) - before + ARROW_SET_OFF;
          const near =
            at < train.route_behind
              ? 0
              : at < train.route_awaited
                ? ARROW_RESTING + (1 - ARROW_RESTING) * lit()
                : Math.max(0, 1 - (ahead + place(n)) / ARROW_FADE_OVER);
          const path = paths[Math.round(near * (ARROW_STRENGTHS - 1))];
          const [bx, by] = [from[0] + ax * along, from[1] + ay * along];
          const [wx, wy] = [-ay * ARROW_HALF_WIDTH, ax * ARROW_HALF_WIDTH];
          path.moveTo(bx + wx, by + wy);
          path.lineTo(bx + ax * ARROW_LENGTH, by + ay * ARROW_LENGTH);
          path.lineTo(bx - wx, by - wy);
          path.closePath();
        }
        before += length;
      }
      if (at >= train.route_awaited) ahead += whole;
    });
    paths.forEach((path, strength) => {
      ctx.globalAlpha =
        ARROW_FAINTEST + ((1 - ARROW_FAINTEST) * strength) / (ARROW_STRENGTHS - 1);
      ctx.fill(path);
    });
  }
  ctx.globalAlpha = 1;
}

/** `value` modulo `by`, never negative. */
function mod(value: number, by: number): number {
  return ((value % by) + by) % by;
}

/** How far behind the sensor the first mark on a train's capsule is. */
const MARKS_FROM = 0.12;
/** How far apart the marks on a train's capsule are. */
const MARK_SPACING = 0.07;
/** How many chevrons a train has at each speed. */
const SPEED_MARKS = { Slow: 1, Cruise: 2, Fast: 3 };

/** The point `length` along a line from its start, and the line's direction there. */
function pointAlong(line: Point[], length: number): [at: Point, toward: Point] {
  let left = length;
  for (let i = 1; i < line.length; i++) {
    const [from, to] = [line[i - 1], line[i]];
    const step = Math.hypot(to[0] - from[0], to[1] - from[1]);
    if (step === 0) continue;
    const toward: Point = [(to[0] - from[0]) / step, (to[1] - from[1]) / step];
    if (left <= step || i === line.length - 1) {
      return [[from[0] + toward[0] * left, from[1] + toward[1] * left], toward];
    }
    left -= step;
  }
  return [line[0], [1, 0]];
}

/** How wide a train's capsule is in a block's panel. */
const SYMBOL_WIDTH = 0.18;

/**
 * A train's capsule: its body along a line in the train's colour, from the
 * sensor toward the train's rear, and the sensor, a light dot in its front
 * end. With no `sensor` it is the body alone, which says no way round. A
 * hovered or selected train's has the ring around it, the panel's tone in
 * its gap.
 */
function drawCapsule(
  ctx: CanvasRenderingContext2D,
  id: number,
  body: Point[],
  look: TrainLook = "plain",
  sensor = true,
) {
  if (body.length < 2) return;
  ctx.lineCap = ctx.lineJoin = "round";
  const path = () => {
    ctx.beginPath();
    ctx.moveTo(body[0][0], body[0][1]);
    for (const [x, y] of body.slice(1)) ctx.lineTo(x, y);
    ctx.stroke();
  };
  if (look !== "plain") {
    const { gap } = CAPSULE_RING;
    ctx.strokeStyle = tone(look === "hovered" ? "hover" : "strong");
    ctx.lineWidth = SYMBOL_WIDTH + 2 * (gap + CAPSULE_RING[look]);
    path();
    ctx.strokeStyle = tone("panel");
    ctx.lineWidth = SYMBOL_WIDTH + 2 * gap;
    path();
  }
  ctx.strokeStyle = trainTone(id);
  ctx.lineWidth = SYMBOL_WIDTH;
  path();
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
  if (!sensor) return;
  ctx.lineWidth = 0.03;
  ctx.fillStyle = tone("ground");
  ctx.beginPath();
  ctx.arc(body[0][0], body[0][1], SYMBOL_WIDTH * 0.34, 0, 2 * Math.PI);
  ctx.fill();
  ctx.stroke();
}

/**
 * What a train is doing, marked on its capsule behind the sensor: chevrons
 * for the speed of one that drives, dots for one that waits. `body` is the
 * capsule's line.
 */
function drawCapsuleMarks(
  ctx: CanvasRenderingContext2D,
  train: TrainControl,
  body: Point[],
) {
  const waiting = !train.driving && train.destination !== null;
  const count = train.speed ? SPEED_MARKS[train.speed] : waiting ? 3 : 0;
  // A capsule runs rearward: that is the way a train travels backward, and
  // against the way it travels forward.
  const way = train.travels === "Backward" ? 1 : -1;
  const [long, wide] = [0.025, 0.04];
  ctx.strokeStyle = ctx.fillStyle = tone("ground");
  ctx.lineWidth = 0.028;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  for (let n = 0; n < count; n++) {
    const [[x, y], [rx, ry]] = pointAlong(body, MARKS_FROM + n * MARK_SPACING);
    if (train.speed) {
      const [ax, ay] = [rx * way, ry * way];
      ctx.moveTo(x - ax * long - ay * wide, y - ay * long + ax * wide);
      ctx.lineTo(x + ax * long, y + ay * long);
      ctx.lineTo(x - ax * long + ay * wide, y - ay * long - ax * wide);
    } else {
      ctx.moveTo(x + 0.022, y);
      ctx.arc(x, y, 0.022, 0, 2 * Math.PI);
    }
  }
  if (train.speed) ctx.stroke();
  else ctx.fill();
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/**
 * Each train in the panel of the block it is in: its capsule in the middle
 * of the panel, its sensor toward the end of the block it stopped at, and on
 * it what the train is doing. It is the train to point at and to drag. A
 * hovered or selected train's has the ring of its look. In edit mode the
 * trains stand where control would begin with them.
 */
function drawSymbols(
  ctx: CanvasRenderingContext2D,
  trains: TrainControl[],
  looks: Map<number, TrainLook>,
) {
  for (const train of trains) {
    if (train.in_panel.length < 2) continue;
    const look = looks.get(train.id) ?? "plain";
    drawCapsule(ctx, train.id, train.in_panel, look);
    drawCapsuleMarks(ctx, train, train.in_panel);
  }
}


/**
 * Marks what the preview of an edit removes: each element's shape, grown as
 * a rim is, where it was. The layout drawn no longer has the element, so
 * all of the shape shows but what still lies over it. `blocks` says whether
 * to do the blocks or the rest, as for the rims.
 */
function drawRemoved(
  ctx: CanvasRenderingContext2D,
  removed: ElementShape[],
  blocks: boolean,
) {
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = ctx.fillStyle = signal("removed");
  for (const { element, shape } of removed) {
    if ("Block" in element === blocks) trace(ctx, shape, blocks ? BLOCK_RIM : RIM);
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

export function draw(
  canvas: HTMLCanvasElement,
  viewport: Viewport,
  view: LayoutView,
  highlights: Highlight[],
  removed: ElementShape[],
  overlay: Overlay,
  control: ControlView | null,
  placed: TrainControl[],
  now: number | null,
) {
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  const ratio = Math.min(
    window.devicePixelRatio || 1,
    Math.sqrt(MAX_PIXELS / (width * height)),
  );
  // Rounded: at a fractional pixel ratio the product is no whole number, and
  // setting a canvas size, even to the same value, reallocates and clears it.
  const pixelWidth = Math.round(width * ratio);
  const pixelHeight = Math.round(height * ratio);
  if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
    canvas.width = pixelWidth;
    canvas.height = pixelHeight;
  }
  // Opaque: the browser need not blend the canvas with the page behind it,
  // which is most of its per-frame cost on a large screen.
  const ctx = canvas.getContext("2d", { alpha: false })!;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.fillStyle = tone("ground");
  ctx.fillRect(0, 0, width, height);

  // From here on the context draws in layout coordinates.
  ctx.translate(viewport.origin[0], viewport.origin[1]);
  ctx.scale(viewport.scale, -viewport.scale);
  const pixel = 1 / viewport.scale;
  const [left, top] = viewport.toLayout([0, 0]);
  const [right, bottom] = viewport.toLayout([width, height]);

  // Cell borders: slots sit at the middle of each side. They are for laying
  // track by, and show in edit mode only.
  if (!control) {
    ctx.strokeStyle = tone("grid");
    ctx.lineWidth = pixel;
    ctx.beginPath();
    for (let x = Math.floor(left) + 0.5; x < right; x++) {
      ctx.moveTo(x, bottom);
      ctx.lineTo(x, top);
    }
    for (let y = Math.floor(bottom) + 0.5; y < top; y++) {
      ctx.moveTo(left, y);
      ctx.lineTo(right, y);
    }
    ctx.stroke();
  }

  drawRemoved(ctx, removed, true);
  drawRims(ctx, view, highlights, true, !control);

  // Blocks: a band under the rail of each section, from the centre of its
  // first track to the centre of its last.
  ctx.strokeStyle = tone("band");
  ctx.lineWidth = BLOCK_WIDTH;
  ctx.lineCap = "round";
  ctx.beginPath();
  for (const block of view.blocks) {
    for (const shape of block.rail) {
      ctx.moveTo(...shape.from);
      if (shape.radius > 0) {
        ctx.arcTo(...shape.corner, ...shape.to, shape.radius);
      }
      ctx.lineTo(...shape.to);
    }
  }
  ctx.stroke();
  ctx.lineCap = "butt";
  drawPanels(ctx, view);

  const looks = trainLooks(highlights);

  drawRemoved(ctx, removed, false);
  drawRims(ctx, view, highlights, false, !control);

  // The cells the active tool marks, as a wash.
  ctx.fillStyle = tone("strong", 0.12);
  for (const cell of overlay.cells ?? []) {
    ctx.fillRect(cell.x - 0.5, cell.y - 0.5, 1, 1);
  }

  // Connections are the rail: an outer part, and an inner part over it. All
  // outer parts go below all inner ones, so that where connections share a
  // track their inner parts run into one another with no outer edge between
  // them. A switch shows where it is set by its inner part: that of the
  // branch it is set to runs through, and that of any other is cut by the
  // outer part of that branch, which lies across it.
  const rail = new Path2D();
  const inner = new Path2D();
  const cutInner = new Path2D();
  for (const { shape, set } of view.connections) {
    if (!shape) continue;
    for (const path of [rail, set ? inner : cutInner]) {
      path.moveTo(...shape.from);
      if (shape.radius > 0) {
        path.arcTo(...shape.corner, ...shape.to, shape.radius);
      }
      path.lineTo(...shape.to);
    }
  }
  // A track end with no connection: a short piece of rail, cut off square
  // at a buffer stop, a bar across it.
  const stubs = new Path2D();
  const stops = new Path2D();
  for (const { from, to } of view.dead_ends) {
    const length = Math.hypot(to[0] - from[0], to[1] - from[1]);
    const along = [(to[0] - from[0]) / length, (to[1] - from[1]) / length];
    // Started a little before the centre, over the rail that ends there, so
    // that no seam shows between the two.
    stubs.moveTo(from[0] - along[0] * 0.05, from[1] - along[1] * 0.05);
    stubs.lineTo(...to);
    const across = [-along[1] * 0.17, along[0] * 0.17];
    stops.moveTo(to[0] + across[0], to[1] + across[1]);
    stops.lineTo(to[0] - across[0], to[1] - across[1]);
  }
  // A track end at a portal: the same piece of rail, with no stop.
  for (const [from, to] of view.portals.flatMap(({ rails }) => rails)) {
    const length = Math.hypot(to[0] - from[0], to[1] - from[1]);
    stubs.moveTo(
      from[0] - ((to[0] - from[0]) / length) * 0.05,
      from[1] - ((to[1] - from[1]) / length) * 0.05,
    );
    stubs.lineTo(...to);
  }
  const strokeRail = (connections: Path2D) => {
    ctx.lineCap = "round";
    ctx.stroke(connections);
    ctx.lineCap = "butt";
    ctx.stroke(stubs);
  };
  ctx.strokeStyle = tone("ink");
  ctx.lineWidth = OUTER_WIDTH;
  strokeRail(rail);
  ctx.strokeStyle = tone("inner");
  ctx.lineWidth = INNER_WIDTH;
  strokeRail(inner);
  const cuts = switchCuts(view);
  if (cuts) {
    ctx.save();
    ctx.clip(cuts, "evenodd");
    ctx.lineCap = "round";
    ctx.stroke(cutInner);
    ctx.restore();
  }
  // What each train holds takes the inner part's place, in its colour.
  if (control) drawHeld(ctx, view, control, looks);
  ctx.strokeStyle = tone("ink");
  ctx.lineWidth = 0.1;
  ctx.stroke(stops);

  if (control) drawRoutes(ctx, control, now);

  // Portals: at each of the two track ends a mouth the rail runs into, as
  // large as that part of the portal's shape.
  for (const { element, shape } of view.elements) {
    if (!("Portal" in element)) continue;
    for (const part of shape.parts) {
      if (!("Disc" in part)) continue;
      const { centre, radius } = part.Disc;
      ctx.fillStyle = tone("ink");
      ctx.beginPath();
      ctx.arc(centre[0], centre[1], radius, 0, 2 * Math.PI);
      ctx.fill();
      ctx.fillStyle = tone("ground");
      ctx.beginPath();
      ctx.arc(centre[0], centre[1], radius / 2, 0, 2 * Math.PI);
      ctx.fill();
    }
  }

  // Markers: a dot in the marker's colour, a little smaller than the
  // marker's shape, which is what is pointed at.
  ctx.strokeStyle = tone("ink");
  ctx.lineWidth = 0.03;
  for (const { element, shape } of view.elements) {
    const part = shape.parts[0];
    if (!("Marker" in element) || !part || !("Disc" in part)) continue;
    const { centre } = part.Disc;
    const marker = view.markers.find(({ track }) => track === element.Marker);
    ctx.beginPath();
    ctx.arc(centre[0], centre[1], MARKER_SHOWN, 0, 2 * Math.PI);
    ctx.fillStyle = MARKER_COLORS[marker?.color ?? "None"] ?? tone("ground");
    ctx.fill();
    ctx.stroke();
  }

  // A train's home ring, under the other marks in its panel. While control
  // runs a train has no rim: the ring of one that is hovered or selected is
  // wider.
  for (const { element, shape } of view.elements) {
    if (!("Train" in element)) continue;
    const marked = control !== null && looks.has(element.Train);
    drawHomeTrain(ctx, element.Train, shape, marked);
  }
  if (control) drawPanelMarks(ctx, control);
  drawSymbols(ctx, placed, looks);
  // What a dragged train may be dropped on is marked in the train's colour.
  drawCandidates(
    ctx,
    view,
    highlights,
    overlay.link ? trainTone(overlay.link.train) : signal("candidate"),
  );

  // A hovered portal: a curve linking its two parts, which lie apart. It
  // leaves each the way the rail runs into it.
  const hovered = new Set(
    highlights
      .filter(({ element, role }) => role === "hovered" && "Portal" in element)
      .map(({ element }) => JSON.stringify((element as { Portal: unknown }).Portal)),
  );
  if (hovered.size > 0) {
    ctx.strokeStyle = tone("hover");
    ctx.lineWidth = 2 * pixel;
    ctx.setLineDash([6 * pixel, 4 * pixel]);
    ctx.beginPath();
    for (const { id, rails } of view.portals) {
      if (!hovered.has(JSON.stringify(id))) continue;
      const [[a, out], [b, back]] = rails.map(([from, to]) => {
        const length = Math.hypot(to[0] - from[0], to[1] - from[1]) || 1;
        return [to, [(to[0] - from[0]) / length, (to[1] - from[1]) / length]];
      });
      const reach = Math.max(0.6, 0.45 * Math.hypot(b[0] - a[0], b[1] - a[1]));
      ctx.moveTo(a[0], a[1]);
      ctx.bezierCurveTo(
        a[0] + out[0] * reach,
        a[1] + out[1] * reach,
        b[0] + back[0] * reach,
        b[1] + back[1] * reach,
        b[0],
        b[1],
      );
    }
    ctx.stroke();
    ctx.setLineDash([]);
  }

  // The box of a box selection.
  if (overlay.box) {
    const [[x0, y0], [x1, y1]] = overlay.box;
    ctx.fillStyle = tone("strong", 0.08);
    ctx.strokeStyle = tone("hover");
    ctx.lineWidth = pixel;
    ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
    ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
  }

  // A train being dragged: a curve in the train's colour from where it sets
  // out to where the pointer has it, leaving the way the train's front
  // points. On a candidate it ends where the train would come to stand,
  // arriving the way its front would point there. While control runs the
  // train's symbol shows besides, in the panel of the block it is dragged
  // to: with its sensor on a marker, and without on a block, which leaves
  // open which way round the train arrives.
  if (overlay.link) {
    const { train, from, out, stands } = overlay.link;
    const { to } = overlay.link;
    const arrive = overlay.link.in;
    // How far the curve keeps to each way before it turns to the other end.
    const reach = Math.max(0.6, 0.45 * Math.hypot(to[0] - from[0], to[1] - from[1]));
    ctx.strokeStyle = ctx.fillStyle = trainTone(train);
    ctx.lineWidth = 2.5 * pixel;
    ctx.setLineDash([6 * pixel, 4 * pixel]);
    ctx.beginPath();
    ctx.moveTo(...from);
    ctx.bezierCurveTo(
      from[0] + (out?.[0] ?? 0) * reach,
      from[1] + (out?.[1] ?? 0) * reach,
      to[0] - (arrive?.[0] ?? 0) * reach,
      to[1] - (arrive?.[1] ?? 0) * reach,
      ...to,
    );
    ctx.stroke();
    ctx.setLineDash([]);
    if (stands) {
      drawCapsule(ctx, train, stands.line, "plain", stands.sensor);
    } else {
      ctx.beginPath();
      ctx.arc(to[0], to[1], 5 * pixel, 0, 2 * Math.PI);
      ctx.fill();
    }
  }

  // What the gesture in progress can do next: on each slot whose crossing
  // takes it on, a triangle pointing the way across. Each is a progress bar:
  // faint, and filled from its base as far as the pointer has come toward
  // crossing there.
  if (overlay.guides) {
    const size = 16 * pixel;
    for (const { at, toward, progress } of overlay.guides.exits) {
      // The base, its long side, lies on the cell side, centred on the
      // slot; the tip points across.
      const along = [toward[0] * size, toward[1] * size];
      const across = [-along[1], along[0]];
      // The triangle up to a share of its height: all of it for one.
      const upTo = (share: number) => {
        ctx.beginPath();
        ctx.moveTo(at[0] + across[0], at[1] + across[1]);
        ctx.lineTo(
          at[0] + along[0] * share + across[0] * (1 - share),
          at[1] + along[1] * share + across[1] * (1 - share),
        );
        ctx.lineTo(
          at[0] + along[0] * share - across[0] * (1 - share),
          at[1] + along[1] * share - across[1] * (1 - share),
        );
        ctx.lineTo(at[0] - across[0], at[1] - across[1]);
        ctx.closePath();
        ctx.fill();
      };
      ctx.fillStyle = tone("strong", 0.22);
      upTo(1);
      ctx.fillStyle = tone("strong");
      if (progress > 0) upTo(progress);
    }
  }
}
