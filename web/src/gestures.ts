import { putAt, goHome, trainDrag } from "./actions";
import type {
  Effect,
  Gesture,
  Highlight,
  Interaction,
  Kind,
  Overlay,
  PickRequest,
  Pointer,
  Pointing,
  TrainHandle,
} from "./interaction";
import { CANDIDATE_RIM } from "./canvas";
import { kindOf, marked, same, subjectOf } from "./interaction";
import type { Session } from "./session";
import type {
  BlockID,
  CellID,
  Handle,
  LayoutCommand,
  Point,
  Selection,
  SlotID,
  StrokeStart,
  Subject,
  TrackID,
  TrainID,
} from "./types";

/** The command that lays runs of tracks. */
function asCommand(runs: TrackID[][]): LayoutCommand | null {
  if (runs.length === 0) return null;
  if (runs.length === 1) return { AddTracks: runs[0] };
  return { Batch: runs.map((run) => ({ AddTracks: run })) };
}

/** Subjects as what a gesture under way works with. */
const engaged = (subjects: Subject[]): Highlight[] =>
  subjects.map((subject) => ({ subject, role: "engaged" }));

/** What a gesture is begun with: the state it acts on, and where it began. */
type Begun = {
  session: Session;
  interaction: Interaction;
  /** Where the pointer went down. */
  at: Pointer;
  /** The pick stack there. */
  stack: Handle[];
};

/**
 * Lays track. The pointer picks every slot whose cell side it crosses, and
 * every two picks in one cell lay a track, so the cell the drag ends in gets
 * none of its own. A stroke that starts from a track and leaves by one of
 * its ends continues from that track, and one released on an existing track
 * it entered by one of its ends runs into it.
 *
 * Nothing is selected while the stroke lasts, and the last track it laid is
 * selected after it. One that lays nothing leaves the selection as it was.
 */
class StrokeGesture implements Gesture {
  private crossed: SlotID[];
  private end: StrokeStart["from"];
  private at: Point;
  /** The existing track a release here would run into, if any. */
  private joined: TrackID | null = null;
  /** The last track of the stroke so far, which it goes on from. */
  private head: TrackID | null = null;
  /** Whether the stroke lays a track that was not there before. */
  private laid = false;
  /** The command last previewed, to preview only what is new. */
  private previewed = "null";
  /** The selection as it was. */
  private before: Selection | null;

  constructor(
    private session: Session,
    private interaction: Interaction,
    private start: StrokeStart,
    at: Point,
  ) {
    this.crossed = [...start.crossed];
    this.end = start.from;
    this.at = at;
    this.before = interaction.selection();
    interaction.select(null);
  }

  move({ point }: Pointer) {
    this.crossed.push(...this.session.slotsCrossed(this.at, point));
    this.at = point;
    // Tracks this stroke has laid count as under the pointer too, so a
    // stroke can run into itself.
    this.end = this.session.gestureEnd(point, true);
    // The preview leaves out running into the track under the pointer: that
    // happens on release, and until then the track is only marked.
    const command = this.command(false);
    // The stroke goes on from its last track, at the slot it crossed last.
    const slot = this.crossed[this.crossed.length - 1];
    const open = this.head && slot ? { track: this.head, slot } : null;
    const key = JSON.stringify([command, open]);
    if (key === this.previewed) return;
    this.previewed = key;
    this.session.setPreview(command, open);
  }

  up() {
    const command = this.command(true);
    const head = this.head;
    this.session.setPreview(null);
    if (!command) return this.interaction.select(this.before);
    const select = head === null ? undefined : () => track(head);
    void this.interaction.perform({ command, select });
  }

  cancel() {
    this.session.setPreview(null);
    this.interaction.select(this.before);
  }

  /**
   * The track the stroke starts from, until it lays its first; the track a
   * release would run into, while the pointer is on it; and the cells it
   * works in: the one it started in, where it started on no track, until
   * it lays its first, and the one the pointer is in, where it is on no
   * track to run into.
   */
  highlights(): Highlight[] {
    const { from } = this.start;
    const subjects: Subject[] = [];
    if (!this.laid) subjects.push(from.track ? { Track: from.track } : { Cell: from.cell });
    subjects.push(this.joined ? { Track: this.joined } : { Cell: this.end.cell });
    return engaged(subjects);
  }

  /** The ways on from the pointer's cell. */
  overlay(): Overlay {
    const entered = this.crossed[this.crossed.length - 1] ?? null;
    return { guides: this.session.strokeGuides(this.at, entered) };
  }

  /** The stroke so far as a command, as a release now would make it. */
  private command(released: boolean): LayoutCommand | null {
    const { from } = this.start;
    const whole = this.session.stroke(from, this.crossed, this.end);
    const bare = this.session.stroke(from, this.crossed, { ...this.end, track: null });
    // The track under the pointer is one to run into only if a release
    // would change something: not when there is nothing to connect it to,
    // and not when it is connected already.
    const joins = this.session.differ(asCommand(whole.runs), asCommand(bare.runs));
    this.joined = joins ? whole.joined : null;
    this.head = bare.runs[bare.runs.length - 1]?.at(-1) ?? null;
    const { runs, continued } = released ? whole : bare;
    this.laid = runs.flat().some((track) => track !== continued);
    return asCommand(runs);
  }
}

/** The selection of one track. */
const track = (id: TrackID): Selection => ({ Subject: { Track: id } });

const distance = (a: Point, b: Point) => Math.hypot(b[0] - a[0], b[1] - a[1]);

/** The first track in a pick stack, whatever lies above it. */
function trackIn(stack: Handle[]): TrackID | null {
  for (const handle of stack) if ("Track" in handle) return handle.Track;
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
function setsOut(session: Session, id: TrainID, by: TrainHandle): Heading | null {
  if (by === "HomeRing") {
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
function arrives(session: Session, over: Handle): { at: Point; way: Point | null } | null {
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
  over: Handle,
  by: TrainHandle,
): { line: Point[]; sensor: boolean } | null {
  if (by === "HomeRing") return null;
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
  by: TrainHandle,
  from: Point,
  out: Point | null,
  over: Handle | null,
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
      stands: (over && standsIn(session, over, by)) || null,
    },
  };
}

/**
 * The candidate a pointer is on, of `candidates` in handle order from the
 * bottom. A candidate is reached on its rim as well as on its shape, and
 * where several are reached the topmost kind is taken, as the rims are
 * drawn: a marker's rim lies on the block the marker is in, and a press on
 * it chooses the marker. Of one kind it is the first in the pick stack.
 */
function candidateOver(
  session: Session,
  candidates: Handle[],
  { point, tolerance }: Pointer,
): Handle | null {
  const place = (handle: Handle) =>
    candidates.findIndex((other) => same(handle, other));
  const reached = session
    .pick(point, Math.max(tolerance, CANDIDATE_RIM))
    .filter((handle) => place(handle) >= 0);
  if (reached.length === 0) return null;
  const top = reached.reduce((a, b) => (place(b) > place(a) ? b : a));
  return reached.find((handle) => kindOf(handle) === kindOf(top)) ?? null;
}

/**
 * Carries a train, and answers the pick request of dragging it as it is let
 * go: on a candidate that candidate is chosen, anywhere else nothing is.
 */
class CarryGesture implements Gesture {
  /** Where the train sets out from, as it was when the drag began. */
  private from: Heading | null;
  private candidates: Handle[];
  /** The candidate a release would choose. */
  private over: Handle | null = null;
  private at: Point;

  constructor(
    private session: Session,
    private interaction: Interaction,
    private id: TrainID,
    /** The handle the train is dragged by. */
    private by: TrainHandle,
    private pick: PickRequest,
    private start: Point,
  ) {
    this.from = setsOut(session, id, by);
    this.candidates = interaction.candidates(pick);
    this.at = start;
  }

  move(at: Pointer) {
    this.at = at.point;
    const over = candidateOver(this.session, this.candidates, at);
    if (over ? this.over && same(over, this.over) : !this.over) return;
    this.over = over;
    const effect = over && this.pick.next(over);
    this.session.setPreview(effect && "command" in effect ? effect.command : null);
  }

  up() {
    this.session.setPreview(null);
    const effect = this.over && this.pick.next(this.over);
    if (effect) void this.interaction.perform(effect);
  }

  cancel() {
    this.session.setPreview(null);
  }

  highlights(): Highlight[] {
    return [
      ...this.candidates.map((handle) => marked(handle, "candidate")),
      { subject: { Train: this.id }, role: "hovered" },
      ...(this.over ? [marked(this.over, "hovered")] : []),
    ];
  }

  overlay(): Overlay {
    return linkOf(
      this.session,
      this.id,
      this.by,
      this.from?.at ?? this.start,
      this.from?.way ?? null,
      this.over,
      this.at,
    );
  }
}

/**
 * Selects a set of tracks, and puts the selection back as it was if it is
 * cancelled: the section from the track the drag began on to the one under
 * the pointer, or with no track to begin on every track inside the box the
 * drag spans.
 */
class SelectGesture implements Gesture {
  private before: Selection | null;
  private at: Point;

  constructor(
    private session: Session,
    private interaction: Interaction,
    private start: Point,
    /** The track the drag began on, if it began on one. */
    private from: TrackID | null,
  ) {
    this.before = interaction.selection();
    this.at = start;
  }

  move({ point, tolerance }: Pointer) {
    this.at = point;
    if (this.from === null) {
      const tracks = this.session.tracksInBox(this.start, point);
      this.interaction.select(tracks.length ? { Tracks: tracks } : null);
      return;
    }
    // Off the track the selection stays as it was.
    const to = trackIn(this.session.pick(point, tolerance));
    const section = to && this.session.sectionBetween(this.from, to);
    if (section) {
      this.interaction.select({ Tracks: section.map(({ track }) => track) });
    }
  }

  up() {}

  cancel() {
    this.interaction.select(this.before);
  }

  highlights(): Highlight[] {
    return [];
  }

  overlay(): Overlay {
    return this.from === null ? { box: [this.start, this.at] } : {};
  }
}

/**
 * What a kind of canvas handle gives for a tap and for a drag. A kind that
 * says nothing of a tap selects its subject, and one that says nothing of a
 * drag leaves the drag to select tracks.
 */
type HandleKind = {
  /**
   * What a tap gives: an effect, `null` for nothing at all, or `"through"`
   * where the tap goes to the handle beneath.
   */
  tap?: (handle: Handle, session: Session) => Effect | null | "through";
  /** The gesture a drag from the handle begins, if it begins one. */
  drag?: (handle: Handle, begun: Begun) => Gesture | null;
};

/** A stroke from the handle, in edit mode: drawing is for there. */
function stroke(handle: Handle, { session, interaction, at }: Begun): Gesture | null {
  const start = session.inControl ? null : session.strokeStart(handle);
  return start && new StrokeGesture(session, interaction, start, at.point);
}

/** A train carried by the handle, where there is somewhere to take it. */
function carry(handle: Handle, { session, interaction, at }: Begun): Gesture | null {
  const [id, by]: [TrainID, TrainHandle] | [null, null] =
    "Symbol" in handle
      ? [handle.Symbol, "Symbol"]
      : "HomeRing" in handle
        ? [handle.HomeRing, "HomeRing"]
        : [null, null];
  const pick = id !== null ? trainDrag(session, id, by) : null;
  return id !== null && pick
    ? new CarryGesture(session, interaction, id, by, pick, at.point)
    : null;
}

/** A grip is for dragging: a tap on it is a tap on what lies under it. */
const grip: HandleKind = { tap: () => "through", drag: stroke };

const handleKinds: Partial<Record<Kind, HandleKind>> = {
  OpenEnd: { drag: stroke },
  TrackGrip: grip,
  SlotGrip: grip,
  Symbol: { drag: carry },
  HomeRing: {
    // A train's home ring is a button: it sends the train home while control
    // runs and puts it there in edit mode. It selects nothing, also where
    // the train is at home already: the symbol is what selects a train.
    tap: (handle, session) =>
      "HomeRing" in handle ? goHome(session, handle.HomeRing) : null,
    drag: carry,
  },
};

/**
 * Gives every press on the canvas to the handle it lands on: a tap gives
 * what the kind of the top handle of the pick stack gives for a tap, for
 * most the selection of its subject, and a drag begins the gesture that
 * kind gives for a drag. A drag from a kind that gives none selects tracks.
 *
 * A tap on nothing selects the cell there in edit mode, or nothing if that
 * cell is selected, and clears the selection while control runs.
 */
export class HandleGestures implements Pointing {
  private hovered: Handle | null = null;
  private press: {
    at: Pointer;
    stack: Handle[];
    /** The gesture, once the pointer has moved off where it went down. */
    gesture: Gesture | null;
  } | null = null;

  constructor(
    private session: Session,
    private interaction: Interaction,
  ) {}

  hover(at: Pointer | null) {
    this.hovered = (at && this.interaction.pick(at)[0]) ?? null;
  }

  down(at: Pointer) {
    this.press = { at, stack: this.interaction.pick(at), gesture: null };
  }

  move(at: Pointer) {
    const press = this.press;
    if (!press) return;
    // A pointer that has stayed where it went down is still a tap.
    if (!press.gesture && distance(press.at.point, at.point) <= at.tolerance) return;
    press.gesture ??= this.begin(press.at, press.stack);
    press.gesture.move(at);
  }

  /** The gesture a drag begins that went down at `at`, on `stack`. */
  private begin(at: Pointer, stack: Handle[]): Gesture {
    const { session, interaction } = this;
    const top = stack[0];
    const own = top && handleKinds[kindOf(top)]?.drag?.(top, { session, interaction, at, stack });
    return own || new SelectGesture(session, interaction, at.point, trackIn(stack));
  }

  up() {
    const press = this.press;
    this.press = null;
    if (!press) return;
    if (press.gesture) return press.gesture.up();
    this.hovered = press.stack[0] ?? null;
    for (const handle of press.stack) {
      const tap = handleKinds[kindOf(handle)]?.tap;
      if (!tap) return this.interaction.select({ Subject: subjectOf(handle) });
      const effect = tap(handle, this.session);
      if (effect === "through") continue;
      if (effect) void this.interaction.perform(effect);
      return;
    }
    if (this.session.inControl) return this.interaction.select(null);
    // On nothing: the cell there, or nothing if that cell is selected.
    const cell: CellID = this.session.gestureEnd(press.at.point).cell;
    const selection = this.interaction.selection();
    const selected =
      selection && "Subject" in selection && same(selection.Subject, { Cell: cell });
    this.interaction.select(selected ? null : { Subject: { Cell: cell } });
  }

  cancel() {
    this.press?.gesture?.cancel();
    this.press = null;
  }

  highlights(): Highlight[] {
    if (this.press?.gesture) return this.press.gesture.highlights();
    // A grip shows as it is: pointing at it marks nothing.
    const hovered = this.press === null ? this.hovered : null;
    return hovered && handleKinds[kindOf(hovered)] !== grip
      ? [marked(hovered, "hovered")]
      : [];
  }

  overlay(): Overlay {
    return this.press?.gesture?.overlay() ?? {};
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
export class PickAnswer implements Pointing {
  private hovered: Handle | null = null;
  private pressed: Handle | null | undefined = undefined;
  /** Where the pointer is, while it is over the canvas. */
  private at: Point | null = null;
  /** Where the train the request moves sets out from, as it began. */
  private from: Heading | null;

  constructor(
    private session: Session,
    private candidates: Handle[],
    private chosen: (handle: Handle | null) => void,
    /** The command choosing a candidate gives, if it gives one at once. */
    private commandOf: (handle: Handle) => LayoutCommand | null,
    /** The train the request moves, and the handle it moves it by. */
    private carries: { train: TrainID; by: TrainHandle } | null,
  ) {
    this.from = carries && setsOut(session, carries.train, carries.by);
  }

  /**
  /** The candidate at the pointer. */
  private candidateAt(at: Pointer): Handle | null {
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
        ? [{ subject: { Train: this.carries.train }, role: "hovered" as const }]
        : []),
      ...(this.hovered ? [marked(this.hovered, "hovered")] : []),
    ];
  }

  overlay(): Overlay {
    if (!this.carries || !this.from || !this.at) return {};
    const { train, by } = this.carries;
    return linkOf(
      this.session,
      train,
      by,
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
export class PlaceAnswer implements Pointing {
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
