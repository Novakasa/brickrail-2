import type { Session } from "./session";
import type {
  CellID,
  GestureEnd,
  LayoutCommand,
  Point,
  SlotID,
  StrokeGuides,
  TrackID,
} from "./types";

/**
 * What a tool wants marked on the canvas: what it would act on, and for a
 * gesture in progress what it can do next.
 */
export type Highlight = {
  cells: CellID[];
  tracks: TrackID[];
  guides?: StrokeGuides;
};

/**
 * A tool turns one pointer gesture into one layout command. Points are in
 * layout coordinates. These are experiments: expect them to be rewritten.
 */
export interface Tool {
  /** The pointer moves with no gesture going on, or has left for `null`. */
  hover(point: Point | null): void;
  down(point: Point): void;
  move(point: Point): void;
  up(): void;
  cancel(): void;
  highlight(): Highlight;
}

/**
 * Drag across cells. The pointer picks every slot whose cell side it crosses,
 * and every two picks in one cell lay a track, so the cells the drag starts
 * and ends in get none of their own. A drag that starts on an existing track
 * and leaves by one of its ends continues from that track, and one released
 * on an existing track it entered by one of its ends runs into it.
 */
export class DrawTool implements Tool {
  private hovered: GestureEnd | null = null;
  private gesture: {
    start: GestureEnd;
    crossed: SlotID[];
    end: GestureEnd;
    at: Point;
    /** The existing track a release here would run into, if any. */
    joined: TrackID | null;
    /** The last track of the stroke so far, which it goes on from. */
    head: TrackID | null;
    /** Whether the stroke lays a track that was not there before. */
    laid: boolean;
    /** The command last previewed, to preview only what is new. */
    previewed: string;
  } | null = null;

  constructor(private session: Session) {}

  hover(point: Point | null) {
    this.hovered = point && this.session.gestureEnd(point);
  }

  down(point: Point) {
    const start = this.session.gestureEnd(point);
    this.gesture = {
      start,
      crossed: [],
      end: start,
      at: point,
      joined: null,
      head: null,
      laid: false,
      previewed: "null",
    };
  }

  move(point: Point) {
    const gesture = this.gesture;
    if (!gesture) return;
    gesture.crossed.push(...this.session.slotsCrossed(gesture.at, point));
    gesture.at = point;
    // Tracks this stroke has laid count as under the pointer too, so a
    // stroke can run into itself.
    gesture.end = this.session.gestureEnd(point, true);
    // The preview leaves out running into the track under the pointer: that
    // happens on release, and until then the track is only highlighted.
    const command = this.command(false);
    // The stroke goes on from its last track, at the slot it crossed last.
    const slot = gesture.crossed[gesture.crossed.length - 1];
    const open = gesture.head && slot ? { track: gesture.head, slot } : null;
    const key = JSON.stringify([command, open]);
    if (key === gesture.previewed) return;
    gesture.previewed = key;
    this.session.setPreview(command, open);
  }

  up() {
    const command = this.command(true);
    this.hovered = this.gesture?.end ?? null;
    this.cancel();
    if (command) void this.session.command(command);
  }

  cancel() {
    this.gesture = null;
    this.session.setPreview(null);
  }

  highlight(): Highlight {
    const gesture = this.gesture;
    if (!gesture) return markEnd(this.hovered, this.hovered?.track ?? null);
    const { start, crossed, at, joined, laid } = gesture;
    // The ways on from the pointer's cell mark that cell; the cells
    // themselves are not washed while a gesture lasts.
    const guides = this.session.strokeGuides(
      at,
      crossed[crossed.length - 1] ?? null,
    );
    // The track the stroke starts from shows until it lays its first track,
    // and the track a release would run into while the pointer is on it.
    const from = laid ? null : start.track;
    const tracks = [from, joined].filter((track) => track !== null);
    return { cells: [], tracks, guides };
  }

  /** The stroke so far as a command, as a release now would make it. */
  private command(released: boolean): LayoutCommand | null {
    const gesture = this.gesture;
    if (!gesture) return null;
    const { start, crossed, end } = gesture;
    const whole = this.session.stroke(start, crossed, end);
    const bare = this.session.stroke(start, crossed, { ...end, track: null });
    // The track under the pointer is one to run into only if a release
    // would change something: not when there is nothing to connect it to,
    // and not when it is connected already.
    const joins = this.session.differ(asCommand(whole.runs), asCommand(bare.runs));
    gesture.joined = joins ? whole.joined : null;
    gesture.head = bare.runs[bare.runs.length - 1]?.at(-1) ?? null;
    const { runs, continued } = released ? whole : bare;
    gesture.laid = runs.flat().some((track) => track !== continued);
    return asCommand(runs);
  }
}

/** The command that lays runs of tracks. */
function asCommand(runs: TrackID[][]): LayoutCommand | null {
  if (runs.length === 0) return null;
  if (runs.length === 1) return { AddTracks: runs[0] };
  return { Batch: runs.map((run) => ({ AddTracks: run })) };
}

/** The mark for one end of a stroke: its track if given, its cell if not. */
function markEnd(end: GestureEnd | null, track: TrackID | null): Highlight {
  if (!end) return { cells: [], tracks: [] };
  return track ? { cells: [], tracks: [track] } : { cells: [end.cell], tracks: [] };
}

/** Drag over tracks to remove them. */
export class EraseTool implements Tool {
  private hovered: TrackID | null = null;
  private tracks: TrackID[] | null = null;

  constructor(private session: Session) {}

  hover(point: Point | null) {
    this.hovered = point && this.session.nearestTrack(point, 0.4);
  }

  down(point: Point) {
    this.tracks = [];
    this.move(point);
  }

  move(point: Point) {
    if (!this.tracks) return;
    const track = this.session.nearestTrack(point, 0.4);
    if (track === null || this.tracks.includes(track)) return;
    this.tracks.push(track);
    this.session.setPreview({ RemoveTracks: this.tracks });
  }

  up() {
    const tracks = this.tracks ?? [];
    this.hovered = null;
    this.cancel();
    if (tracks.length > 0) void this.session.command({ RemoveTracks: tracks });
  }

  cancel() {
    this.tracks = null;
    this.session.setPreview(null);
  }

  highlight(): Highlight {
    const hovered = this.tracks === null && this.hovered;
    return { cells: [], tracks: hovered ? [hovered] : [] };
  }
}
