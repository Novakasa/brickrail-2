import type { Highlight, Overlay, Role } from "./interaction";
import type {
  ControlView,
  ElementShape,
  LayoutView,
  Point,
  Rail,
  Shape,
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

/** A marker's colour on the canvas; `None` is the wildcard. */
const MARKER_COLORS: Record<string, string> = {
  None: "#f4f1ea",
  Red: "#d64533",
  Yellow: "#e8c12f",
  Green: "#3f9b4b",
  Blue: "#2f6fd0",
  Cyan: "#37b8c8",
  White: "#ffffff",
  Black: "#111111",
};

/**
 * A train's colour, from its id until the user can choose one: hues a
 * golden angle apart, so that trains with neighbouring ids differ most.
 */
function trainColor(id: number, lightness: number): string {
  return `hsl(${(200 + id * 137.508) % 360} 70% ${lightness}%)`;
}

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
/**
 * The colour of the rim for each role, and for an element that is selected
 * and hovered at once. Opaque, so that where the rims of two elements
 * overlap nothing shows of it. Listed in the order they are painted, the
 * later over the earlier.
 */
const RIMS: [look: Role | "both", color: string][] = [
  ["added", "#2f9e8f"],
  ["candidate", "#8cc594"],
  ["hovered", "#eaa58c"],
  ["selected", "#d2542c"],
  ["both", "#9c3413"],
];

/** The colour of the inside of a block's panel. */
const PANEL_FILL = "#e3e9ec";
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
  ctx.fillStyle = PANEL_FILL;
  ctx.strokeStyle = trainColor(id, 45);
  ctx.lineWidth = width;
  ctx.beginPath();
  ctx.arc(centre[0], centre[1], radius - width / 2, 0, 2 * Math.PI);
  ctx.fill();
  ctx.stroke();
}

/**
 * Marks elements with a rim around their shape, in the colour of the role
 * they carry: the shape grown a little, painted before the element itself,
 * which then covers all of it but the rim. Neighbouring elements cover one
 * another's rims where they meet, so one line runs around them all. An
 * element with no drawing of its own, a switch or an open end, shows as its
 * whole shape. Blocks lie under everything else and are rimmed before the
 * rest: `blocks` says which of the two to do. While control runs a train
 * is marked by how strongly it is drawn and has no rim: `trains` says
 * whether trains get one.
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
  ctx.lineCap = ctx.lineJoin = "round";
  for (const [look, color] of RIMS) {
    ctx.strokeStyle = ctx.fillStyle = color;
    for (const { element, shape } of view.elements) {
      const carried = roles.get(JSON.stringify(element));
      if (!carried) continue;
      const both = carried.has("selected") && carried.has("hovered");
      const shown = look === "both" ? both : carried.has(look) && !both;
      if (shown) trace(ctx, shape, RIM);
    }
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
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

/**
 * How wide the bands of a train are under the rail: twice the half width
 * the core gives a train's stretch, so that all of the band picks the train.
 */
const STRETCH_WIDTH = 0.44;
/** How wide the ink edge of a selected train's stretch is. */
const STRETCH_EDGE = 0.035;
/** How light a train's bands are, by its look: what it holds, and its stretch. */
const BAND_LIGHTNESS: Record<TrainLook, [held: number, stretch: number]> = {
  plain: [86, 66],
  hovered: [80, 58],
  selected: [74, 52],
};
const INK = "#2b2b2b";
/** How wide a block's band is under the rail. */
const BLOCK_WIDTH = 0.56;

/**
 * What control state says of each train, as bands in the train's colour
 * under the rail. Two kinds, one stronger than the other: every track that
 * is locked for the train, and over that the stretch the train is in. For a
 * train that stands that is the whole section of its block; for one that
 * drives it is from the last marker it passed to the one it is driving
 * toward. A hovered train's bands are stronger and a selected train's
 * stronger still, its stretch edged in ink: the mark is one of contrast, so
 * it reads against a train of any colour, and it takes no more room. Marked
 * trains are painted last, over the others.
 */
function drawHeld(
  ctx: CanvasRenderingContext2D,
  control: ControlView,
  looks: Map<number, TrainLook>,
) {
  const order: TrainLook[] = ["plain", "hovered", "selected"];
  const trains = control.trains
    .map((train) => ({ train, look: looks.get(train.id) ?? "plain" }))
    .sort((a, b) => order.indexOf(a.look) - order.indexOf(b.look));
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.lineWidth = STRETCH_WIDTH;
  for (const { train, look } of trains) {
    ctx.strokeStyle = trainColor(train.id, BAND_LIGHTNESS[look][0]);
    strokeRails(ctx, train.held);
  }
  for (const { train, look } of trains) {
    if (look === "selected") {
      ctx.strokeStyle = INK;
      strokeRails(ctx, train.stretch);
      ctx.lineWidth = STRETCH_WIDTH - 2 * STRETCH_EDGE;
    }
    ctx.strokeStyle = trainColor(train.id, BAND_LIGHTNESS[look][1]);
    strokeRails(ctx, train.stretch);
    ctx.lineWidth = STRETCH_WIDTH;
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/**
 * How wide a block's panel is: twice the half width the core gives it.
 */
const PANEL_WIDTH = 0.26;
/** The radius of the disc of the train that is in a block, in its panel. */
const OCCUPIED_RADIUS = 0.035;
/** The radius of the ring of the trains heading for a block, and its width. */
const GOAL_RADIUS = 0.06;
const GOAL_WIDTH = 0.02;
/** About how many dashes the ring has. */
const GOAL_DASHES = 6;
/** How much of each dash's share of the ring is gap. */
const GOAL_GAP = 0.36;

/**
 * Each block's panel: a pill beside the block, where the dots of the trains
 * that have to do with the block lie.
 */
function drawPanels(ctx: CanvasRenderingContext2D, view: LayoutView) {
  const panels = view.blocks.flatMap(({ panel }) => (panel ? [panel] : []));
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = "#8ea6b4";
  ctx.lineWidth = PANEL_WIDTH;
  strokeRails(ctx, panels);
  ctx.strokeStyle = PANEL_FILL;
  ctx.lineWidth = PANEL_WIDTH - 0.04;
  strokeRails(ctx, panels);
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/**
 * Where each train is and where its plan leads, in the panels.
 *
 * A train is a disc in its colour in the panel of the block it is in, at
 * the end its sensor stopped at. Where its plan leads is a dashed ring
 * around that place in the panel of every block of its destination: at the
 * end the train's sensor is to stop at, or at both where either end will
 * do. Trains heading for the same place share the one ring, its dashes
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
      ctx.strokeStyle = trainColor(id, 45);
      ctx.setLineDash([dash, share * trains.length - dash]);
      ctx.lineDashOffset = -turn * share;
      ctx.beginPath();
      ctx.arc(at[0], at[1], GOAL_RADIUS, 0, 2 * Math.PI);
      ctx.stroke();
    });
  }
  ctx.setLineDash([]);
  ctx.lineDashOffset = 0;
  for (const train of control.trains) {
    if (!train.occupies) continue;
    ctx.fillStyle = trainColor(train.id, 45);
    ctx.beginPath();
    ctx.arc(train.occupies[0], train.occupies[1], OCCUPIED_RADIUS, 0, 2 * Math.PI);
    ctx.fill();
  }
}

/** About how far apart the chevrons of a route are, along the rail. */
const CHEVRON_SPACING = 0.25;
/** How long a chevron is, from its tip back to the ends of its arms. */
const CHEVRON_LENGTH = 0.04;
/** How far ahead of its place on the rail a chevron's arms end. */
const CHEVRON_AHEAD = 0.012;

/**
 * The way each driving train has yet to go, as chevrons in a dark tone of
 * the train's colour, pointing the way the train travels: all of its
 * committed legs, from the last marker it passed. They are small enough to
 * lie wholly in the inner part of the rail.
 *
 * A connection has the same places for chevrons whichever way it is
 * travelled, spread evenly along it, and a chevron lies just ahead of its
 * place. Where a route passes a connection both ways, the two chevrons of a
 * place thus stand back to back, tips apart, and never cross.
 */
function drawRoutes(ctx: CanvasRenderingContext2D, control: ControlView) {
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.lineWidth = 0.022;
  for (const train of control.trains) {
    ctx.strokeStyle = trainColor(train.id, 30);
    ctx.beginPath();
    for (const line of train.route) {
      const lengths = line
        .slice(1)
        .map((to, i) => Math.hypot(to[0] - line[i][0], to[1] - line[i][1]));
      const whole = lengths.reduce((sum, length) => sum + length, 0);
      const count = Math.max(1, Math.round(whole / CHEVRON_SPACING));
      // How far along the line the next chevron's tip comes.
      const tip = (n: number) =>
        ((n + 0.5) * whole) / count + CHEVRON_AHEAD + CHEVRON_LENGTH;
      let n = 0;
      let before = 0;
      for (let i = 1; i < line.length && n < count; i++) {
        const [from, length] = [line[i - 1], lengths[i - 1]];
        if (length === 0) continue;
        const [ax, ay] = [(line[i][0] - from[0]) / length, (line[i][1] - from[1]) / length];
        for (; n < count && tip(n) <= before + length; n++) {
          // The tip, and an arm back from it to either side.
          const along = tip(n) - before;
          const [x, y] = [from[0] + ax * along, from[1] + ay * along];
          const [bx, by] = [x - ax * CHEVRON_LENGTH, y - ay * CHEVRON_LENGTH];
          ctx.moveTo(bx - ay * 0.032, by + ax * 0.032);
          ctx.lineTo(x, y);
          ctx.lineTo(bx + ay * 0.032, by - ax * 0.032);
        }
        before += length;
      }
    }
    ctx.stroke();
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** The light tone of what is marked on a train's capsule. */
const ON_CAPSULE = "#f4f1ea";
/** How far behind the sensor the first mark on a train's capsule is. */
const MARKS_FROM = 0.2;
/** How far apart the marks on a train's capsule are. */
const MARK_SPACING = 0.1;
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

/**
 * A train's capsule: its body along the rail in the train's colour, from
 * the sensor toward the train's rear, and the sensor, a light dot in its
 * front end.
 */
function drawCapsule(ctx: CanvasRenderingContext2D, id: number, body: Point[]) {
  if (body.length < 2) return;
  ctx.strokeStyle = trainColor(id, 36);
  ctx.lineWidth = 0.22;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(body[0][0], body[0][1]);
  for (const [x, y] of body.slice(1)) ctx.lineTo(x, y);
  ctx.stroke();
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
  ctx.lineWidth = 0.03;
  ctx.fillStyle = ON_CAPSULE;
  ctx.beginPath();
  ctx.arc(body[0][0], body[0][1], 0.075, 0, 2 * Math.PI);
  ctx.fill();
  ctx.stroke();
}

/**
 * What a train is doing, marked on its capsule behind the sensor: chevrons
 * for the speed of one that drives, dots for one that waits.
 */
function drawCapsuleMarks(ctx: CanvasRenderingContext2D, train: TrainControl) {
  if (!train.sensor || !train.passed) return;
  const waiting = !train.driving && train.destination !== null;
  const count = train.speed ? SPEED_MARKS[train.speed] : waiting ? 3 : 0;
  // The sensor is marked past its marker the way the train travels.
  const travel = [train.sensor[0] - train.passed[0], train.sensor[1] - train.passed[1]];
  ctx.strokeStyle = ctx.fillStyle = ON_CAPSULE;
  ctx.lineWidth = 0.028;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  for (let n = 0; n < count; n++) {
    const [[x, y], [rx, ry]] = pointAlong(train.body, MARKS_FROM + n * MARK_SPACING);
    if (train.speed) {
      // The capsule runs rearward: that is the way of travel, or against it.
      const way = rx * travel[0] + ry * travel[1] < 0 ? -1 : 1;
      const [ax, ay] = [rx * way, ry * way];
      ctx.moveTo(x - ax * 0.03 - ay * 0.05, y - ay * 0.03 + ax * 0.05);
      ctx.lineTo(x + ax * 0.03, y + ay * 0.03);
      ctx.lineTo(x - ax * 0.03 + ay * 0.05, y - ay * 0.03 - ax * 0.05);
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

/** How far round the passed marker each of its two brackets goes, in radians. */
const BRACKET_SPAN = 1.7;

/**
 * What control state knows of each train, on the rail, over the markers.
 *
 * The marker the sensor passed last carries two brackets in the train's
 * colour, one to either side of the rail, and the one a driving train awaits
 * a broken ring. The train is marked a little past the marker it passed:
 * its body, a capsule along the rail in the train's colour, and its sensor,
 * a light dot in the capsule's front end. The body lies from the sensor
 * toward the train's rear, so which end the dot is in is the way round the
 * train stands on the rail: the capsule trails the dot of a train that
 * travels facing forward and runs ahead of the dot of one that travels
 * backward. Its length is set, not the train's.
 *
 * A train that stands has its sensor there; one that drives has it
 * somewhere before the marker it awaits. Behind the dot the capsule says
 * what the train is doing, in the light tone of the dot. A driving train
 * has chevrons pointing the way it travels, one, two or three as it is
 * slow, at cruise speed or fast. A train that stands with a plan, waiting
 * for its way to come free, has three dots; one with nowhere to go has
 * nothing.
 */
function drawSensors(ctx: CanvasRenderingContext2D, control: ControlView) {
  for (const train of control.trains) {
    ctx.strokeStyle = trainColor(train.id, 36);
    if (train.passed && train.sensor) {
      // The rail passes between the brackets: the sensor is marked along it.
      const [x, y] = train.passed;
      const across =
        Math.atan2(train.sensor[1] - y, train.sensor[0] - x) + Math.PI / 2;
      ctx.lineWidth = 0.06;
      ctx.lineCap = "round";
      for (const side of [across, across + Math.PI]) {
        ctx.beginPath();
        ctx.arc(x, y, 0.2, side - BRACKET_SPAN / 2, side + BRACKET_SPAN / 2);
        ctx.stroke();
      }
      ctx.lineCap = "butt";
    }
    if (train.awaited) {
      ctx.lineWidth = 0.04;
      ctx.setLineDash([0.09, 0.07]);
      ctx.beginPath();
      ctx.arc(train.awaited[0], train.awaited[1], 0.2, 0, 2 * Math.PI);
      ctx.stroke();
      ctx.setLineDash([]);
    }
  }
  // The trains themselves, over every marker's marks.
  for (const train of control.trains) {
    drawCapsule(ctx, train.id, train.body);
    if (train.body.length > 1) drawCapsuleMarks(ctx, train);
  }
}

/** The colour of what the preview of an edit removes. */
const REMOVED = "#c9566f";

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
  ctx.strokeStyle = ctx.fillStyle = REMOVED;
  for (const { element, shape } of removed) {
    if ("Block" in element === blocks) trace(ctx, shape, RIM);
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
  ctx.fillStyle = "#f4f1ea";
  ctx.fillRect(0, 0, width, height);

  // From here on the context draws in layout coordinates.
  ctx.translate(viewport.origin[0], viewport.origin[1]);
  ctx.scale(viewport.scale, -viewport.scale);
  const pixel = 1 / viewport.scale;
  const [left, top] = viewport.toLayout([0, 0]);
  const [right, bottom] = viewport.toLayout([width, height]);

  // Cell borders: slots sit at the middle of each side.
  ctx.strokeStyle = "#ddd6c8";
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

  drawRemoved(ctx, removed, true);
  drawRims(ctx, view, highlights, true, !control);

  // Blocks: a band under the rail of each section, from the centre of its
  // first track to the centre of its last.
  ctx.strokeStyle = "#8ea6b4";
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
  if (control) drawHeld(ctx, control, looks);

  drawRemoved(ctx, removed, false);
  drawRims(ctx, view, highlights, false, !control);

  // The cells the active tool marks, as a wash.
  ctx.fillStyle = "#d2542c33";
  for (const cell of overlay.cells ?? []) {
    ctx.fillRect(cell.x - 0.5, cell.y - 0.5, 1, 1);
  }

  // Connections are the rail: an outer part, and an inner part over it. All
  // outer parts go below all inner ones, so that where connections share a
  // track their inner parts run into one another with no outer edge between
  // them. A switch shows where it is set by its inner part: the branch it is
  // set to has one, the others are outer part only.
  const rail = new Path2D();
  const inner = new Path2D();
  for (const { shape, set } of view.connections) {
    if (!shape) continue;
    for (const path of set ? [rail, inner] : [rail]) {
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
  ctx.strokeStyle = INK;
  ctx.lineWidth = 0.24;
  strokeRail(rail);
  ctx.strokeStyle = "#a9a497";
  ctx.lineWidth = 0.1;
  strokeRail(inner);
  ctx.strokeStyle = "#2b2b2b";
  ctx.lineWidth = 0.1;
  ctx.stroke(stops);

  if (control) drawRoutes(ctx, control);

  // Portals: at each of the two track ends a mouth the rail runs into, as
  // large as that part of the portal's shape.
  for (const { element, shape } of view.elements) {
    if (!("Portal" in element)) continue;
    for (const part of shape.parts) {
      if (!("Disc" in part)) continue;
      const { centre, radius } = part.Disc;
      ctx.fillStyle = "#2b2b2b";
      ctx.beginPath();
      ctx.arc(centre[0], centre[1], radius, 0, 2 * Math.PI);
      ctx.fill();
      ctx.fillStyle = "#f4f1ea";
      ctx.beginPath();
      ctx.arc(centre[0], centre[1], radius / 2, 0, 2 * Math.PI);
      ctx.fill();
    }
  }

  // Markers: a dot in the marker's colour, as large as the marker's shape.
  ctx.strokeStyle = "#2b2b2b";
  ctx.lineWidth = 0.03;
  for (const { element, shape } of view.elements) {
    const part = shape.parts[0];
    if (!("Marker" in element) || !part || !("Disc" in part)) continue;
    const { centre, radius } = part.Disc;
    const marker = view.markers.find(({ track }) => track === element.Marker);
    ctx.beginPath();
    ctx.arc(centre[0], centre[1], radius, 0, 2 * Math.PI);
    ctx.fillStyle = MARKER_COLORS[marker?.color ?? "None"] ?? MARKER_COLORS.None;
    ctx.fill();
    ctx.stroke();
  }

  if (control) drawSensors(ctx, control);

  // A train's home ring, under the other marks in its panel. While control
  // runs a train has no rim: the ring of one that is hovered or selected is
  // wider.
  for (const { element, shape } of view.elements) {
    if (!("Train" in element)) continue;
    const marked = control !== null && looks.has(element.Train);
    drawHomeTrain(ctx, element.Train, shape, marked);
  }
  if (control) drawPanelMarks(ctx, control);

  // A hovered portal: a line linking its two parts, which lie apart.
  const hovered = new Set(
    highlights
      .filter(({ element, role }) => role === "hovered" && "Portal" in element)
      .map(({ element }) => JSON.stringify(element)),
  );
  if (hovered.size > 0) {
    ctx.strokeStyle = "#d2542c";
    ctx.lineWidth = 2 * pixel;
    ctx.setLineDash([6 * pixel, 4 * pixel]);
    ctx.beginPath();
    for (const { element, shape } of view.elements) {
      if (!hovered.has(JSON.stringify(element))) continue;
      const [a, b] = shape.parts.flatMap((part) =>
        "Disc" in part ? [part.Disc.centre] : [],
      );
      if (!a || !b) continue;
      ctx.moveTo(...a);
      ctx.lineTo(...b);
    }
    ctx.stroke();
    ctx.setLineDash([]);
  }

  // The box of a box selection.
  if (overlay.box) {
    const [[x0, y0], [x1, y1]] = overlay.box;
    ctx.fillStyle = "#d2542c1a";
    ctx.strokeStyle = "#d2542c";
    ctx.lineWidth = pixel;
    ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
    ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
  }

  // A train being dragged: a curve in the train's colour from where it sets
  // out to where the pointer has it, leaving the way the train's front
  // points. On a candidate it ends where the train would come to stand,
  // arriving the way its front would point there. On a marker the train's
  // capsule shows there as it would stand, and the curve ends at its sensor.
  if (overlay.link) {
    const { train, from, out, stands } = overlay.link;
    const to = stands?.[0] ?? overlay.link.to;
    const arrive = overlay.link.in;
    // How far the curve keeps to each way before it turns to the other end.
    const reach = Math.max(0.6, 0.45 * Math.hypot(to[0] - from[0], to[1] - from[1]));
    ctx.strokeStyle = ctx.fillStyle = trainColor(train, 40);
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
      drawCapsule(ctx, train, stands);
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
      ctx.fillStyle = "#d2542c40";
      upTo(1);
      ctx.fillStyle = "#d2542c";
      if (progress > 0) upTo(progress);
    }
  }
}
