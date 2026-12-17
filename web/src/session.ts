import {
  LayoutMirror,
  StateMirror,
  slotsCrossed,
  stroke,
  strokeGuides,
  strokeStart,
} from "./wasm/brickrail_wasm";
import type { Host } from "./host";
import { t } from "./text";
import type {
  ControlCommand,
  ControlView,
  Definitions,
  DirectedTrackID,
  Handle,
  HandleDifference,
  HandleShape,
  Subject,
  GestureEnd,
  Input,
  LayoutChange,
  LayoutCommand,
  LayoutView,
  LogicalBlockID,
  Point,
  Listing,
  Opened,
  Rejection,
  Reply,
  Selection,
  SelectionContext,
  Result,
  SlotID,
  Stroke,
  StrokeStart,
  TrackEnd,
  StrokeGuides,
  TrackID,
  TrainControl,
  TrainData,
  TrainID,
  Update,
} from "./types";

/** Why a change to the track is not to be had while control runs. */
const CONTROL_RUNS: Rejection = t("reason.control_runs");

/**
 * The UI's side of a connection to a host: a layout mirror and, in control
 * mode, a state mirror, kept in step by the host's updates, the preview of
 * an edit in progress, and the geometry queries, all answered by the core.
 */
export class Session {
  /** The open layout's name in the host's layout store. */
  name = "";
  /** Whether the open layout differs from its saved copy. */
  dirty = false;
  canUndo = false;
  canRedo = false;
  /** The last rejection, for the UI to show. */
  rejection: Rejection | null = null;
  /** Counts the updates applied: what was asked of the layout or of control state before one may no longer hold. */
  version = 0;
  /** Called whenever what the UI shows may have changed. */
  onChange: () => void = () => {};
  /**
   * Called when the host has opened a layout, before anything shows it:
   * what the UI held of the layout before names nothing any more.
   */
  onOpened: () => void = () => {};

  private mirror!: LayoutMirror;
  private preview: LayoutMirror | null = null;
  /** Control state, in control mode. */
  private state: StateMirror | null = null;
  /** Persistent state as the host last had it, in its JSON. */
  private persistent = "{}";
  /**
   * The control state control would begin with, as the layout and
   * persistent state stand: what edit mode shows of the trains and the
   * switches. Derived when asked for, and anew after every update.
   */
  private resting: StateMirror | null = null;
  private cachedView: LayoutView | null = null;
  private cachedControl: ControlView | null = null;
  private cachedDifference: HandleDifference | null = null;
  private cachedDefinitions: Definitions | null = null;
  /** The track end the previewed edit may still go on from. */
  private open: TrackEnd | null = null;

  private constructor(private host: Host) {}

  static async connect(host: Host): Promise<Session> {
    let connected: Session | null = null;
    const pending: Update[][] = [];
    const session = new Session(host);
    const opened = await host.connect({
      updates: (updates) => {
        if (connected) connected.apply(updates);
        else pending.push(updates);
      },
      opened: (opened) => session.start(opened),
    });
    session.start(opened);
    pending.forEach((updates) => session.apply(updates));
    connected = session;
    return session;
  }

  /** Starts again from a layout the host opened. */
  private start({ name, snapshot }: Opened) {
    this.preview?.free();
    this.state?.free();
    this.resting?.free();
    this.mirror?.free();
    this.preview = this.state = this.resting = this.open = null;
    this.mirror = new LayoutMirror(JSON.stringify(snapshot.layout));
    this.persistent = JSON.stringify(snapshot.persistent);
    if (snapshot.state !== null) {
      this.state = new StateMirror(JSON.stringify(snapshot.state));
    }
    this.name = name;
    this.dirty = snapshot.dirty;
    this.canUndo = this.canRedo = false;
    this.rejection = null;
    this.version += 1;
    this.cachedView = this.cachedDifference = this.cachedControl = null;
    this.cachedDefinitions = null;
    this.onOpened();
    this.onChange();
  }

  private apply(updates: Update[]) {
    for (const update of updates) {
      if (update === "ControlEnded") {
        this.state?.free();
        this.state = null;
      } else if ("Changes" in update) {
        this.mirror.apply(JSON.stringify(update.Changes));
      } else if ("Events" in update) {
        this.state?.apply(JSON.stringify(update.Events));
      } else if ("Recorded" in update) {
        this.persistent = JSON.stringify(update.Recorded);
      } else {
        this.state?.free();
        this.state = new StateMirror(JSON.stringify(update.ControlBegan));
      }
    }
    this.resting?.free();
    this.resting = null;
    this.version += 1;
    this.cachedView = this.cachedDifference = this.cachedControl = null;
    this.cachedDefinitions = null;
    this.onChange();
  }

  /** The control state there is to show: that of control mode, or the resting one. */
  private shown(): StateMirror {
    return (
      this.state ?? (this.resting ??= this.mirror.resting(this.persistent))
    );
  }

  /** Whether control runs: the simulation moves trains on the layout. */
  get inControl(): boolean {
    return this.state !== null;
  }

  /** Control state as it is drawn, or `null` in edit mode. */
  controlView(): ControlView | null {
    return this.state ? this.shownView() : null;
  }

  /**
   * The placed trains as they are drawn, in either mode: in edit mode each
   * stands where control would begin with it.
   */
  placed(): TrainControl[] {
    return this.shownView().trains;
  }

  private shownView(): ControlView {
    return (this.cachedControl ??= JSON.parse(
      this.mirror.controlView(this.shown()),
    ));
  }

  /**
   * The layout to draw: the preview while an edit is in progress, without
   * the dead end at the track end the edit left open, if it did.
   */
  view(): LayoutView {
    if (this.cachedView) return this.cachedView;
    const layout = this.preview ?? this.mirror;
    // The switches are as control state has them set, and a train's shape
    // reaches to where the train is: in edit mode by the resting state.
    const view: LayoutView = JSON.parse(layout.viewIn(this.shown()));
    if (this.preview && this.open) {
      const { track, slot } = this.open;
      const at = JSON.stringify(slot);
      view.dead_ends = view.dead_ends.filter(
        (end) => end.track !== track || JSON.stringify(end.slot) !== at,
      );
    }
    return (this.cachedView = view);
  }

  /**
   * What the preview adds to the true layout and what it removes from it:
   * nothing while no edit is previewed.
   */
  difference(): HandleDifference {
    if (!this.preview) return { added: [], removed: [] };
    return (this.cachedDifference ??= JSON.parse(
      this.mirror.handleDifference(this.preview),
    ));
  }

  /**
   * Whether two commands would leave the layout differently: whether they
   * resolve to different changes. `null` is no command.
   */
  differ(a: LayoutCommand | null, b: LayoutCommand | null): boolean {
    const resolved = (command: LayoutCommand | null) =>
      command ? this.mirror.resolve(JSON.stringify(command)) : "";
    return resolved(a) !== resolved(b);
  }

  /**
   * What `command` resolves to as the layout stands. While control runs a
   * change to the track itself is rejected here as the host would reject it.
   */
  private resolve(command: LayoutCommand): Result<LayoutChange[], Rejection> {
    const resolved: Result<LayoutChange[], Rejection> = JSON.parse(
      this.mirror.resolve(JSON.stringify(command)),
    );
    if ("Err" in resolved || !this.state) return resolved;
    return this.mirror.structural(JSON.stringify(resolved.Ok))
      ? { Err: CONTROL_RUNS }
      : resolved;
  }

  /** Why `command` would be rejected as the layout stands, or `null`. */
  check(command: LayoutCommand): Rejection | null {
    const resolved = this.resolve(command);
    return "Err" in resolved ? resolved.Err : null;
  }

  /**
   * Shows the layout as `command` would leave it, or the true layout for
   * `null` or a command that would be rejected. An edit that may still go
   * on from a track end names it as `open`: it shows no dead end.
   */
  setPreview(command: LayoutCommand | null, open: TrackEnd | null = null) {
    this.preview?.free();
    this.preview = null;
    this.open = open;
    this.rejection = null;
    if (command) {
      const resolved = this.resolve(command);
      if ("Ok" in resolved) {
        this.preview = this.mirror.preview(JSON.stringify(resolved.Ok));
      } else {
        this.rejection = resolved.Err;
      }
    }
    this.cachedView = this.cachedDifference = null;
    this.onChange();
  }

  /**
   * Sends a command to the host. Answers the subjects it created, or `null`
   * if it was rejected.
   */
  async command(command: LayoutCommand): Promise<Subject[] | null> {
    const reply = await this.send({ Layout: command });
    if (reply === null || reply === "Done") return null;
    this.canUndo = reply.Edit.can_undo;
    this.canRedo = reply.Edit.can_redo;
    this.dirty = reply.Edit.dirty;
    this.onChange();
    return reply.Edit.created;
  }

  /** Sends a control command. Answers whether it was carried out. */
  async control(command: ControlCommand): Promise<boolean> {
    return (await this.send({ Control: command })) !== null;
  }

  /**
   * Records that a train stands in a block, in edit mode: a change to
   * persistent state, not to the layout. Answers whether it was carried out.
   */
  async relocate(train: TrainID, block: LogicalBlockID): Promise<boolean> {
    return (await this.send({ Relocate: { train, block } })) !== null;
  }

  /** Begins or ends control mode. Answers whether it did. */
  async setControl(on: boolean): Promise<boolean> {
    return (await this.send(on ? "BeginControl" : "EndControl")) !== null;
  }

  /** Sends an input. Answers the reply, or `null` if it was rejected. */
  private async send(input: Input): Promise<Reply | null> {
    this.setPreview(null);
    const result = await this.host.send(input);
    if ("Err" in result) this.rejection = result.Err;
    this.onChange();
    return "Ok" in result ? result.Ok : null;
  }

  /** The layouts in the host's store and which of them is open. */
  layouts(): Promise<Listing> {
    return this.host.layouts();
  }

  /** Makes the layout as it stands its saved copy. Answers whether it did. */
  async save(): Promise<boolean> {
    const saved = this.stored(await this.host.save());
    if (saved) this.dirty = false;
    this.onChange();
    return saved;
  }

  /**
   * Discards the unsaved changes and starts again from the saved copy.
   * Answers whether it did.
   */
  async revert(): Promise<boolean> {
    return this.stored(await this.host.revert());
  }

  /** The host's layout store, for what is asked of it by name. */
  get store(): Pick<
    Host,
    "open" | "create" | "rename" | "remove" | "exportLayout" | "importLayout"
  > {
    return this.host;
  }

  /** Whether a store call was carried out. Why it was not shows as a rejection. */
  private stored(result: Result<unknown, string>): boolean {
    this.setPreview(null);
    if ("Err" in result) this.rejection = result.Err;
    this.onChange();
    return "Ok" in result;
  }

  /**
   * What the layout as it truly stands defines beside the track: what the
   * panels show and edit.
   */
  definitions(): Definitions {
    return (this.cachedDefinitions ??= JSON.parse(this.mirror.definitions()));
  }

  /** The train definitions, placed or not, by id. */
  trains(): Map<TrainID, TrainData> {
    return new Map(
      Object.entries(this.definitions().trains).map(([id, data]) => [
        Number(id),
        data,
      ]),
    );
  }

  /** The slots a straight pointer movement crosses, in order. */
  slotsCrossed(from: Point, to: Point, layer = 0): SlotID[] {
    return JSON.parse(slotsCrossed(from[0], from[1], to[0], to[1], layer));
  }

  /**
   * The cell at a point and the track under it: a track of the true layout,
   * or with `previewed` one of the layout as previewed, which includes what
   * the edit in progress has laid.
   */
  gestureEnd(point: Point, previewed = false, layer = 0): GestureEnd {
    const layout = (previewed && this.preview) || this.mirror;
    return JSON.parse(layout.gestureEnd(point[0], point[1], layer));
  }

  /** What a drawing gesture lays, from its start over crossed slots to its end. */
  stroke(start: GestureEnd, crossed: SlotID[], end: GestureEnd): Stroke {
    return JSON.parse(
      stroke(
        JSON.stringify(start),
        JSON.stringify(crossed),
        JSON.stringify(end),
      ),
    );
  }

  /**
   * What a drawing gesture can do next with the pointer at `point`, having
   * entered its cell by `entered`.
   */
  strokeGuides(point: Point, entered: SlotID | null, layer = 0): StrokeGuides {
    return JSON.parse(
      strokeGuides(point[0], point[1], layer, JSON.stringify(entered)),
    );
  }

  /**
   * The section between two tracks: the shortest chain of connected tracks
   * from one to the other, or `null` if none joins them.
   */
  sectionBetween(from: TrackID, to: TrackID): DirectedTrackID[] | null {
    return JSON.parse(
      this.mirror.sectionBetween(JSON.stringify(from), JSON.stringify(to)),
    );
  }

  /**
   * The pick stack at a point: every handle within `tolerance` of it, those
   * that hold the point first, each group topmost first. A train is picked
   * where it is as well as by its home.
   */
  pick(
    point: Point,
    tolerance: number,
    /** The selection whose grips are to be had as well, if any are. */
    selection: Selection | null = null,
    layer = 0,
  ): Handle[] {
    const [x, y] = point;
    return JSON.parse(
      this.mirror.pickIn(this.shown(), JSON.stringify(selection), x, y, layer, tolerance),
    );
  }

  /** The grips a selection gives, with their shapes. */
  grips(selection: Selection | null): HandleShape[] {
    return JSON.parse(this.mirror.grips(JSON.stringify(selection)));
  }

  /** How laying track starts from a handle, for a kind it starts from. */
  strokeStart(handle: Handle): StrokeStart | null {
    return JSON.parse(strokeStart(JSON.stringify(handle)));
  }

  /** The tracks whose centre lies in the box two corners span. */
  tracksInBox(a: Point, b: Point, layer = 0): TrackID[] {
    return JSON.parse(this.mirror.tracksInBox(a[0], a[1], b[0], b[1], layer));
  }

  /** What a selection means in the layout as it truly stands. */
  context(selection: Selection): SelectionContext {
    return JSON.parse(this.mirror.selectionContext(JSON.stringify(selection)));
  }
}
