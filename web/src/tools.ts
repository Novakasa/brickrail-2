import { putAt, goHome, trainDrag, trainPart } from "./actions";
import type {
  Highlight,
  Interaction,
  Overlay,
  PickRequest,
  Pointer,
  Tool,
} from "./interaction";
import { CANDIDATE_RIM } from "./canvas";
import { kindOf, same } from "./interaction";
import type { Session } from "./session";
import type {
  BlockID,
  Element,
  GestureEnd,
  LayoutCommand,
  Point,
  Selection,
  SlotID,
  TrackID,
  TrainID,
} from "./types";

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

  hover(at: Pointer | null) {
    this.hovered = at && this.session.gestureEnd(at.point);
  }

  down({ point }: Pointer) {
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

  move({ point }: Pointer) {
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

  highlights(): Highlight[] {
    const gesture = this.gesture;
    // The track a stroke would go on from, where the pointer is on one.
    if (!gesture) return hovered([this.open(this.hovered?.track)]);
    // The track the stroke starts from shows until it lays its first track,
    // and the track a release would run into while the pointer is on it.
    const from = gesture.laid ? null : this.open(gesture.start.track);
    return hovered([from, gesture.joined]);
  }

  overlay(): Overlay {
    const gesture = this.gesture;
    if (!gesture) {
      // The cell a stroke would start in, where the pointer is on no track.
      const end = this.hovered;
      return end && !this.open(end.track) ? { cells: [end.cell] } : {};
    }
    // The ways on from the pointer's cell mark that cell; the cells
    // themselves are not washed while a gesture lasts.
    const { crossed, at } = gesture;
    return {
      guides: this.session.strokeGuides(at, crossed[crossed.length - 1] ?? null),
    };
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

/** Tracks as hovered elements, those that are `null` left out. */
function hovered(tracks: (TrackID | null | undefined)[]): Highlight[] {
  return tracks
    .filter((track) => track != null)
    .map((track) => ({ element: { Track: track }, role: "hovered" }));
}

const distance = (a: Point, b: Point) => Math.hypot(b[0] - a[0], b[1] - a[1]);

/** The first track in a pick stack, whatever lies above it. */
function trackIn(stack: Element[]): TrackID | null {
  for (const element of stack) if ("Track" in element) return element.Track;
  return null;
}

/**
 * A place on the rail and the way a train's front points there, a unit
 * vector: from the train toward its sensor.
 */
type Heading = { at: Point; way: Point };

/**
 * An end of a block as a train stands with its sensor there: the endpoint
 * marker the sensor stops on, marker A on the first track of the section or
 * B on the last, and the way the train's front points, out of the block.
 */
function blockEnd(session: Session, id: BlockID, end: "A" | "B"): Heading | null {
  const view = session.view();
  const tracks = view.blocks.find((block) => block.id === id)?.tracks;
  if (!tracks || tracks.length < 2) return null;
  const [last, before] = end === "B" ? tracks.slice(-2).reverse() : tracks;
  const track = view.tracks.find((one) => one.id === last);
  const inner = view.tracks.find((one) => one.id === before);
  if (!track || !inner) return null;
  // Along the track's chord, away from the track before it.
  const [[ax, ay], [bx, by]] = track.ends;
  const length = Math.hypot(bx - ax, by - ay);
  const out =
    (bx - ax) * (track.centre[0] - inner.centre[0]) +
      (by - ay) * (track.centre[1] - inner.centre[1]) >
    0
      ? 1
      : -1;
  return {
    at: track.centre,
    way: [(out * (bx - ax)) / length, (out * (by - ay)) / length],
  };
}

/**
 * Where a dragged train sets out from: the end of its home block it stands
 * at where the drag moves its home, and otherwise the marker its sensor
 * passed last; and the way its front points there. The sensor is marked past
 * the marker the way the train travels, which is the way its front points if
 * it faces forward and the opposite if it faces backward.
 */
function setsOut(session: Session, id: TrainID, part: "home" | "symbol"): Heading | null {
  if (part === "home") {
    const home = session.trains().get(id)?.home;
    return home
      ? blockEnd(session, home.block, home.direction === "Aligned" ? "B" : "A")
      : null;
  }
  const train = session.placed().find((one) => one.id === id);
  if (!train?.passed || !train.sensor) return null;
  const [dx, dy] = [train.sensor[0] - train.passed[0], train.sensor[1] - train.passed[1]];
  const front =
    (train.position.facing === "Forward" ? 1 : -1) / Math.hypot(dx, dy);
  return { at: train.passed, way: [dx * front, dy * front] };
}

/** The middle of a block, along its tracks. */
function blockMiddle(session: Session, id: BlockID): Point | null {
  const view = session.view();
  const tracks = view.blocks.find((block) => block.id === id)?.tracks ?? [];
  const centre = (at: number) =>
    view.tracks.find((one) => one.id === tracks[at])?.centre;
  const [a, b] = [
    centre(Math.floor((tracks.length - 1) / 2)),
    centre(Math.ceil((tracks.length - 1) / 2)),
  ];
  return a && b ? [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] : null;
}

/**
 * Where a train dragged onto a candidate comes to stand. A marker is the
 * endpoint marker its sensor stops past, facing out of the block. A block,
 * which a train is sent to either way round, is its middle, with no way for
 * the front to point.
 */
function arrives(session: Session, over: Element): { at: Point; way: Point | null } | null {
  if ("Marker" in over) {
    for (const { id: block, tracks } of session.view().blocks) {
      if (tracks[0] === over.Marker) return blockEnd(session, block, "A");
      if (tracks[tracks.length - 1] === over.Marker) {
        return blockEnd(session, block, "B");
      }
    }
    return null;
  }
  if (!("Block" in over)) return null;
  const at = blockMiddle(session, over.Block);
  return at && { at, way: null };
}

/**
 * A train's symbol as it would lie in the panel of the block it is dragged
 * to, where the drag moves the train and not its home. Over an endpoint
 * marker the sensor is toward that end of the block. Over a block, which a
 * train is sent to either way round, no sensor shows.
 */
function standsIn(
  session: Session,
  over: Element,
  part: "home" | "symbol",
): { line: Point[]; sensor: boolean } | null {
  if (part === "home") return null;
  const blocks = session.view().blocks;
  if ("Block" in over) {
    const line = blocks.find((block) => block.id === over.Block)?.symbol;
    return line ? { line, sensor: false } : null;
  }
  const at = putAt(session, over);
  const line = at && blocks.find((block) => block.id === at.block)?.symbol;
  if (!at || !line) return null;
  // The sensor is toward the last track of the section travelling with it
  // facing forward or against it facing backward, and toward the first the
  // other two ways: the line runs from the first.
  const last = (at.direction === "Aligned") === (at.facing === "Forward");
  return { line: last ? [...line].reverse() : line, sensor: true };
}

/**
 * What shows of a train being moved to somewhere on the canvas, by a drag
 * or by a pick request: the link from where it sets out to the candidate it
 * is over, or else to the pointer, and its symbol where it would stand.
 */
function linkOf(
  session: Session,
  id: TrainID,
  part: "home" | "symbol",
  from: Point,
  out: Point | null,
  over: Element | null,
  pointer: Point,
): Overlay {
  const to = over && arrives(session, over);
  return {
    link: {
      train: id,
      from,
      out,
      to: to?.at ?? pointer,
      in: to?.way ?? null,
      stands: (over && standsIn(session, over, part)) || null,
    },
  };
}

/**
 * The candidate a pointer is on, of `candidates` in element order from the
 * bottom. A candidate is reached on its rim as well as on its shape, and
 * where several are reached the topmost kind is taken, as the rims are
 * drawn: a marker's rim lies on the block the marker is in, and a press on
 * it chooses the marker. Of one kind it is the first in the pick stack.
 */
function candidateOver(
  session: Session,
  candidates: Element[],
  { point, tolerance }: Pointer,
): Element | null {
  const place = (element: Element) =>
    candidates.findIndex((other) => same(element, other));
  const reached = session
    .pick(point, Math.max(tolerance, CANDIDATE_RIM))
    .filter((element) => place(element) >= 0);
  if (reached.length === 0) return null;
  const top = reached.reduce((a, b) => (place(b) > place(a) ? b : a));
  return reached.find((element) => kindOf(element) === kindOf(top)) ?? null;
}

/** A train a drag carries, and the pick request the drag answers. */
type Carried = {
  train: Element;
  id: TrainID;
  /** The handle the train is dragged by. */
  part: "home" | "symbol";
  /** Where the train sets out from, as it was when the drag began. */
  from: Heading | null;
  pick: PickRequest;
  candidates: Element[];
  /** The candidate a release would choose. */
  over: Element | null;
};

/**
 * Tap or drag to select. A tap selects the top of the pick stack, and a tap
 * on nothing clears the selection. A drag that starts on a track selects the
 * tracks from that one to the one under the pointer; one that starts where
 * there is no track selects every track inside the box it spans. The
 * selection itself belongs to the interaction state, not to this tool.
 *
 * A drag that starts on a train carries it instead, and answers the pick
 * request of dragging that train as it is let go: on a candidate that
 * candidate is chosen, anywhere else nothing is.
 */
export class SelectTool implements Tool {
  private hovered: Element | null = null;
  private gesture: {
    start: Point;
    stack: Element[];
    track: TrackID | null;
    at: Point;
    dragged: boolean;
    /** The selection as it was, for a cancelled drag to go back to. */
    before: Selection | null;
    /** The train being dragged, once the drag has begun on one. */
    carried: Carried | null;
  } | null = null;

  constructor(
    private session: Session,
    private interaction: Interaction,
  ) {}

  hover(at: Pointer | null) {
    this.hovered = (at && this.session.pick(at.point, at.tolerance)[0]) ?? null;
  }

  down({ point, tolerance }: Pointer) {
    const stack = this.session.pick(point, tolerance);
    this.gesture = {
      start: point,
      stack,
      track: trackIn(stack),
      at: point,
      dragged: false,
      before: this.interaction.selection(),
      carried: null,
    };
  }

  /** Follows the pointer with the train a drag carries. */
  private carry(carried: Carried, at: Pointer) {
    const over = candidateOver(this.session, carried.candidates, at);
    if (over ? carried.over && same(over, carried.over) : !carried.over) return;
    carried.over = over;
    const effect = over && carried.pick.next(over);
    this.session.setPreview(effect && "command" in effect ? effect.command : null);
  }

  move({ point, tolerance }: Pointer) {
    const gesture = this.gesture;
    if (!gesture) return;
    gesture.at = point;
    // A pointer that has stayed where it went down is still a tap.
    if (!gesture.dragged && distance(gesture.start, point) <= tolerance) return;
    if (!gesture.dragged) {
      const top = gesture.stack[0];
      const part =
        top && "Train" in top ? trainPart(this.session, top.Train, gesture.start) : null;
      const pick = top && "Train" in top && part ? trainDrag(this.session, top.Train, part) : null;
      if (top && "Train" in top && part && pick) {
        const candidates = this.interaction.candidates(pick);
        gesture.carried = {
          train: top,
          id: top.Train,
          part,
          from: setsOut(this.session, top.Train, part),
          pick,
          candidates,
          over: null,
        };
      }
    }
    gesture.dragged = true;
    if (gesture.carried) {
      this.carry(gesture.carried, { point, tolerance });
      return;
    }
    if (gesture.track === null) {
      const tracks = this.session.tracksInBox(gesture.start, point);
      this.interaction.select(tracks.length ? { Tracks: tracks } : null);
      return;
    }
    // Off the track the selection stays as it was.
    const track = trackIn(this.session.pick(point, tolerance));
    const section = track && this.session.sectionBetween(gesture.track, track);
    if (section) {
      this.interaction.select({ Tracks: section.map(({ track }) => track) });
    }
  }

  up() {
    const gesture = this.gesture;
    this.gesture = null;
    if (gesture?.carried) {
      const { pick, over } = gesture.carried;
      this.session.setPreview(null);
      const effect = over && pick.next(over);
      if (effect) void this.interaction.perform(effect);
      return;
    }
    if (!gesture || gesture.dragged) return;
    const top = gesture.stack[0];
    this.hovered = top ?? null;
    // A train's home ring is a button: it sends the train home while control
    // runs and puts it there in edit mode. It selects nothing, also where
    // the train is at home already: the symbol is what selects a train.
    if (top && "Train" in top && trainPart(this.session, top.Train, gesture.start) === "home") {
      const home = goHome(this.session, top.Train);
      if (home) void this.interaction.perform(home);
      return;
    }
    this.interaction.select(top ? { Element: top } : null);
  }

  cancel() {
    const gesture = this.gesture;
    this.gesture = null;
    if (gesture?.carried) this.session.setPreview(null);
    else if (gesture?.dragged) this.interaction.select(gesture.before);
  }

  highlights(): Highlight[] {
    const carried = this.gesture?.carried;
    if (carried) {
      return [
        ...carried.candidates.map((element) => ({ element, role: "candidate" as const })),
        { element: carried.train, role: "hovered" },
        ...(carried.over ? [{ element: carried.over, role: "hovered" as const }] : []),
      ];
    }
    const hovered = this.gesture === null ? this.hovered : null;
    return hovered ? [{ element: hovered, role: "hovered" }] : [];
  }

  overlay(): Overlay {
    const gesture = this.gesture;
    if (gesture?.carried) {
      const { id, part, from, over } = gesture.carried;
      return linkOf(
        this.session,
        id,
        part,
        from?.at ?? gesture.start,
        from?.way ?? null,
        over,
        gesture.at,
      );
    }
    const boxing = gesture?.dragged && gesture.track === null;
    return boxing ? { box: [gesture.start, gesture.at] } : {};
  }
}

/**
 * Answers a pick request: a press on a candidate chooses it, and a press
 * anywhere else ends the request with nothing chosen. Hover is the candidate
 * a press would choose, and with it goes the preview of the command that
 * choosing it gives. A request that moves a train shows what dragging the
 * train there shows: the train marked, the link from where it sets out to
 * the pointer or the candidate under it, and its symbol where it would
 * stand.
 */
export class RequestTool implements Tool {
  private hovered: Element | null = null;
  private pressed: Element | null | undefined = undefined;
  /** Where the pointer is, while it is over the canvas. */
  private at: Point | null = null;
  /** Where the train the request moves sets out from, as it began. */
  private from: Heading | null;

  constructor(
    private session: Session,
    private candidates: Element[],
    private chosen: (element: Element | null) => void,
    /** The command choosing a candidate gives, if it gives one at once. */
    private commandOf: (element: Element) => LayoutCommand | null,
    /** The train the request moves, and the handle it moves it by. */
    private carries: { train: TrainID; part: "home" | "symbol" } | null,
  ) {
    this.from = carries && setsOut(session, carries.train, carries.part);
  }

  /**
  /** The candidate at the pointer. */
  private candidateAt(at: Pointer): Element | null {
    return candidateOver(this.session, this.candidates, at);
  }

  hover(at: Pointer | null) {
    this.at = at?.point ?? null;
    const hovered = at && this.candidateAt(at);
    const was = this.hovered;
    this.hovered = hovered;
    if (hovered ? was && same(hovered, was) : !was) return;
    this.session.setPreview(hovered && this.commandOf(hovered));
  }

  down(at: Pointer) {
    this.at = at.point;
    this.pressed = this.candidateAt(at);
  }

  move() {}

  up() {
    const pressed = this.pressed;
    this.pressed = undefined;
    if (pressed !== undefined) this.chosen(pressed);
  }

  cancel() {
    this.pressed = undefined;
  }

  highlights(): Highlight[] {
    return [
      ...(this.carries
        ? [{ element: { Train: this.carries.train }, role: "hovered" as const }]
        : []),
      ...(this.hovered ? [{ element: this.hovered, role: "hovered" as const }] : []),
    ];
  }

  overlay(): Overlay {
    if (!this.carries || !this.from || !this.at) return {};
    const { train, part } = this.carries;
    return linkOf(
      this.session,
      train,
      part,
      this.from.at,
      this.from.way,
      this.hovered,
      this.at,
    );
  }
}

/**
 * Answers a place request. The pointer carries the edit by the hold nearest
 * to where it first shows: that hold is the anchor, and the edit is
 * previewed as many whole cells on as the pointer is from there. A pointer
 * that shows on what it moves thus moves it from where it is, and one that
 * shows far off brings it over. A press drops it where it is previewed, a touch
 * by dragging and lifting. A press that has carried it nowhere ends the
 * request, and one where the edit would be rejected leaves it standing.
 */
export class PlaceTool implements Tool {
  private anchor: Point | null = null;
  private by: [number, number] = [0, 0];
  private pressed = false;
  /** Whether the pointer has left the canvas, so that nothing is previewed. */
  private away = false;

  constructor(
    private session: Session,
    private holds: Point[],
    /** The command that many cells east and north, if there is one. */
    private commandOf: (dx: number, dy: number) => LayoutCommand | null,
    private placed: (at: [number, number] | null) => void,
  ) {}

  private carry({ point }: Pointer) {
    this.anchor ??= this.holds.reduce(
      (nearest, hold) =>
        distance(hold, point) < distance(nearest, point) ? hold : nearest,
      this.holds[0] ?? point,
    );
    const by: [number, number] = [
      Math.round(point[0] - this.anchor[0]),
      Math.round(point[1] - this.anchor[1]),
    ];
    if (by[0] === this.by[0] && by[1] === this.by[1]) return;
    this.by = by;
    this.show();
  }

  private command(): LayoutCommand | null {
    const [dx, dy] = this.by;
    return dx === 0 && dy === 0 ? null : this.commandOf(dx, dy);
  }

  private show() {
    this.session.setPreview(this.command());
  }

  hover(at: Pointer | null) {
    // Off the canvas the layout shows as it is; back on it, as carried.
    if (!at) {
      this.away = true;
      this.session.setPreview(null);
      return;
    }
    this.carry(at);
    if (this.away) this.show();
    this.away = false;
  }

  down(at: Pointer) {
    this.pressed = true;
    this.carry(at);
    this.show();
  }

  move(at: Pointer) {
    this.carry(at);
  }

  up() {
    if (!this.pressed) return;
    this.pressed = false;
    const command = this.command();
    if (!command) return this.placed(null);
    if (this.session.check(command) === null) this.placed(this.by);
  }

  cancel() {
    this.pressed = false;
  }

  highlights(): Highlight[] {
    return [];
  }

  overlay(): Overlay {
    return {};
  }
}
