import type { Effect, Interaction, PickRequest, ToolName } from "./interaction";
import type { Session } from "./session";
import type {
  BlockID,
  Destination,
  DirectedBlockID,
  DirectedTrackID,
  Element,
  LayoutCommand,
  LogicalBlockID,
  Point,
  SelectionContext,
  SwitchControl,
  TrackConnectionID,
  TrackID,
  TrainControl,
  TrainData,
  TrainID,
} from "./types";

/** What an action is decided from. */
export type ActionContext = {
  /** The selection context, or `null` with nothing selected. */
  context: SelectionContext | null;
  session: Session;
  interaction: Interaction;
};

/**
 * One thing the user can do: a function of the selection context that gives
 * its effect, or `null` where it does not apply. Every place that offers
 * actions reads the one list below.
 */
export type Action = {
  id: string;
  label: string | ((ctx: ActionContext) => string);
  /** A key that runs it, as `KeyboardEvent.key`, with `Mod+` and `Shift+`. */
  shortcut?: string;
  /**
   * Offered in every context: it sits in the toolbar, in this group. There
   * it keeps its place in the mode it does not belong to, disabled.
   */
  bar?: BarGroup;
  /**
   * The mode it belongs to: `edit` for what changes the track or sets a
   * train on it, `control` for what asks something of the simulation. One
   * with neither is offered in both.
   */
  mode?: "edit" | "control";
  /** Whether a control for it shows as pressed. */
  pressed?: (ctx: ActionContext) => boolean;
  /** Why it cannot be had just now though it applies, or `null`. */
  disabled?: (ctx: ActionContext) => string | null;
  run(ctx: ActionContext): Effect | null;
};

/** The groups of the toolbar, in the order they sit in. */
export const BAR_GROUPS = ["mode", "tool", "history", "layout"] as const;
export type BarGroup = (typeof BAR_GROUPS)[number];

/** An action as a context offers it. */
export type Offer = {
  action: Action;
  label: string;
  effect: Effect;
  pressed: boolean;
  /** Why it is offered disabled, or `null`. */
  reason: string | null;
};

const covered = <T>(ctx: ActionContext, pick: (element: Element) => T | null) =>
  (ctx.context?.covered ?? [])
    .map(pick)
    .filter((found): found is T => found !== null);
const tracks = (ctx: ActionContext): TrackID[] =>
  covered(ctx, (element) => ("Track" in element ? element.Track : null));
const blocks = (ctx: ActionContext): BlockID[] =>
  covered(ctx, (element) => ("Block" in element ? element.Block : null));
const markers = (ctx: ActionContext): TrackID[] =>
  covered(ctx, (element) => ("Marker" in element ? element.Marker : null));
const portals = (ctx: ActionContext): TrackConnectionID[] =>
  covered(ctx, (element) => ("Portal" in element ? element.Portal : null));

/** The one train the selection covers, with its definition. */
function train(ctx: ActionContext): [TrainID, TrainData] | null {
  const [id, ...more] = covered(ctx, (element) =>
    "Train" in element ? element.Train : null,
  );
  const data = id === undefined ? undefined : ctx.session.trains().get(id);
  return data && more.length === 0 ? [id, data] : null;
}

/** The one train the selection covers, as control state has it. */
function controlled(ctx: ActionContext): TrainControl | null {
  const [id] = train(ctx) ?? [];
  const trains = ctx.session.controlView()?.trains ?? [];
  return trains.find((one) => one.id === id) ?? null;
}

/** The one switch the selection covers, as control state has it. */
function controlledSwitch(ctx: ActionContext): SwitchControl | null {
  const [id, ...more] = covered(ctx, (element) =>
    "Switch" in element ? element.Switch : null,
  );
  if (id === undefined || more.length) return null;
  const switches = ctx.session.controlView()?.switches ?? [];
  const key = JSON.stringify(id);
  return switches.find((one) => JSON.stringify(one.id) === key) ?? null;
}

/** A block reached any way round: in either direction, facing either way. */
const anyWay = (block: BlockID): Destination => ({ name: "", blocks: { [block]: null } });

/** A block reached with a heading: travelling that way, facing forward. */
const headed = ({ block, direction }: DirectedBlockID): Destination => ({
  name: "",
  blocks: { [block]: direction },
});

/** Whether a train standing in a logical block has reached a destination. */
function reached(destination: Destination, at: LogicalBlockID): boolean {
  const heading = destination.blocks[at.block];
  if (heading === undefined) return false;
  return heading === null || (heading === at.direction && at.facing === "Forward");
}

const count = (n: number, one: string) => (n === 1 ? one : `${n} ${one}s`);

const batch = (commands: LayoutCommand[]): LayoutCommand =>
  commands.length === 1 ? commands[0] : { Batch: commands };

const addBlock = (section: DirectedTrackID[]): LayoutCommand => ({
  AddBlock: {
    name: null,
    section,
    aligned: { passthrough_speed: null },
    against: { passthrough_speed: null },
  },
});

const setMarker = (track: TrackID, color: string | null): LayoutCommand => ({
  SetMarker: { track, marker: color === null ? null : { color } },
});

const setTrain = (train: TrainID, data: TrainData | null): LayoutCommand => ({
  SetTrain: { train, data },
});

/** The block a marker is an endpoint marker of, and which end it is at. */
function endOf(session: Session, marker: TrackID): { block: BlockID; end: "A" | "B" } | null {
  for (const { id, tracks } of session.view().blocks) {
    if (tracks[0] === marker) return { block: id, end: "A" };
    if (tracks[tracks.length - 1] === marker) return { block: id, end: "B" };
  }
  return null;
}

/**
 * Asks where a train's home becomes: one of a block's endpoint markers, for
 * the train to stand at home with its sensor past that marker. A block alone
 * does not say which way round. The home it has is nowhere to move it.
 */
const homePick = (id: TrainID, data: TrainData, session: Session): PickRequest => ({
  prompt: `Choose the marker ${data.name}'s sensor stops on at home`,
  carries: { train: id, part: "home" },
  kinds: ["Marker"],
  next: (element) => {
    const at = "Marker" in element ? endOf(session, element.Marker) : null;
    if (!at) return null;
    const home: DirectedBlockID = {
      block: at.block,
      direction: at.end === "B" ? "Aligned" : "Against",
    };
    return home.block === data.home?.block && home.direction === data.home.direction
      ? null
      : { command: setTrain(id, { ...data, home }) };
  },
});

/**
 * A block reached so that the train stands facing forward with its sensor
 * past one of its endpoint markers, out of the block: marker B, on the last
 * track of its section, travelling with the section, or marker A, on the
 * first, travelling against it. A train that comes in the other way, facing
 * backward, has its sensor at the same marker on the side inside the block,
 * and gets there by reversing where it stands.
 */
const sensorAt = (block: BlockID, end: "A" | "B"): Destination =>
  headed({ block, direction: end === "B" ? "Aligned" : "Against" });

/** The destination an element stands for: a block, or one of its endpoint markers. */
function destinationOf(session: Session, element: Element): Destination | null {
  if ("Block" in element) return anyWay(element.Block);
  if (!("Marker" in element)) return null;
  const at = endOf(session, element.Marker);
  return at && sensorAt(at.block, at.end);
}

/**
 * Where a train is put by the element it is relocated to: at one of a
 * block's endpoint markers, facing forward with its sensor past that marker.
 * A block alone does not say which way round.
 */
export function putAt(session: Session, element: Element): LogicalBlockID | null {
  if (!("Marker" in element)) return null;
  const at = endOf(session, element.Marker);
  return (
    at && {
      block: at.block,
      direction: at.end === "B" ? "Aligned" : "Against",
      facing: "Forward",
    }
  );
}

/**
 * Asks where a train stands, in edit mode: a change to what is recorded of
 * the table, not to the layout. Where it stands already is nowhere to put it.
 */
const relocatePick = (train: TrainControl, session: Session): PickRequest => ({
  prompt: `Choose the marker ${train.name}'s sensor is on`,
  carries: { train: train.id, part: "symbol" },
  kinds: ["Marker"],
  next: (element) => {
    const block = putAt(session, element);
    const now = train.position;
    const there =
      block?.block === now.block &&
      block.direction === now.direction &&
      block.facing === now.facing;
    return block && !there ? { relocate: { train: train.id, block } } : null;
  },
});

/**
 * Asks where a train drives to: a block, reached any way round, or one of a
 * block's endpoint markers, for the train to stand facing forward with its
 * sensor past that marker. Where a standing train is already is nowhere to send it.
 */
const sendPick = (train: TrainControl, session: Session): PickRequest => ({
  prompt: `Choose the block ${train.name} drives to, or the marker its sensor stops on`,
  carries: { train: train.id, part: "symbol" },
  kinds: ["Block", "Marker"],
  next: (element) => {
    const destination = destinationOf(session, element);
    const there = destination && reached(destination, train.position);
    return destination && (train.driving || !there)
      ? { control: { SetDestination: { train: train.id, destination } } }
      : null;
  },
});

/**
 * Which of a train's two handles a point is at: its home ring, or its
 * symbol where it stands. A train is one element with both in its shape, so
 * the nearer of the two it is.
 */
export function trainPart(session: Session, id: TrainID, point: Point): "home" | "symbol" {
  const parts =
    session
      .view()
      .elements.find(({ element }) => "Train" in element && element.Train === id)
      ?.shape.parts ?? [];
  const to = ([x, y]: Point) => Math.hypot(point[0] - x, point[1] - y);
  let [home, symbol] = [Infinity, Infinity];
  for (const part of parts) {
    if ("Disc" in part) {
      home = Math.min(home, to(part.Disc.centre) - part.Disc.radius);
    } else {
      const { line, half_width } = part.Band;
      const nearest = Math.min(
        ...line.map((from, i) => {
          const [ax, ay] = from;
          const [bx, by] = line[Math.min(i + 1, line.length - 1)];
          const along = (bx - ax) ** 2 + (by - ay) ** 2;
          const share = along
            ? Math.max(0, Math.min(1, ((point[0] - ax) * (bx - ax) + (point[1] - ay) * (by - ay)) / along))
            : 0;
          return to([ax + (bx - ax) * share, ay + (by - ay) * share]);
        }),
      );
      symbol = Math.min(symbol, nearest - half_width);
    }
  }
  return home <= symbol ? "home" : "symbol";
}

/**
 * What a tap on a train's home ring does: the train goes home, to stand as
 * it does there, facing forward. While control runs it drives there; in
 * edit mode what is recorded of where it stands is set there at once.
 * Nothing where the train stands there already.
 */
export function goHome(session: Session, id: TrainID): Effect | null {
  const train = session.placed().find((one) => one.id === id);
  const home = session.trains().get(id)?.home;
  if (!train || !home) return null;
  const { block, direction, facing } = train.position;
  const there =
    block === home.block && direction === home.direction && facing === "Forward";
  const at: LogicalBlockID = { ...home, facing: "Forward" };
  if (!session.inControl) return there ? null : { relocate: { train: id, block: at } };
  if (there && !train.driving) return null;
  return { control: { SetDestination: { train: id, destination: headed(home) } } };
}

/**
 * What dragging a train asks for, by the handle it is dragged by. The home
 * ring asks where the train's home becomes. The symbol asks where the train
 * drives to while control runs, and where it stands in edit mode.
 */
export function trainDrag(
  session: Session,
  id: TrainID,
  part: "home" | "symbol",
): PickRequest | null {
  if (part === "home") {
    const data = session.trains().get(id);
    return data ? homePick(id, data, session) : null;
  }
  const train = session.placed().find((one) => one.id === id);
  if (!train) return null;
  return session.inControl ? sendPick(train, session) : relocatePick(train, session);
}

const tool = (name: ToolName, shortcut: string): Action => ({
  id: `tool.${name}`,
  label: name,
  shortcut,
  bar: "tool",
  pressed: ({ interaction }) => interaction.tool === name,
  run: () => ({ tool: name }),
});

export const actions: Action[] = [
  {
    id: "mode.edit",
    label: "Edit",
    bar: "mode",
    pressed: ({ session }) => !session.inControl,
    run: () => ({ mode: "edit" }),
  },
  {
    // Control mode: the simulation moves the trains. It ends only once
    // every train stands.
    id: "mode.control",
    label: "Control",
    bar: "mode",
    pressed: ({ session }) => session.inControl,
    run: () => ({ mode: "control" }),
  },
  tool("Select", "v"),
  tool("Pan", "h"),
  { ...tool("Draw", "b"), mode: "edit" },
  {
    id: "undo",
    label: "Undo",
    shortcut: "Mod+z",
    bar: "history",
    disabled: ({ session }) => (session.canUndo ? null : "Nothing to undo"),
    run: () => ({ command: "Undo" }),
  },
  {
    id: "redo",
    label: "Redo",
    shortcut: "Mod+Shift+z",
    bar: "history",
    disabled: ({ session }) => (session.canRedo ? null : "Nothing to redo"),
    run: () => ({ command: "Redo" }),
  },
  {
    // Saving a layout without unsaved changes does nothing, and the key
    // must not fall through to the browser's own save.
    id: "layout.save",
    label: "Save",
    shortcut: "Mod+s",
    bar: "layout",
    run: () => ({ store: "save" }),
  },
  {
    id: "layout.revert",
    label: "Revert",
    bar: "layout",
    mode: "edit",
    disabled: ({ session }) => (session.dirty ? null : "No unsaved changes"),
    run: () => ({ store: "revert" }),
  },
  {
    id: "block.add",
    label: "Add block",
    mode: "edit",
    run: ({ context }) =>
      context?.section
        ? {
            command: addBlock(context.section),
            // The tracks are a block now: it is what stays selected.
            select: (created) => {
              const block = created.find((element) => "Block" in element);
              return block ? { Element: block } : null;
            },
          }
        : null,
  },
  {
    id: "track.delete",
    mode: "edit",
    label: (ctx) => `Delete ${count(tracks(ctx).length, "track")}`,
    shortcut: "Delete",
    run: (ctx) => {
      const removed = tracks(ctx);
      return removed.length ? { command: { RemoveTracks: removed } } : null;
    },
  },
  {
    // The tracks the selection covers, or those of the blocks it covers
    // where it covers no track, are carried to another place.
    id: "track.move",
    mode: "edit",
    label: "Move",
    shortcut: "m",
    run: (ctx) => {
      const wholeBlocks = new Set(blocks(ctx));
      const moved = tracks(ctx).length
        ? tracks(ctx)
        : ctx.session
            .view()
            .blocks.filter(({ id }) => wholeBlocks.has(id))
            .flatMap((block) => block.tracks);
      if (moved.length === 0) return null;
      const whole = tracks(ctx).length === 0;
      const held = new Set(moved);
      return {
        place: {
          prompt: "Move the pointer to where it goes, and press",
          holds: ctx.session
            .view()
            .tracks.filter(({ id }) => held.has(id))
            .map(({ centre }) => centre),
          next: (dx, dy) => ({
            command: { MoveTracks: { tracks: moved, dx, dy } },
            // What was selected stays selected where it now is.
            select: (created) => {
              const made = <T>(pick: (element: Element) => T | null) =>
                created.map(pick).filter((found): found is T => found !== null);
              const block = created.filter((element) => "Block" in element);
              if (whole && block.length === 1) return { Element: block[0] };
              return {
                Tracks: made((element) => ("Track" in element ? element.Track : null)),
              };
            },
          }),
        },
      };
    },
  },
  {
    id: "block.remove",
    mode: "edit",
    label: (ctx) => `Remove ${count(blocks(ctx).length, "block")}`,
    shortcut: "Delete",
    run: (ctx) => {
      const removed = blocks(ctx);
      return removed.length
        ? { command: batch(removed.map((block) => ({ RemoveBlock: block }))) }
        : null;
    },
  },
  {
    // The one track the selection covers takes a marker, if it has none.
    id: "marker.add",
    mode: "edit",
    label: "Add marker",
    run: (ctx) => {
      const [track, ...more] = tracks(ctx);
      if (track === undefined || more.length) return null;
      const marked = [...(ctx.context?.covered ?? []), ...(ctx.context?.related ?? [])]
        .some((element) => "Marker" in element && element.Marker === track);
      if (marked) return null;
      return {
        // A marker of no colour is the wildcard.
        command: setMarker(track, "None"),
        select: (created) => {
          const marker = created.find((element) => "Marker" in element);
          return marker ? { Element: marker } : null;
        },
      };
    },
  },
  {
    id: "marker.remove",
    mode: "edit",
    label: (ctx) => `Remove ${count(markers(ctx).length, "marker")}`,
    shortcut: "Delete",
    run: (ctx) => {
      const removed = markers(ctx);
      return removed.length
        ? { command: batch(removed.map((track) => setMarker(track, null))) }
        : null;
    },
  },
  {
    // An open end leads on to another, wherever that lies.
    id: "portal.add",
    mode: "edit",
    label: "Add portal",
    run: (ctx) => {
      const [from, ...more] = covered(ctx, (element) =>
        "OpenEnd" in element ? element.OpenEnd : null,
      );
      if (from === undefined || more.length) return null;
      return {
        pick: {
          prompt: "Choose the open end the portal leads to",
          kinds: ["OpenEnd"],
          next: (element) => {
            if (!("OpenEnd" in element) || element.OpenEnd.track === from.track) {
              return null;
            }
            return {
              command: { AddConnection: { track_a: from, track_b: element.OpenEnd } },
              select: (created) => {
                const portal = created.find((element) => "Portal" in element);
                return portal ? { Element: portal } : null;
              },
            };
          },
        },
      };
    },
  },
  {
    id: "portal.remove",
    mode: "edit",
    label: "Remove portal",
    shortcut: "Delete",
    run: (ctx) => {
      const removed = portals(ctx);
      return removed.length
        ? { command: batch(removed.map((portal) => ({ RemoveConnection: portal }))) }
        : null;
    },
  },
  {
    // A block that is no train's home takes one: a train that has no home
    // yet, or else a new one.
    id: "train.place",
    label: "Place train",
    run: (ctx) => {
      const [block, ...more] = blocks(ctx);
      const homed = ctx.context?.related.some((element) => "Train" in element);
      if (block === undefined || more.length || homed) return null;
      const trains = ctx.session.trains();
      const [id, data] = [...trains].find(([, data]) => !data.home) ?? [
        Math.max(-1, ...trains.keys()) + 1,
        { name: `Train ${trains.size + 1}`, strategy: null, home: null },
      ];
      const home: DirectedBlockID = { block, direction: "Aligned" };
      return {
        command: setTrain(id, { ...data, home }),
        select: () => ({ Element: { Train: id } }),
      };
    },
  },
  {
    // The train's home becomes another block, or the same one the other
    // way round.
    id: "train.home",
    mode: "edit",
    label: "Move home",
    shortcut: "h",
    run: (ctx) => {
      const [id, data] = train(ctx) ?? [];
      if (id === undefined || !data) return null;
      return { pick: homePick(id, data, ctx.session) };
    },
  },
  {
    // A train set elsewhere on the table: what is recorded of where it
    // stands is changed, and the layout is not.
    id: "train.relocate",
    mode: "edit",
    label: "Put on another block",
    shortcut: "m",
    run: (ctx) => {
      const [id] = train(ctx) ?? [];
      const placed = ctx.session.placed().find((one) => one.id === id);
      return placed ? { pick: relocatePick(placed, ctx.session) } : null;
    },
  },
  {
    // The train is given a block to drive to, reached any way round, or a
    // marker to stop its sensor on.
    id: "train.send",
    mode: "control",
    label: "Send to block or marker",
    shortcut: "g",
    run: (ctx) => {
      const train = controlled(ctx);
      return train && { pick: sendPick(train, ctx.session) };
    },
  },
  {
    // The legs already committed are still driven to their end.
    id: "train.halt",
    mode: "control",
    label: "Clear destination",
    run: (ctx) => {
      const train = controlled(ctx);
      return train?.destination
        ? { control: { ClearDestination: { train: train.id } } }
        : null;
    },
  },
  {
    id: "train.strategy",
    mode: "control",
    label: (ctx) =>
      controlled(ctx)?.strategy_running ? "Pause strategy" : "Start strategy",
    run: (ctx) => {
      const train = controlled(ctx);
      if (!train?.has_strategy) return null;
      return {
        control: train.strategy_running
          ? { PauseStrategy: { train: train.id } }
          : { StartStrategy: { train: train.id } },
      };
    },
  },
  {
    // A train moved by hand: the simulation is told where it stands now.
    id: "train.put",
    mode: "control",
    label: "Put on another block",
    shortcut: "m",
    disabled: (ctx) => (controlled(ctx)?.driving ? "The train is driving" : null),
    run: (ctx) => {
      const train = controlled(ctx);
      if (!train) return null;
      return {
        pick: {
          prompt: `Choose the marker ${train.name}'s sensor is on`,
          carries: { train: train.id, part: "symbol" },
          kinds: ["Marker"],
          next: (element) => {
            const block = putAt(ctx.session, element);
            const now = train.position;
            const there =
              block?.block === now.block &&
              block.direction === now.direction &&
              block.facing === now.facing;
            return block && !there
              ? { control: { RelocateTrain: { train: train.id, block } } }
              : null;
          },
        },
      };
    },
  },
  {
    // A switch goes on to its next branch.
    id: "switch.throw",
    mode: "control",
    label: "Throw switch",
    shortcut: "t",
    disabled: (ctx) =>
      controlledSwitch(ctx)?.held_by != null ? "A train holds the switch" : null,
    run: (ctx) => {
      const found = controlledSwitch(ctx);
      if (!found) return null;
      const at = found.branches.findIndex(
        (branch) => JSON.stringify(branch) === JSON.stringify(found.position),
      );
      const position = found.branches[(at + 1) % found.branches.length];
      return { control: { SetSwitch: { switch: found.id, position } } };
    },
  },
  {
    id: "train.remove",
    label: "Remove train",
    shortcut: "Delete",
    run: (ctx) => {
      const [id] = train(ctx) ?? [];
      return id === undefined ? null : { command: setTrain(id, null) };
    },
  },
];

/** The actions a context offers, each with what a control for it shows. */
export function offers(ctx: ActionContext): Offer[] {
  const mode = ctx.session.inControl ? "control" : "edit";
  return actions.flatMap((action): Offer[] => {
    const foreign = action.mode !== undefined && action.mode !== mode;
    if (foreign && !action.bar) return [];
    const effect = action.run(ctx);
    if (!effect) return [];
    // An action that says for itself whether it can be had is not asked of
    // the layout: undo and redo are the history's, which a mirror lacks.
    const rejected =
      foreign || action.disabled ? null : ctx.interaction.rejection(effect);
    const reason = foreign
      ? mode === "control"
        ? "Not while control runs"
        : "Only while control runs"
      : (action.disabled?.(ctx) ??
        (rejected ? `Rejected: ${JSON.stringify(rejected)}` : null));
    const { label } = action;
    return [
      {
        action,
        label: typeof label === "string" ? label : label(ctx),
        effect,
        pressed: action.pressed?.(ctx) ?? false,
        reason,
      },
    ];
  });
}

/** The shortcut a key event asks for, in the form actions name theirs. */
export function shortcutOf(event: KeyboardEvent): string {
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  const named = key === "Backspace" ? "Delete" : key;
  return [
    event.ctrlKey || event.metaKey ? "Mod+" : "",
    event.shiftKey ? "Shift+" : "",
    named,
  ].join("");
}
