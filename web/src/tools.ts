import type { Session } from "./session";
import type {
  BlockID,
  CellID,
  DirectedTrackID,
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
    if (!gesture) return markEnd(this.hovered, this.open(this.hovered?.track));
    const { start, crossed, at, joined, laid } = gesture;
    // The ways on from the pointer's cell mark that cell; the cells
    // themselves are not washed while a gesture lasts.
    const guides = this.session.strokeGuides(
      at,
      crossed[crossed.length - 1] ?? null,
    );
    // The track the stroke starts from shows until it lays its first track,
    // and the track a release would run into while the pointer is on it.
    const from = laid ? null : this.open(start.track);
    const tracks = [from, joined].filter((track) => track !== null);
    return { cells: [], tracks, guides };
  }

  /**
   * The track if a stroke can connect to it: not one between the two
   * endpoint tracks of a block, whose ends both lie inside the section.
   */
  private open(track: TrackID | null | undefined): TrackID | null {
    if (track == null) return null;
    const enclosed = this.session
      .view()
      .blocks.some((block) => block.tracks.slice(1, -1).includes(track));
    return enclosed ? null : track;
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

/** What is selected: a section of track, or a block. */
export type Selection =
  | { kind: "section"; section: DirectedTrackID[] }
  | { kind: "block"; block: BlockID };

/**
 * Tap or drag along track to select. A drag selects the section between the
 * track it started on and the track under the pointer, in that order. A tap
 * selects the block the track under it belongs to, or that track alone if it
 * belongs to none, and a tap on no track selects nothing. The selection
 * stays until the next one; what is done with it is up to the buttons.
 */
export class SelectTool implements Tool {
  private hovered: TrackID | null = null;
  private selected: Selection | null = null;
  private gesture: { start: TrackID | null; dragged: boolean } | null = null;

  constructor(private session: Session) {}

  /** The selection, or `null` once the layout no longer has what it names. */
  selection(): Selection | null {
    const selected = this.selected;
    if (!selected) return null;
    const view = this.session.view();
    if (selected.kind === "block") {
      return view.blocks.some((block) => block.id === selected.block)
        ? selected
        : null;
    }
    const tracks = new Set(view.tracks.map((track) => track.id));
    return selected.section.every(({ track }) => tracks.has(track))
      ? selected
      : null;
  }

  select(selection: Selection | null) {
    this.selected = selection;
  }

  hover(point: Point | null) {
    this.hovered = point && this.trackAt(point);
  }

  down(point: Point) {
    this.gesture = { start: this.trackAt(point), dragged: false };
  }

  move(point: Point) {
    const gesture = this.gesture;
    if (!gesture || gesture.start === null) return;
    const track = this.trackAt(point);
    // Off the track the selection stays as it was, and a pointer that has
    // not left the track it went down on is still a tap.
    if (track === null || (track === gesture.start && !gesture.dragged)) return;
    gesture.dragged = true;
    const section = this.session.sectionBetween(gesture.start, track);
    if (section) this.selected = { kind: "section", section };
  }

  up() {
    const gesture = this.gesture;
    this.gesture = null;
    if (!gesture || gesture.dragged) return;
    const track = gesture.start;
    if (track === null) {
      this.selected = null;
      return;
    }
    const block = this.session
      .view()
      .blocks.find((block) => block.tracks.includes(track));
    const section = this.session.sectionBetween(track, track);
    if (block) this.selected = { kind: "block", block: block.id };
    else if (section) this.selected = { kind: "section", section };
  }

  cancel() {
    this.gesture = null;
  }

  highlight(): Highlight {
    const selection = this.selection();
    const tracks =
      selection?.kind === "section"
        ? selection.section.map(({ track }) => track)
        : (this.session
            .view()
            .blocks.find((block) => block.id === selection?.block)?.tracks ??
          []);
    const hovered = this.gesture === null ? this.hovered : null;
    return { cells: [], tracks: hovered ? [...tracks, hovered] : tracks };
  }

  /** The track under a point, or failing that the one nearest it. */
  private trackAt(point: Point): TrackID | null {
    return (
      this.session.gestureEnd(point).track ??
      this.session.nearestTrack(point, 0.4)
    );
  }
}
