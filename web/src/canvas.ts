import type { Highlight } from "./tools";
import type { LayoutView, Point } from "./types";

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

/** How wide a train's body is. */
const TRAIN_WIDTH = 0.26;
/** How far beside the rail a train standing in its home block is drawn. */
const TRAIN_BESIDE = 0.48;

/**
 * A train standing in its home block, drawn beside the block so that it
 * hides none of it: a capsule in the train's colour that follows the rail,
 * with a dot at its leading end for its sensor, just past the block's enter
 * marker. The end the dot is at is the way the train travels. Where the rail
 * bends under the train it is on the outside of the bend, where there is
 * room for it; along straight rail it is above the rail, or left of it where
 * the rail runs straight up, whichever way the train travels.
 */
function drawHomeTrain(
  ctx: CanvasRenderingContext2D,
  { id, body }: LayoutView["trains"][number],
) {
  if (body.length < 2) return;
  const distance = (a: Point, b: Point) => Math.hypot(b[0] - a[0], b[1] - a[1]);
  // The body runs from the leading end back, against the travel direction.
  // How far it turns on the way, to the left counted positive, is the angle
  // from its first piece to its last.
  const [a, b] = [body[0], body[1]];
  const [c, d] = [body[body.length - 2], body[body.length - 1]];
  const turn =
    (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
  const straight = Math.abs(turn) < 1e-6 * distance(a, b) * distance(c, d);
  // Above straight rail is on the left of a body that runs westward.
  const westward = Math.abs(b[0] - a[0]) > 1e-6 ? b[0] < a[0] : b[1] < a[1];
  const left = straight ? westward : turn < 0;
  const side = left ? TRAIN_BESIDE : -TRAIN_BESIDE;
  const beside = body.map((point, at): Point => {
    const from = body[Math.max(at - 1, 0)];
    const to = body[Math.min(at + 1, body.length - 1)];
    const length = distance(from, to);
    return [
      point[0] - ((to[1] - from[1]) / length) * side,
      point[1] + ((to[0] - from[0]) / length) * side,
    ];
  });
  // Round the outside of a bend the line beside the rail is longer than the
  // rail: it is cut off at the length of the body.
  let remaining = body
    .slice(1)
    .reduce((sum, point, at) => sum + distance(body[at], point), 0);
  const line = [beside[0]];
  for (const point of beside.slice(1)) {
    const last = line[line.length - 1];
    const step = distance(last, point);
    if (step >= remaining) {
      const share = remaining / step;
      line.push([
        last[0] + (point[0] - last[0]) * share,
        last[1] + (point[1] - last[1]) * share,
      ]);
      break;
    }
    line.push(point);
    remaining -= step;
  }

  ctx.strokeStyle = trainColor(id, 45);
  ctx.lineWidth = TRAIN_WIDTH;
  ctx.lineJoin = ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(...line[0]);
  for (const point of line.slice(1)) ctx.lineTo(...point);
  ctx.stroke();
  ctx.lineJoin = "miter";
  ctx.lineCap = "butt";

  ctx.fillStyle = "#f4f1ea";
  ctx.beginPath();
  ctx.arc(line[0][0], line[0][1], 0.07, 0, 2 * Math.PI);
  ctx.fill();
}

export function draw(
  canvas: HTMLCanvasElement,
  viewport: Viewport,
  view: LayoutView,
  highlight: Highlight,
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

  // Blocks: a band under the rail of each section, from the centre of its
  // first track to the centre of its last.
  ctx.strokeStyle = "#5b93b866";
  ctx.lineWidth = 0.56;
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

  // What the active tool would act on: cells as a wash, tracks as a halo
  // under their rail.
  ctx.fillStyle = "#d2542c33";
  for (const cell of highlight.cells) {
    ctx.fillRect(cell.x - 0.5, cell.y - 0.5, 1, 1);
  }
  ctx.strokeStyle = "#d2542c";
  ctx.lineWidth = 0.4;
  ctx.lineCap = "round";
  ctx.beginPath();
  for (const track of view.tracks) {
    if (!highlight.tracks.includes(track.id)) continue;
    ctx.moveTo(...track.ends[0]);
    ctx.lineTo(...track.ends[1]);
  }
  ctx.stroke();
  ctx.lineCap = "butt";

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
  const strokeRail = (connections: Path2D) => {
    ctx.lineCap = "round";
    ctx.stroke(connections);
    ctx.lineCap = "butt";
    ctx.stroke(stubs);
  };
  ctx.strokeStyle = "#2b2b2b";
  ctx.lineWidth = 0.24;
  strokeRail(rail);
  ctx.strokeStyle = "#a9a497";
  ctx.lineWidth = 0.1;
  strokeRail(inner);
  ctx.strokeStyle = "#2b2b2b";
  ctx.lineWidth = 0.1;
  ctx.stroke(stops);

  // Markers: a dot in the marker's colour on the centre of its track.
  ctx.strokeStyle = "#2b2b2b";
  ctx.lineWidth = 0.03;
  for (const { at, color } of view.markers) {
    ctx.beginPath();
    ctx.arc(at[0], at[1], 0.1, 0, 2 * Math.PI);
    ctx.fillStyle = MARKER_COLORS[color] ?? MARKER_COLORS.None;
    ctx.fill();
    ctx.stroke();
  }

  for (const train of view.trains) drawHomeTrain(ctx, train);

  // What the gesture in progress can do next: on each slot whose crossing
  // takes it on, a triangle pointing the way across. Each is a progress bar:
  // faint, and filled from its base as far as the pointer has come toward
  // crossing there.
  if (highlight.guides) {
    const size = 16 * pixel;
    for (const { at, toward, progress } of highlight.guides.exits) {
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
