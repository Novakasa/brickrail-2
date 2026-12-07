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

  // Chords, so that a track with no connection still shows.
  ctx.strokeStyle = "#b9b1a0";
  ctx.lineWidth = 2 * pixel;
  ctx.beginPath();
  for (const track of view.tracks) {
    ctx.moveTo(...track.ends[0]);
    ctx.lineTo(...track.ends[1]);
  }
  ctx.stroke();

  // Connections are the rail.
  ctx.strokeStyle = "#2b2b2b";
  ctx.lineWidth = 0.16;
  ctx.lineCap = "round";
  ctx.beginPath();
  for (const { shape } of view.connections) {
    if (!shape) continue;
    ctx.moveTo(...shape.from);
    if (shape.radius > 0) {
      ctx.arcTo(...shape.corner, ...shape.to, shape.radius);
    }
    ctx.lineTo(...shape.to);
  }
  ctx.stroke();

  ctx.fillStyle = "#2b2b2b";
  for (const track of view.tracks) {
    ctx.beginPath();
    ctx.arc(...track.centre, 0.07, 0, 2 * Math.PI);
    ctx.fill();
  }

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
