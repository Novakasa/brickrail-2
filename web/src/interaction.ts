import type { Session } from "./session";
import { t, type Text } from "./text";
import { DrawTool, PlaceTool, RequestTool, SelectTool } from "./tools";
import type {
  CellID,
  ControlCommand,
  Handle,
  HandleShape,
  LayoutCommand,
  LogicalBlockID,
  Point,
  TrainID,
  Selection,
  SelectionContext,
  StrokeGuides,
  Subject,
} from "./types";

/** The kinds of canvas handle, as their references are tagged. */
export type Kind =
  | "Block"
  | "Track"
  | "Portal"
  | "Switch"
  | "OpenEnd"
  | "Marker"
  | "Symbol"
  | "HomeRing";

/** The two handles of a train. */
export type TrainHandle = "Symbol" | "HomeRing";

export function kindOf(handle: Handle): Kind {
  return Object.keys(handle)[0] as Kind;
}

/** The kinds of subject, as their references are tagged. */
export type SubjectKind = Subject extends infer S ? (S extends S ? keyof S : never) : never;

export function subjectKind(subject: Subject): SubjectKind {
  return Object.keys(subject)[0] as SubjectKind;
}

/** The subject a handle stands for. */
export function subjectOf(handle: Handle): Subject {
  if ("Portal" in handle) return { Connection: handle.Portal };
  if ("Symbol" in handle) return { Train: handle.Symbol };
  if ("HomeRing" in handle) return { Train: handle.HomeRing };
  return handle;
}

/** Whether two references name the same handle, or the same subject. */
export function same<T extends Handle | Subject>(a: T, b: T): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * A subject together with the role it is drawn in: every handle of it shows
 * the role. Added is what the preview of an edit adds to the layout.
 */
export type Role = "selected" | "hovered" | "candidate" | "added";
export type Highlight = { subject: Subject; role: Role };

/** A handle's subject in a role. */
export const marked = (handle: Handle, role: Role): Highlight => ({
  subject: subjectOf(handle),
  role,
});

/**
 * Feedback of a tool that stands for no subject: the cell a stroke would start
 * in, the ways on from where it is, the box of a box selection, the link of
 * a train being dragged.
 */
export type Overlay = {
  cells?: CellID[];
  guides?: StrokeGuides;
  box?: [Point, Point];
  /**
   * From where a dragged train sets out to where the pointer has it, or to
   * where it comes to stand on the candidate under the pointer. `out` and
   * `in` are the ways the train's front points at the two, toward its
   * sensor, unit vectors, where they are known.
   */
  link?: {
    train: TrainID;
    from: Point;
    out: Point | null;
    to: Point;
    in: Point | null;
    /**
     * The train's symbol as it would lie in the panel of the block it is
     * dragged to: a line from the sensor toward the train's rear. `sensor`
     * says whether the sensor shows: it does over a marker, which says the
     * way round the train arrives, and not over a block, which leaves that
     * open.
     */
    stands: { line: Point[]; sensor: boolean } | null;
  };
};

/** Where the pointer is, and how far off a handle it still reaches it. */
export type Pointer = { point: Point; tolerance: number };

/**
 * A tool decides what a pointer gesture on the canvas does. Points are in
 * layout coordinates.
 */
export interface Tool {
  /** The pointer moves with no gesture going on, or has left for `null`. */
  hover(at: Pointer | null): void;
  down(at: Pointer): void;
  move(at: Pointer): void;
  up(): void;
  cancel(): void;
  highlights(): Highlight[];
  overlay(): Overlay;
}

/** Pan moves the view, not the layout, and is no tool with gestures of its own. */
export type ToolName = "Select" | "Draw" | "Pan";

/** What an action does. */
export type Effect =
  | {
      command: LayoutCommand;
      /** What to select once the command is applied, given what it created. */
      select?: (created: Subject[]) => Selection | null;
    }
  | { select: Selection | null }
  | { control: ControlCommand }
  /** Record that a train stands in a block, in edit mode. */
  | { relocate: { train: TrainID; block: LogicalBlockID } }
  /** Begin control mode, or end it. */
  | { mode: "control" | "edit" }
  | { tool: ToolName }
  /** Save the open layout, or go back to its saved copy. */
  | { store: "save" | "revert" }
  | { pick: PickRequest }
  | { place: PlaceRequest };

/** An action asking for one more choice on the canvas. */
export type PickRequest = {
  prompt: Text;
  /** The kinds of canvas handle it takes. */
  kinds: Kind[];
  /** The action's next effect with the chosen handle, or `null` for none. */
  next(handle: Handle): Effect | null;
  /**
   * The train the choice moves, and the handle it is moved by: its home
   * ring for its home, its symbol for the train itself. With it the request
   * shows what a drag of that handle shows.
   */
  carries?: { train: TrainID; by: TrainHandle };
};

/**
 * An action asking where on the canvas to: how many cells east and north of
 * where it is the pointer carries what the action moves.
 */
export type PlaceRequest = {
  prompt: Text;
  /**
   * Where what the action moves can be held: the pointer takes it by the
   * nearest of these, so it comes to the pointer from however far off.
   */
  holds: Point[];
  /** The action's next effect so many cells on, or `null` for none. */
  next(dx: number, dy: number): Effect | null;
};

/**
 * The interaction state: the active tool, the selection, hover and the pick
 * request that stands, held apart from any tool. See
 * `docs/design/interaction.md`.
 */
export class Interaction {
  tool: ToolName = "Select";
  /** Called whenever what the UI shows may have changed. */
  onChange: () => void = () => {};
  /** Asks the user before something that cannot be taken back. */
  confirm: (question: Text) => boolean | Promise<boolean> = () => true;

  private selected: Selection | null = null;
  private cached: { key: string; context: SelectionContext | null } | null =
    null;
  /** The subjects a panel's control stands for, while it is pointed at. */
  private pointedAt: Subject[] = [];
  private request: {
    prompt: Text;
    candidates: Handle[];
    tool: Tool;
  } | null = null;
  private tools: Record<ToolName, Tool | null>;

  constructor(private session: Session) {
    this.tools = {
      Select: new SelectTool(session, this),
      Draw: new DrawTool(session),
      Pan: null,
    };
  }

  /** The tool pointer gestures go to: a pick request takes them all. */
  active(): Tool | null {
    return this.request?.tool ?? this.tools[this.tool];
  }

  setTool(tool: ToolName) {
    this.active()?.cancel();
    this.active()?.hover(null);
    this.request = null;
    this.tool = tool;
    this.onChange();
  }

  /** The selection, or `null` once the layout has nothing of what it names. */
  selection(): Selection | null {
    return this.context() ? this.selected : null;
  }

  select(selection: Selection | null) {
    this.selected = selection;
    this.onChange();
  }

  /** What the selection means in the layout, or `null` with none. */
  context(): SelectionContext | null {
    if (!this.selected) return null;
    const key = `${this.session.version}:${JSON.stringify(this.selected)}`;
    if (this.cached?.key !== key) {
      const context = this.session.context(this.selected);
      this.cached = { key, context: context.covered.length ? context : null };
    }
    return this.cached.context;
  }

  /** Hovers the subjects a panel's control stands for. */
  pointAt(subjects: Subject[]) {
    this.pointedAt = subjects;
    this.onChange();
  }

  /** The prompt of the pick request that stands, if one does. */
  prompt(): Text | null {
    return this.request?.prompt ?? null;
  }

  /** Ends the pick request that stands; the selection is as it was. */
  cancelRequest() {
    this.request?.tool.hover(null);
    this.request = null;
    this.onChange();
  }

  /**
   * Forgets everything that names a part of the layout: the selection, the
   * gesture under way and the pick request. The tool stays.
   */
  reset() {
    this.active()?.cancel();
    this.active()?.hover(null);
    this.request = null;
    this.selected = null;
    this.pointedAt = [];
    this.cached = null;
    this.onChange();
  }

  /** Whether an effect can be had: a command only if it is not rejected. */
  rejection(effect: Effect): unknown {
    return "command" in effect ? this.session.check(effect.command) : null;
  }

  async perform(effect: Effect) {
    this.pointedAt = [];
    if ("command" in effect) {
      const created = await this.session.command(effect.command);
      if (created && effect.select) this.selected = effect.select(created);
    } else if ("select" in effect) {
      this.selected = effect.select;
    } else if ("control" in effect) {
      await this.session.control(effect.control);
    } else if ("relocate" in effect) {
      await this.session.relocate(effect.relocate.train, effect.relocate.block);
    } else if ("mode" in effect) {
      // The mode it is in already is no change to ask of the host.
      if ((effect.mode === "control") === this.session.inControl) return;
      // Drawing is for edit mode: control begins with the tool that selects.
      if (effect.mode === "control" && this.tool === "Draw") this.setTool("Select");
      await this.session.setControl(effect.mode === "control");
    } else if ("store" in effect) {
      if (effect.store === "save") await this.session.save();
      else if (await this.confirm(t("action.layout.revert.confirm"))) {
        await this.session.revert();
      }
    } else if ("tool" in effect) {
      this.setTool(effect.tool);
    } else if ("pick" in effect) {
      this.start(effect.pick);
    } else {
      this.startPlace(effect.place);
    }
    this.onChange();
  }

  /**
   * The candidates of a pick request: the handles of its kinds with which
   * its next effect can be had.
   */
  candidates(pick: PickRequest): Handle[] {
    return this.session
      .view()
      .handles.map(({ handle }) => handle)
      .filter((handle) => {
        if (!pick.kinds.includes(kindOf(handle))) return false;
        const effect = pick.next(handle);
        return effect !== null && this.rejection(effect) === null;
      });
  }

  /** Starts a pick request. */
  private start(pick: PickRequest) {
    this.active()?.cancel();
    this.active()?.hover(null);
    const candidates = this.candidates(pick);
    const chosen = (handle: Handle | null) => {
      this.request = null;
      const effect = handle && pick.next(handle);
      if (effect) void this.perform(effect);
      else this.onChange();
    };
    this.request = {
      prompt: pick.prompt,
      candidates,
      tool: new RequestTool(
        this.session,
        candidates,
        chosen,
        (handle) => {
          const effect = pick.next(handle);
          return effect && "command" in effect ? effect.command : null;
        },
        pick.carries ?? null,
      ),
    };
  }

  /** Starts a place request: the pointer carries the edit until a press. */
  private startPlace(place: PlaceRequest) {
    this.active()?.cancel();
    this.active()?.hover(null);
    const commandOf = (dx: number, dy: number) => {
      const effect = place.next(dx, dy);
      return effect && "command" in effect ? effect.command : null;
    };
    const placed = (at: [number, number] | null) => {
      this.request = null;
      const effect = at && place.next(...at);
      if (effect) void this.perform(effect);
      else this.onChange();
    };
    this.request = {
      prompt: place.prompt,
      candidates: [],
      tool: new PlaceTool(this.session, place.holds, commandOf, placed),
    };
  }

  /** Every subject to mark on the canvas, with the role to mark it in. */
  highlights(): Highlight[] {
    const selection = this.selection();
    const selected: Subject[] = !selection
      ? []
      : "Subject" in selection
        ? [selection.Subject]
        : selection.Tracks.map((track) => ({ Track: track }));
    const as = (role: Role) => (subject: Subject) => ({ subject, role });
    return [
      ...this.session.difference().added.map((handle) => marked(handle, "added")),
      ...(this.request?.candidates ?? []).map((handle) => marked(handle, "candidate")),
      ...selected.map(as("selected")),
      ...this.pointedAt.map(as("hovered")),
      ...(this.active()?.highlights() ?? []),
    ];
  }

  /** What the preview of an edit removes, to mark where it was. */
  removed(): HandleShape[] {
    return this.session.difference().removed;
  }

  overlay(): Overlay {
    return this.active()?.overlay() ?? {};
  }
}
