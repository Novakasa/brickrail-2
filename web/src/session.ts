import {
  LayoutMirror,
  slotsCrossed,
  stroke,
  strokeGuides,
} from "./wasm/brickrail_wasm";
import type { Host } from "./host";
import type {
  DirectedTrackID,
  Element,
  ElementDifference,
  GestureEnd,
  LayoutChange,
  LayoutCommand,
  LayoutView,
  Point,
  Rejection,
  Selection,
  SelectionContext,
  Result,
  SlotID,
  Stroke,
  TrackEnd,
  StrokeGuides,
  TrackID,
  TrainData,
  TrainID,
} from "./types";

/**
 * The UI's side of a connection to a host: a layout mirror kept in step by
 * the host's changes, the preview of an edit in progress, and the geometry
 * queries, all answered by the core.
 */
export class Session {
  canUndo = false;
  canRedo = false;
  /** The last rejection, for the UI to show. */
  rejection: Rejection | null = null;
  /** Counts the changes applied: what was asked of the layout before one may no longer hold. */
  version = 0;
  /** Called whenever what the UI shows may have changed. */
  onChange: () => void = () => {};

  private preview: LayoutMirror | null = null;
  private cachedView: LayoutView | null = null;
  private cachedDifference: ElementDifference | null = null;
  /** The track end the previewed edit may still go on from. */
  private open: TrackEnd | null = null;

  private constructor(
    private host: Host,
    private mirror: LayoutMirror,
  ) {}

  static async connect(host: Host): Promise<Session> {
    let connected: Session | null = null;
    const pending: LayoutChange[][] = [];
    const layout = await host.connect((changes) => {
      if (connected) connected.apply(changes);
      else pending.push(changes);
    });
    const session = new Session(host, new LayoutMirror(JSON.stringify(layout)));
    pending.forEach((changes) => session.apply(changes));
    connected = session;
    return session;
  }

  private apply(changes: LayoutChange[]) {
    this.mirror.apply(JSON.stringify(changes));
    this.version += 1;
    this.cachedView = this.cachedDifference = null;
    this.onChange();
  }

  /**
   * The layout to draw: the preview while an edit is in progress, without
   * the dead end at the track end the edit left open, if it did.
   */
  view(): LayoutView {
    if (this.cachedView) return this.cachedView;
    const view = JSON.parse((this.preview ?? this.mirror).view()) as LayoutView;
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
  difference(): ElementDifference {
    if (!this.preview) return { added: [], removed: [] };
    return (this.cachedDifference ??= JSON.parse(
      this.mirror.elementDifference(this.preview),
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

  /** Why `command` would be rejected as the layout stands, or `null`. */
  check(command: LayoutCommand): Rejection | null {
    const resolved: Result<LayoutChange[], Rejection> = JSON.parse(
      this.mirror.resolve(JSON.stringify(command)),
    );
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
      const resolved: Result<LayoutChange[], Rejection> = JSON.parse(
        this.mirror.resolve(JSON.stringify(command)),
      );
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
   * Sends a command to the host. Answers the elements it created, or `null`
   * if it was rejected.
   */
  async command(command: LayoutCommand): Promise<Element[] | null> {
    this.setPreview(null);
    const result = await this.host.layoutCommand(command);
    if ("Ok" in result) {
      this.canUndo = result.Ok.can_undo;
      this.canRedo = result.Ok.can_redo;
    } else {
      this.rejection = result.Err;
    }
    this.onChange();
    return "Ok" in result ? result.Ok.created : null;
  }

  /** The train definitions, placed or not, by id. */
  trains(): Map<TrainID, TrainData> {
    const trains: Record<string, TrainData> = JSON.parse(this.mirror.trains());
    return new Map(
      Object.entries(trains).map(([id, data]) => [Number(id), data]),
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
   * The pick stack at a point: every element within `tolerance` of it, those
   * that hold the point first, each group topmost first.
   */
  pick(point: Point, tolerance: number, layer = 0): Element[] {
    return JSON.parse(this.mirror.pick(point[0], point[1], layer, tolerance));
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
