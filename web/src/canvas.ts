import { candidateRim, slotRadius } from "./wasm/brickrail_wasm";
import {
  subjectOf,
  type Highlight,
  type Overlay,
  type HighlightRole,
  type SlotPlace,
} from "./interaction";
import { signal, tone, trainTone } from "./theme";
import type {
  ConnectionShape,
  ControlView,
  OrientedHandle,
  HandleShape,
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
    const next = Math.min(400,Math.max(8, this.scale * factor));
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

/** How far beyond its shape the rim that marks a handle reaches. */
const RIM = 0.04;
/** The same for a block, whose band is long: a thinner rim marks it as well. */
const BLOCK_RIM = 0.02;

/**
 * The ring that marks what is hovered or selected: a line around the
 * handle's shape with a gap between the two, so that it shows around a
 * shape of any tone. How wide the gap is, and the line for each look; an
 * handle selected and hovered at once has the widest. The same for
 * everything on the canvas, in three sizes: a block's, whose band is long,
 * a train's capsule, which has a panel to fit in, and any other handle's.
 */
type Ring = { gap: number; hovered: number; selected: number; both: number };
const RING: Ring = { gap: 0.015, hovered: 0.018, selected: 0.03, both: 0.04 };
const BLOCK_RING: Ring = { gap: 0.012, hovered: 0.015, selected: 0.025, both: 0.035 };
const CAPSULE_RING: Ring = { gap: 0.01, hovered: 0.015, selected: 0.025, both: 0.032 };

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

/** Which ring the roles a handle carries give it, if any. */
function ringLook(carried: Set<HighlightRole>): "hovered" | "selected" | "both" | null {
  const [hovered, selected] = [carried.has("hovered"), carried.has("selected")];
  return hovered && selected ? "both" : selected ? "selected" : hovered ? "hovered" : null;
}

/**
 * Marks what an edit adds, around its shape: a rim in the colour of that,
 * the shape grown a little, painted before the handle itself, which then
 * covers all of it but the rim. Blocks lie under everything else and are
 * rimmed before the rest: `blocks` says which of the two to do.
 */
function drawRims(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  highlights: Highlight[],
  blocks: boolean,
) {
  const added = new Set(
    highlights
      .filter(({ subject, role }) => role === "added" && "Block" in subject === blocks)
      .map(({ subject }) => JSON.stringify(subject)),
  );
  if (added.size === 0) return;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = ctx.fillStyle = signal("added");
  for (const { handle, shape } of view.handles) {
    if (added.has(JSON.stringify(subjectOf(handle)))) {
      trace(ctx, shape, blocks ? BLOCK_RIM : RIM);
    }
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** Where the candidates' rims are painted before they go over the canvas. */
const scratch = document.createElement("canvas");

/** The scratch canvas, cleared, drawing as `ctx` does. */
function scratchLike(ctx: CanvasRenderingContext2D): CanvasRenderingContext2D {
  const { width, height } = ctx.canvas;
  if (scratch.width !== width || scratch.height !== height) {
    scratch.width = width;
    scratch.height = height;
  }
  const over = scratch.getContext("2d")!;
  over.setTransform(1, 0, 0, 1, 0, 0);
  over.clearRect(0, 0, width, height);
  over.setTransform(ctx.getTransform());
  over.globalCompositeOperation = "source-over";
  over.lineCap = over.lineJoin = "round";
  return over;
}

/** Lays what is on the scratch canvas over the canvas. */
function layScratch(ctx: CanvasRenderingContext2D) {
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.drawImage(scratch, 0, 0);
  ctx.restore();
}

/**
 * The rings of what is hovered or selected, over everything else: a line
 * around each handle's shape with a gap between the two, which leaves the
 * shape and the gap clear. Neighbouring handles take one another's lines
 * away where they meet, so one line runs around them all. The blocks'
 * rings are laid first and apart, so that a block takes nothing of the ring
 * of what lies on it. While control runs a train is marked on its capsule
 * and by its wider home ring: `trains` says whether trains get a ring here
 * besides.
 */
function drawRings(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  raised: OrientedHandle[],
  highlights: Highlight[],
  trains: boolean,
) {
  const roles = new Map<string, Set<HighlightRole>>();
  for (const { subject, role } of highlights) {
    if ("Train" in subject && !trains) continue;
    const key = JSON.stringify(subject);
    roles.set(key, (roles.get(key) ?? new Set()).add(role));
  }
  // A slot's handle is not among the view's: it comes with those raised.
  // A grip has no ring of its own: its subject's handle has.
  const slots = raised.filter(({ handle }) => "Slot" in handle);
  const marked = [...view.handles, ...slots].flatMap(({ handle, shape }) => {
    const look = ringLook(roles.get(JSON.stringify(subjectOf(handle))) ?? new Set());
    return look ? [{ shape, look, block: "Block" in handle }] : [];
  });
  for (const blocks of [true, false]) {
    const lot = marked.filter(({ block }) => block === blocks);
    if (lot.length === 0) continue;
    const ring = blocks ? BLOCK_RING : RING;
    const over = scratchLike(ctx);
    // The lines, the hovered below the selected, and then the gaps of all,
    // which take the lines' inner part away.
    for (const painted of ["hovered", "selected", "both"] as const) {
      over.strokeStyle = over.fillStyle = tone(painted === "hovered" ? "hover" : "strong");
      for (const { shape, look } of lot) {
        if (look === painted) trace(over, shape, ring.gap + ring[painted]);
      }
    }
    over.globalCompositeOperation = "destination-out";
    for (const { shape } of lot) trace(over, shape, ring.gap);
    over.globalCompositeOperation = "source-over";
    layScratch(ctx);
  }
}

/**
 * Marks the candidates and what a gesture works with, over everything
 * else: each with a rim around its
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
      .filter(({ role }) => role === "candidate" || role === "engaged")
      .map(({ subject }) => JSON.stringify(subject)),
  );
  if (candidates.size === 0) return;
  const shapes = view.handles.filter(({ handle }) =>
    candidates.has(JSON.stringify(subjectOf(handle))),
  );
  const over = scratchLike(ctx);
  over.strokeStyle = over.fillStyle = color;
  for (const { shape } of shapes) {
    // Each in turn, in handle order from the bottom, so that a block cut
    // out takes nothing of the rim of a marker that lies on it.
    // The rim reaches as far as a press on it reaches the candidate, which
    // the core says.
    over.globalCompositeOperation = "source-over";
    trace(over, shape, candidateRim());
    over.globalCompositeOperation = "destination-out";
    trace(over, shape, 0);
  }
  over.globalCompositeOperation = "source-over";
  layScratch(ctx);
}

/** The shapes of the connections by their ids. */
const shapesOf = new WeakMap<LayoutView, Map<string, ConnectionShape>>();
function connectionShapes(view: LayoutView): Map<string, ConnectionShape> {
  let shapes = shapesOf.get(view);
  if (!shapes) {
    shapes = new Map();
    for (const { id, shape } of view.connections) {
      if (shape) shapes.set(JSON.stringify(id), shape);
    }
    shapesOf.set(view, shapes);
  }
  return shapes;
}

/** Strokes the rail of connections in the context's current style. */
function strokeConnections(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  connections: TrackConnectionID[],
) {
  const shapes = connectionShapes(view);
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
  for (const { subject, role } of highlights) {
    if (!("Train" in subject)) continue;
    if (role === "selected") looks.set(subject.Train, "selected");
    else if (role === "hovered" && !looks.has(subject.Train)) {
      looks.set(subject.Train, "hovered");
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
 * The colour is on every connection of each kind, however the switches are
 * set: how a switch is set shows by its position line, over the colour.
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
  ctx.lineCap = ctx.lineJoin = "round";
  for (const kind of ["held", "stretch"] as const) {
    for (const { train, look } of trains) {
      ctx.lineWidth = INNER_WIDTH + INNER_GROW[look];
      ctx.strokeStyle = trainTone(train.id, kind);
      strokeConnections(ctx, view, train[kind]);
    }
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** How far from a track's centre toward each of its ends a direction mark lies, of the way there. */
const DIRECTION_MARK_AT = 0.5;

/**
 * The marks of the tracks that have a prohibited direction, one on the rail
 * to either side of the track's centre, where a marker may sit: a chevron
 * that points the way trains still travel, or a bar across the rail of a
 * track no train travels along at all.
 */
function drawDirectionMarks(ctx: CanvasRenderingContext2D, view: LayoutView) {
  ctx.strokeStyle = tone("ink");
  ctx.lineWidth = MARK_WIDTH;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  for (const { centre, ends, prohibited_directions: prohibited } of view.tracks) {
    if (prohibited.length === 0) continue;
    // Toward the second end, unless that is the prohibited direction.
    const way = prohibited.includes("Last") ? -1 : 1;
    ends.forEach((end, at) => {
      const [dx, dy] = [end[0] - centre[0], end[1] - centre[1]];
      const length = Math.hypot(dx, dy);
      const [x, y] = [centre[0] + dx * DIRECTION_MARK_AT, centre[1] + dy * DIRECTION_MARK_AT];
      // Along the rail, toward the second end.
      const toSecond = at === 1 ? 1 : -1;
      const [ax, ay] = [(dx / length) * toSecond, (dy / length) * toSecond];
      if (prohibited.length === 1) {
        chevron(ctx, x, y, ax * way, ay * way);
      } else {
        ctx.moveTo(x - ay * 0.04, y + ax * 0.04);
        ctx.lineTo(x + ay * 0.04, y - ax * 0.04);
      }
    });
  }
  ctx.stroke();
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** How wide a switch's lines are: they lie within the inner part of the rail. */
const SWITCH_LINE_WIDTH = 0.04;
/** How strong the branch lines of a switch are, against its position line. */
const SWITCH_BRANCH_LINE_ALPHA = 0.3;

/**
 * The lines of the switches. For each its branch lines, faint, which start
 * at one base and part: the ways the switch can be set. Over them its
 * position line, a short line along the middle of the branch it is set to;
 * a switch without a position has none, and shows its branch lines alone.
 */
function drawSwitchLines(ctx: CanvasRenderingContext2D, view: LayoutView) {
  const branchLines = new Path2D();
  const positionLines = new Path2D();
  const trace = (path: Path2D, [first, ...rest]: [number, number][]) => {
    if (!first) return;
    path.moveTo(...first);
    for (const point of rest.length > 0 ? rest : [first]) path.lineTo(...point);
  };
  for (const { position_line, branch_lines } of view.switches) {
    if (position_line) trace(positionLines, position_line);
    for (const line of branch_lines) trace(branchLines, line);
  }
  ctx.strokeStyle = tone("ink");
  ctx.lineWidth = SWITCH_LINE_WIDTH;
  ctx.lineCap = ctx.lineJoin = "round";
  // One stroke for all branch lines: where they lie on one another, at their
  // base, they are no stronger.
  ctx.globalAlpha = SWITCH_BRANCH_LINE_ALPHA;
  ctx.stroke(branchLines);
  ctx.globalAlpha = 1;
  ctx.stroke(positionLines);
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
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

/** The radius of the sensor's dot as it shows, and the width of the rim drawn over its edge. */
const SENSOR_RADIUS = SYMBOL_WIDTH * 0.34 - 0.015;
const SENSOR_RIM = 0.03;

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
  // The stroke, in the train's colour, takes its inner half off the dot.
  ctx.lineWidth = SENSOR_RIM;
  ctx.fillStyle = tone("ground");
  ctx.beginPath();
  ctx.arc(body[0][0], body[0][1], SENSOR_RADIUS + SENSOR_RIM / 2, 0, 2 * Math.PI);
  ctx.fill();
  ctx.stroke();
}

/**
 * What a train's symbol says the train is doing: the first of these that
 * holds. It drives, it waits to be let on toward its destination, it dwells
 * before its strategy sends it on, or its strategy has failed. What its
 * strategy does shows only while the train has nowhere to go.
 */
type Doing = "driving" | "waiting" | "dwelling" | "failed" | null;

function doing(train: TrainControl): Doing {
  if (train.driving) return "driving";
  if (train.destination !== null) return "waiting";
  if (!train.has_strategy) return null;
  if (train.strategy_status === "Failed") return "failed";
  if (train.strategy_status === "Running" && train.dwells_until !== null) return "dwelling";
  return null;
}

/** How wide the lines of the marks on a train's capsule are. */
const MARK_WIDTH = 0.028;

/** Adds a chevron at a point to the path, pointing the way `(ax, ay)`. */
function chevron(ctx: CanvasRenderingContext2D, x: number, y: number, ax: number, ay: number) {
  const [long, wide] = [0.025, 0.04];
  ctx.moveTo(x - ax * long - ay * wide, y - ay * long + ax * wide);
  ctx.lineTo(x + ax * long, y + ay * long);
  ctx.lineTo(x - ax * long + ay * wide, y - ay * long - ax * wide);
}

/**
 * What a train is doing, marked on its capsule behind the sensor: chevrons
 * for the speed of one that drives, dots for one that waits, a ring for one
 * that dwells, a cross for one whose strategy has failed. `body` is the
 * capsule's line.
 */
function drawCapsuleMarks(
  ctx: CanvasRenderingContext2D,
  train: TrainControl,
  body: Point[],
) {
  const what = doing(train);
  const count = train.speed ? SPEED_MARKS[train.speed] : what === "waiting" ? 3 : 0;
  // A capsule runs rearward: that is the way a train travels backward, and
  // against the way it travels forward.
  const way = train.travels === "Backward" ? 1 : -1;
  ctx.strokeStyle = ctx.fillStyle = tone("ground");
  ctx.lineWidth = MARK_WIDTH;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  for (let n = 0; n < count; n++) {
    const [[x, y], [rx, ry]] = pointAlong(body, MARKS_FROM + n * MARK_SPACING);
    if (train.speed) {
      chevron(ctx, x, y, rx * way, ry * way);
    } else {
      ctx.moveTo(x + 0.022, y);
      ctx.arc(x, y, 0.022, 0, 2 * Math.PI);
    }
  }
  if (train.speed) ctx.stroke();
  else ctx.fill();
  const [[x, y]] = pointAlong(body, MARKS_FROM + MARK_SPACING / 2);
  const arm = 0.04;
  if (what === "dwelling") {
    ctx.beginPath();
    ctx.arc(x, y, arm, 0, 2 * Math.PI);
    ctx.stroke();
  }
  if (what === "failed") {
    ctx.beginPath();
    ctx.moveTo(x - arm, y - arm);
    ctx.lineTo(x + arm, y + arm);
    ctx.moveTo(x - arm, y + arm);
    ctx.lineTo(x + arm, y - arm);
    ctx.stroke();
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/**
 * How far from the sensor of a standing train's capsule its marker is:
 * halfway between the edge of the sensor's dot and the capsule's round end,
 * so the marker's dot is as far from the one as from the other.
 */
const MARKER_FROM = (SENSOR_RADIUS + SYMBOL_WIDTH / 2) / 2;
/** The radius of the marker's dot. */
const MARKER_RADIUS = 0.013;

/**
 * The marker a standing train stopped past, on its capsule: a small dot
 * beside the sensor, on the side of the sensor the marker is on and as far
 * from it either way. A train
 * stops with its sensor just past the marker the way it travelled, so the
 * marker is behind the sensor of a train that faces forward and before the
 * sensor of one that faces backward. Two trains that stand the same way
 * round at the same end of a block differ in just this. `body` is the
 * capsule's line, `facing` the way the train faces where it stands, and
 * `fill` the dot's colour.
 */
function drawCapsuleMarker(
  ctx: CanvasRenderingContext2D,
  facing: "Forward" | "Backward",
  body: Point[],
  fill: string = tone("ground"),
) {
  const [, [rx, ry]] = pointAlong(body, 0);
  const off = facing === "Forward" ? MARKER_FROM : -MARKER_FROM;
  const [x, y] = [body[0][0] + rx * off, body[0][1] + ry * off];
  // Smaller than the sensor's dot, and within the capsule's round end.
  ctx.fillStyle = fill;
  ctx.beginPath();
  ctx.arc(x, y, MARKER_RADIUS, 0, 2 * Math.PI);
  ctx.fill();
}

/** How wide the outline of the capsule a driving train will have is. */
const ARRIVING_RIM = 0.014;

/**
 * The capsule a driving train will have at the end of a leg, its colours
 * the other way about: an outline in the train's colour around where the
 * capsule will be, the panel showing through, and in that colour the sensor
 * and the marker the train will stop past, placed as on a standing train's.
 * Behind the sensor is what the train does once it is there: chevrons for
 * the speed it drives on through at, an arrow that turns back where it
 * turns around, open the way it comes from and leaves to, and nothing where
 * it stops. The train is pointed at by it
 * too: a hovered or selected train's has the ring around it, as its capsule
 * has.
 */
function drawArrivingCapsule(
  ctx: CanvasRenderingContext2D,
  id: number,
  { line: body, facing, leg_end: then }: TrainControl["leg_panels"][number],
  look: TrainLook = "plain",
) {
  const path = () => {
    ctx.beginPath();
    ctx.moveTo(body[0][0], body[0][1]);
    for (const [x, y] of body.slice(1)) ctx.lineTo(x, y);
    ctx.stroke();
  };
  ctx.lineCap = ctx.lineJoin = "round";
  if (look !== "plain") {
    // Around the outline, which lies outside the capsule's own width.
    const gap = ARRIVING_RIM + CAPSULE_RING.gap;
    ctx.strokeStyle = tone(look === "hovered" ? "hover" : "strong");
    ctx.lineWidth = SYMBOL_WIDTH + 2 * (gap + CAPSULE_RING[look]);
    path();
    ctx.strokeStyle = tone("panel");
    ctx.lineWidth = SYMBOL_WIDTH + 2 * gap;
    path();
  }
  ctx.strokeStyle = trainTone(id);
  ctx.lineWidth = SYMBOL_WIDTH + 2 * ARRIVING_RIM;
  path();
  ctx.strokeStyle = tone("panel");
  ctx.lineWidth = SYMBOL_WIDTH;
  path();
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
  ctx.fillStyle = trainTone(id);
  ctx.beginPath();
  ctx.arc(body[0][0], body[0][1], SENSOR_RADIUS, 0, 2 * Math.PI);
  ctx.fill();
  drawCapsuleMarker(ctx, facing, body, trainTone(id));
  if (then === "Stops") return;
  ctx.strokeStyle = trainTone(id);
  ctx.lineWidth = MARK_WIDTH;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  if (then === "Turns") {
    // In along one edge, round, and back out along the other, with a head
    // on that end. It opens the way the train comes from and leaves to:
    // toward its rear where it arrives facing forward, sensor first, and
    // toward its sensor where it arrives facing backward.
    const open = facing === "Forward" ? 1 : -1;
    const [[x, y], [rx, ry]] = pointAlong(body, MARKS_FROM + MARK_SPACING);
    const [apart, long, head] = [0.028, 0.045, 0.022];
    const at = (toOpen: number, across: number): Point => [
      x + rx * open * toOpen - ry * across,
      y + ry * open * toOpen + rx * across,
    ];
    ctx.moveTo(...at(long, -apart));
    ctx.lineTo(...at(0, -apart));
    // Round the closed end: the other way about where the arrow is mirrored.
    ctx.arc(...at(0, 0), apart, Math.atan2(-rx, ry), Math.atan2(rx, -ry), open === 1);
    ctx.lineTo(...at(long, apart));
    ctx.moveTo(...at(long - head, apart - head));
    ctx.lineTo(...at(long, apart));
    ctx.lineTo(...at(long - head, apart + head));
  } else {
    // A capsule runs rearward: against the way a train travels forward.
    const way = facing === "Backward" ? 1 : -1;
    for (let n = 0; n < SPEED_MARKS[then.Passes]; n++) {
      const [[x, y], [rx, ry]] = pointAlong(body, MARKS_FROM + n * MARK_SPACING);
      chevron(ctx, x, y, rx * way, ry * way);
    }
  }
  ctx.stroke();
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/**
 * Each train in the panel of the block it is in: its capsule in the middle
 * of the panel, its sensor toward the end of the block it stopped at, and on
 * it what the train is doing and, while it stands, the marker it stopped
 * past. It is the train to point at and to drag. A driving train has the
 * outline of the capsule it will have besides, in the panel of each block
 * a committed leg of its ends in. A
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
    if (!train.driving) drawCapsuleMarker(ctx, train.position.facing, train.in_panel);
    for (const end of train.leg_panels) {
      if (end.line.length >= 2) drawArrivingCapsule(ctx, train.id, end, look);
    }
  }
}


/**
 * Marks what the preview of an edit removes: each handle's shape, grown as
 * a rim is, where it was. The layout drawn no longer has the handle, so
 * all of the shape shows but what still lies over it. `blocks` says whether
 * to do the blocks or the rest, as for the rims.
 */
function drawRemoved(
  ctx: CanvasRenderingContext2D,
  removed: HandleShape[],
  blocks: boolean,
) {
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = ctx.fillStyle = signal("removed");
  for (const { handle, shape } of removed) {
    if ("Block" in handle === blocks) trace(ctx, shape, blocks ? BLOCK_RIM : RIM);
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** The radius of the dot a slot shows as while it carries no role, in cells. */
const SLOT_DOT_RADIUS = 0.028;
/**
 * The radius a slot's diamond is drawn by while a stroke is under way, in
 * cells: that of a slot the stroke can cross while the pointer is far from
 * crossing it, and of every slot it has nothing to do with.
 */
const SLOT_REST_RADIUS = 0.0325;
/**
 * How far the diamond of a handle track is laid from reaches along the line the handle lies on and
 * across it, as shares of the radius of its shape.
 */
const DIAMOND_LONG = 1.4;
const DIAMOND_SHORT = 0.65;
/** The least scale, in pixels a cell, at which slots show. */
const SLOT_SCALE = 24;

export function draw(
  canvas: HTMLCanvasElement,
  viewport: Viewport,
  view: LayoutView,
  highlights: Highlight[],
  removed: HandleShape[],
  overlay: Overlay,
  raised: OrientedHandle[],
  slotHandles: (low: Point, high: Point) => SlotPlace[],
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

  // A handle track is laid from is a diamond drawn out along the line it
  // lies on: a track's grip along the track, which tells the grips of two
  // tracks that cross apart, and a slot's across its cell side.
  const diamond = (path: CanvasPath, x: number, y: number, dx: number, dy: number, r: number) => {
    const [long, short] = [r * DIAMOND_LONG, r * DIAMOND_SHORT];
    path.moveTo(x + dx * long, y + dy * long);
    path.lineTo(x - dy * short, y + dx * short);
    path.lineTo(x - dx * long, y - dy * long);
    path.lineTo(x + dy * short, y - dx * short);
    path.closePath();
  };

  // The slots that have a handle, each a small dot in a neutral: only one
  // that carries a role shows as large as it is. While a stroke is under
  // way each is a small diamond instead, the shape the stroke's guides show
  // the slots it has to do with in. They lie under all else, as they do in
  // handle order. Zoomed far out they are too many and too small to show.
  if (viewport.scale >= SLOT_SCALE) {
    const dot = Math.max(SLOT_DOT_RADIUS, 1.25 * pixel);
    const small = Math.max(SLOT_REST_RADIUS, 1.5 * pixel);
    ctx.fillStyle = tone("faint");
    ctx.beginPath();
    for (const { at: [x, y], along: [dx, dy] } of slotHandles([left, bottom], [right, top])) {
      if (overlay.guides) {
        diamond(ctx, x, y, dx, dy, small);
      } else {
        ctx.moveTo(x + dot, y);
        ctx.arc(x, y, dot, 0, 2 * Math.PI);
      }
    }
    ctx.fill();
  }

  drawRemoved(ctx, removed, true);
  drawRims(ctx, view, highlights, true);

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
  drawRims(ctx, view, highlights, false);

  // Connections are the rail: an outer part, and an inner part over it. All
  // outer parts go below all inner ones, so that where connections share a
  // track their inner parts run into one another with no outer edge between
  // them. Every branch of a switch has both: where the switch is set shows
  // by its position line.
  const rail = new Path2D();
  for (const { shape } of view.connections) {
    if (!shape) continue;
    rail.moveTo(...shape.from);
    if (shape.radius > 0) {
      rail.arcTo(...shape.corner, ...shape.to, shape.radius);
    }
    rail.lineTo(...shape.to);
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
  ctx.lineWidth = 0.24;
  strokeRail(rail);
  ctx.strokeStyle = tone("inner");
  ctx.lineWidth = INNER_WIDTH;
  strokeRail(rail);
  // What each train holds takes the inner part's place, in its colour.
  if (control) drawHeld(ctx, view, control, looks);
  // The switches' lines, over that.
  drawSwitchLines(ctx, view);
  drawDirectionMarks(ctx, view);
  ctx.strokeStyle = tone("ink");
  ctx.lineWidth = 0.1;
  ctx.stroke(stops);

  if (control) drawRoutes(ctx, control, now);

  // Portals: at each of the two track ends a mouth the rail runs into, as
  // large as that part of the portal's shape.
  for (const { handle, shape } of view.handles) {
    if (!("Portal" in handle)) continue;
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
  for (const { handle, shape } of view.handles) {
    const part = shape.parts[0];
    if (!("Marker" in handle) || !part || !("Disc" in part)) continue;
    const { centre } = part.Disc;
    const marker = view.markers.find(({ track }) => track === handle.Marker);
    ctx.beginPath();
    ctx.arc(centre[0], centre[1], MARKER_SHOWN, 0, 2 * Math.PI);
    ctx.fillStyle = MARKER_COLORS[marker?.color ?? "None"] ?? tone("ground");
    ctx.fill();
    ctx.stroke();
  }

  // A train's home ring, under the other marks in its panel. While control
  // runs a train has no rim: the ring of one that is hovered or selected is
  // wider.
  for (const { handle, shape } of view.handles) {
    if (!("HomeRing" in handle)) continue;
    const marked = control !== null && looks.has(handle.HomeRing);
    drawHomeTrain(ctx, handle.HomeRing, shape, marked);
  }
  if (control) drawPanelMarks(ctx, control);
  drawSymbols(ctx, placed, looks);
  drawRings(ctx, view, raised, highlights, !control);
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
      .filter(({ subject, role }) => role === "hovered" && "Connection" in subject)
      .map(({ subject }) =>
        JSON.stringify((subject as { Connection: unknown }).Connection),
      ),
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

  // The grips, of the selected track or slot: each in the colour of what
  // may be picked, and as large as its shape. A slot itself has its ring
  // and no more.
  ctx.fillStyle = signal("candidate");
  ctx.beginPath();
  for (const { handle, shape, along: [dx, dy] } of raised) {
    if ("Slot" in handle) continue;
    for (const part of shape.parts) {
      if (!("Disc" in part)) continue;
      const { centre: [x, y], radius } = part.Disc;
      diamond(ctx, x, y, dx, dy, radius);
    }
  }
  ctx.fill();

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

  // Where the gesture in progress is and what it can do next, each slot the
  // half of a slot's diamond that points the way the gesture goes across it,
  // in the colour of what may be picked. The slot it crossed last points
  // into the cell the pointer is in, as large as a slot pointed at.
  // Each slot whose crossing takes it on points out of that cell, as small
  // as the slots the gesture has nothing to do with, and grows to that same
  // size as the pointer comes toward crossing there: over the half of the
  // cell nearer to it, slowly at first and fastest as it crosses.
  if (overlay.guides) {
    const { entered, exits } = overlay.guides;
    const rest = Math.max(SLOT_REST_RADIUS, 1.5 * pixel);
    // As large as a slot pointed at: the radius of a slot's shape.
    const full = Math.max(slotRadius(), rest);
    const half = ([x, y]: Point, [dx, dy]: Point, r: number) => {
      const [long, short] = [r * DIAMOND_LONG, r * DIAMOND_SHORT];
      ctx.moveTo(x - dy * short, y + dx * short);
      ctx.lineTo(x + dx * long, y + dy * long);
      ctx.lineTo(x + dy * short, y - dx * short);
      ctx.closePath();
    };
    ctx.fillStyle = signal("candidate");
    ctx.beginPath();
    if (entered) half(entered.position, entered.toward, full);
    for (const { position: at, toward, progress } of exits) {
      const share = Math.min(Math.max(2 * progress - 1, 0), 1);
      const eased = share * share;
      half(at, toward, rest + (full - rest) * eased);
    }
    ctx.fill();
  }
}
