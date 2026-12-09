import type { Highlight, Overlay, Role } from "./interaction";
import type {
  ControlView,
  ElementShape,
  LayoutView,
  Point,
  Rail,
  Shape,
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

/**
 * A train standing in its home block: its shape, a capsule beside the block,
 * in the train's colour, with a dot at its leading end for its sensor, just
 * past the block's enter marker. The end the dot is at is the way the train
 * travels.
 */
function drawHomeTrain(
  ctx: CanvasRenderingContext2D,
  id: number,
  shape: Shape,
) {
  ctx.strokeStyle = ctx.fillStyle = trainColor(id, 45);
  trace(ctx, shape, 0);
  const [part] = shape.parts;
  if (!part || !("Band" in part)) return;
  const [x, y] = part.Band.line[0];
  ctx.fillStyle = "#f4f1ea";
  ctx.beginPath();
  ctx.arc(x, y, 0.07, 0, 2 * Math.PI);
  ctx.fill();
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
 *
 * A train that stands with a plan is waiting for its way to come free, and
 * its stretch is barred to tell it from one that stands with nowhere to go.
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
    if (!train.driving && train.destination) {
      // Bars across the band, which show as ticks to either side of the rail.
      ctx.lineCap = "butt";
      ctx.strokeStyle = trainColor(train.id, BAND_LIGHTNESS[look][1] - 30);
      ctx.setLineDash(WAITING_BARS);
      strokeRails(ctx, train.stretch);
      ctx.setLineDash([]);
      ctx.lineCap = "round";
    }
    ctx.lineWidth = STRETCH_WIDTH;
  }
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";
}

/** The bars across the stretch of a train that waits: bar and gap. */
const WAITING_BARS = [0.05, 0.11];
/** How far beyond a block's band the mark of a destination reaches. */
const GOAL_RIM = 0.09;
/** The dashes of that mark, along the block: dash and gap. */
const GOAL_DASH = 0.14;
/** How many trains' dashes fit beside one another round one block. */
const GOAL_PHASES = 3;

/**
 * Where each train's plan leads: every block of its destination carries a
 * broken rim in the train's colour, as the marker a train awaits carries a
 * broken ring. Painted before the blocks, whose bands cover all but the rim.
 * Trains that want the same block have their dashes side by side, up to
 * three of them.
 */
function drawGoals(
  ctx: CanvasRenderingContext2D,
  view: LayoutView,
  control: ControlView,
  looks: Map<number, TrainLook>,
) {
  ctx.lineWidth = BLOCK_WIDTH + 2 * GOAL_RIM;
  ctx.setLineDash([GOAL_DASH, GOAL_DASH * (GOAL_PHASES - 1)]);
  for (const train of control.trains) {
    if (!train.destination) continue;
    const look = looks.get(train.id) ?? "plain";
    ctx.strokeStyle = trainColor(train.id, look === "plain" ? 45 : 32);
    ctx.lineDashOffset = (train.id % GOAL_PHASES) * GOAL_DASH;
    ctx.beginPath();
    for (const block of view.blocks) {
      if (!train.destination.includes(block.id)) continue;
      let at: Point | null = null;
      for (const shape of block.rail) {
        // One line through the block where its rail has no gap, so that the
        // dashes run on evenly.
        if (!at || at[0] !== shape.from[0] || at[1] !== shape.from[1]) {
          ctx.moveTo(...shape.from);
        }
        if (shape.radius > 0) {
          ctx.arcTo(...shape.corner, ...shape.to, shape.radius);
        }
        ctx.lineTo(...shape.to);
        at = shape.to;
      }
    }
    ctx.stroke();
  }
  ctx.setLineDash([]);
  ctx.lineDashOffset = 0;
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

/**
 * What control state knows of each train's sensor, on the markers, over the
 * rail. The marker the sensor passed last carries a ring in the train's
 * colour, and the sensor is marked a little past it, a light dot as on the
 * train's capsule: the side of the marker it is on is the way the train
 * travels. A train that stands has its sensor there; one that drives has it
 * somewhere before the marker it awaits, which carries a broken ring.
 */
function drawSensors(ctx: CanvasRenderingContext2D, control: ControlView) {
  const ring = (at: Point) => {
    ctx.beginPath();
    ctx.arc(at[0], at[1], 0.2, 0, 2 * Math.PI);
    ctx.stroke();
  };
  for (const train of control.trains) {
    ctx.strokeStyle = trainColor(train.id, 36);
    if (train.passed) {
      ctx.lineWidth = 0.06;
      ring(train.passed);
    }
    if (train.awaited) {
      ctx.lineWidth = 0.04;
      ctx.setLineDash([0.09, 0.07]);
      ring(train.awaited);
      ctx.setLineDash([]);
    }
    if (train.sensor) {
      ctx.lineWidth = 0.03;
      ctx.fillStyle = "#f4f1ea";
      ctx.beginPath();
      ctx.arc(train.sensor[0], train.sensor[1], 0.075, 0, 2 * Math.PI);
      ctx.fill();
      ctx.stroke();
    }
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
  const looks = trainLooks(highlights);
  if (control) drawGoals(ctx, view, control, looks);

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

  // The capsule beside a block marks it as a train's home. While control
  // runs it says no more than that, and shows faintly, less so for a train
  // that is hovered or selected: where the train is, is drawn on the rail.
  const faint: Record<TrainLook, number> = { plain: 0.3, hovered: 0.6, selected: 1 };
  ctx.lineCap = ctx.lineJoin = "round";
  for (const { element, shape } of view.elements) {
    if (!("Train" in element)) continue;
    ctx.globalAlpha = control ? faint[looks.get(element.Train) ?? "plain"] : 1;
    drawHomeTrain(ctx, element.Train, { parts: shape.parts.slice(0, 1) });
  }
  ctx.globalAlpha = 1;
  ctx.lineCap = "butt";
  ctx.lineJoin = "miter";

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

  // A train being dragged: a line from where it was taken to where the
  // pointer has it.
  if (overlay.link) {
    const [from, to] = overlay.link;
    ctx.strokeStyle = ctx.fillStyle = "#d2542c";
    ctx.lineWidth = 2 * pixel;
    ctx.setLineDash([6 * pixel, 4 * pixel]);
    ctx.beginPath();
    ctx.moveTo(...from);
    ctx.lineTo(...to);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.arc(to[0], to[1], 5 * pixel, 0, 2 * Math.PI);
    ctx.fill();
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
