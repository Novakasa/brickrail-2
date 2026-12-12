import type {
  Effect,
  Interaction,
  PickRequest,
  ToolName,
  TrainHandle,
} from "./interaction";
import type { Session } from "./session";
import {
  blocks,
  descriptions,
  endOf,
  headingToward,
  homePick,
  setTrain,
  strategy,
  train,
  tracks,
} from "./subjects";
import type {
  BlockID,
  Destination,
  DirectedBlockID,
  Handle,
  LogicalBlockID,
  SelectionContext,
  Subject,
  SwitchControl,
  TrainControl,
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

/** The one train the selection covers, as control state has it. */
function controlled(ctx: ActionContext): TrainControl | null {
  const [id] = train(ctx) ?? [];
  const trains = ctx.session.controlView()?.trains ?? [];
  return trains.find((one) => one.id === id) ?? null;
}

/** The one switch the selection covers, as control state has it. */
function controlledSwitch(ctx: ActionContext): SwitchControl | null {
  const [found, ...more] = ctx.context?.covered ?? [];
  if (!found || more.length || !("Switch" in found)) return null;
  const id = found.Switch;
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

/**
 * A block reached so that the train stands facing forward with its sensor
 * past one of its endpoint markers, out of the block: marker B, on the last
 * track of its section, travelling with the section, or marker A, on the
 * first, travelling against it. A train that comes in the other way, facing
 * backward, has its sensor at the same marker on the side inside the block,
 * and gets there by reversing where it stands.
 */
const sensorAt = (block: BlockID, end: "A" | "B"): Destination =>
  headed({ block, direction: headingToward(end) });

/** The destination a handle stands for: a block, or one of its endpoint markers. */
function destinationOf(session: Session, handle: Handle): Destination | null {
  if ("Block" in handle) return anyWay(handle.Block);
  if (!("Marker" in handle)) return null;
  const at = endOf(session, handle.Marker);
  return at && sensorAt(at.block, at.end);
}

/**
 * Where a train is put by the handle it is relocated to: at one of a
 * block's endpoint markers, facing forward with its sensor past that marker.
 * A block alone does not say which way round.
 */
export function putAt(session: Session, handle: Handle): LogicalBlockID | null {
  if (!("Marker" in handle)) return null;
  const at = endOf(session, handle.Marker);
  return (
    at && { block: at.block, direction: headingToward(at.end), facing: "Forward" }
  );
}

/**
 * Asks where a train stands, in edit mode: a change to what is recorded of
 * the table, not to the layout. Where it stands already is nowhere to put it.
 */
const relocatePick = (train: TrainControl, session: Session): PickRequest => ({
  prompt: `Choose the marker ${train.name}'s sensor is on`,
  carries: { train: train.id, by: "Symbol" },
  kinds: ["Marker"],
  next: (handle) => {
    const block = putAt(session, handle);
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
  carries: { train: train.id, by: "Symbol" },
  kinds: ["Block", "Marker"],
  next: (handle) => {
    const destination = destinationOf(session, handle);
    const there = destination && reached(destination, train.position);
    return destination && (train.driving || !there)
      ? { control: { SetDestination: { train: train.id, destination } } }
      : null;
  },
});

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
  by: TrainHandle,
): PickRequest | null {
  if (by === "HomeRing") {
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

/** The actions that belong to no one kind of subject. */
const general: Action[] = [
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
              const made = <T>(pick: (subject: Subject) => T | null) =>
                created.map(pick).filter((found): found is T => found !== null);
              const block = created.filter((subject) => "Block" in subject);
              if (whole && block.length === 1) return { Subject: block[0] };
              return {
                Tracks: made((subject) => ("Track" in subject ? subject.Track : null)),
              };
            },
          }),
        },
      };
    },
  },
  {
    // A block that is no train's home takes one: a train that has no home
    // yet, or else a new one.
    id: "train.place",
    label: "Place train",
    run: (ctx) => {
      const [block, ...more] = blocks(ctx);
      const homed = ctx.context?.related.some((subject) => "Train" in subject);
      if (block === undefined || more.length || homed) return null;
      const trains = ctx.session.trains();
      const [id, data] = [...trains].find(([, data]) => !data.home) ?? [
        Math.max(-1, ...trains.keys()) + 1,
        { name: `Train ${trains.size + 1}`, strategy: null, home: null },
      ];
      const home: DirectedBlockID = { block, direction: "Aligned" };
      return {
        command: setTrain(id, { ...data, home }),
        select: () => ({ Subject: { Train: id } }),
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
          carries: { train: train.id, by: "Symbol" },
          kinds: ["Marker"],
          next: (handle) => {
            const block = putAt(ctx.session, handle);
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
    // The strategy every train without one of its own follows.
    id: "strategy.default",
    label: (ctx) =>
      ctx.session.definitions().default_strategy === strategy(ctx)
        ? "Stop being the default"
        : "Make the default",
    run: (ctx) => {
      const id = strategy(ctx);
      if (id === null) return null;
      const is = ctx.session.definitions().default_strategy === id;
      return { command: { SetDefaultStrategy: is ? null : id } };
    },
  },
];

/**
 * Every action there is: those of no one kind, then for each kind of
 * subject the one that creates it and the one that removes it.
 */
export const actions: Action[] = [
  ...general,
  ...Object.values(descriptions).flatMap(({ create, remove }) =>
    [create, remove].filter((action) => action !== undefined),
  ),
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
