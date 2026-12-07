import { LayoutMirror, runsThrough, slotsCrossed } from "./wasm/brickrail_wasm";
import type { Host } from "./host";
import type {
  LayoutChange,
  LayoutCommand,
  LayoutView,
  Point,
  Rejection,
  Result,
  SlotID,
  TrackID,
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
  /** Called whenever what the UI shows may have changed. */
  onChange: () => void = () => {};

  private preview: LayoutMirror | null = null;
  private cachedView: LayoutView | null = null;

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
    this.cachedView = null;
    this.onChange();
  }

  /** The layout to draw: the preview while an edit is in progress. */
  view(): LayoutView {
    this.cachedView ??= JSON.parse(
      (this.preview ?? this.mirror).view(),
    ) as LayoutView;
    return this.cachedView;
  }

  /**
   * Shows the layout as `command` would leave it, or the true layout for
   * `null` or a command that would be rejected.
   */
  setPreview(command: LayoutCommand | null) {
    this.preview?.free();
    this.preview = null;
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
    this.cachedView = null;
    this.onChange();
  }

  async command(command: LayoutCommand) {
    this.setPreview(null);
    const result = await this.host.layoutCommand(command);
    if ("Ok" in result) {
      this.canUndo = result.Ok.can_undo;
      this.canRedo = result.Ok.can_redo;
    } else {
      this.rejection = result.Err;
    }
    this.onChange();
  }

  /** The slots a straight pointer movement crosses, in order. */
  slotsCrossed(from: Point, to: Point, layer = 0): SlotID[] {
    return JSON.parse(slotsCrossed(from[0], from[1], to[0], to[1], layer));
  }

  /** The runs of connected tracks a list of picked slots lays. */
  runsThrough(slots: SlotID[]): TrackID[][] {
    return JSON.parse(runsThrough(JSON.stringify(slots)));
  }

  nearestTrack(point: Point, maxDistance: number, layer = 0): TrackID | null {
    return (
      this.mirror.nearestTrack(point[0], point[1], layer, maxDistance) ?? null
    );
  }
}
