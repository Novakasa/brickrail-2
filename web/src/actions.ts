import type { Effect, Interaction, ToolName } from "./interaction";
import type { Session } from "./session";
import type {
  BlockID,
  DirectedBlockID,
  DirectedTrackID,
  Element,
  LayoutCommand,
  SelectionContext,
  TrackID,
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
  /** Offered in every context: it sits in the toolbar. */
  global?: boolean;
  /** Whether a control for it shows as pressed. */
  pressed?: (ctx: ActionContext) => boolean;
  /** Why it cannot be had just now though it applies, or `null`. */
  disabled?: (ctx: ActionContext) => string | null;
  run(ctx: ActionContext): Effect | null;
};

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

/** The one train the selection covers, with its definition. */
function train(ctx: ActionContext): [TrainID, TrainData] | null {
  const [id, ...more] = covered(ctx, (element) =>
    "Train" in element ? element.Train : null,
  );
  const data = id === undefined ? undefined : ctx.session.trains().get(id);
  return data && more.length === 0 ? [id, data] : null;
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

const setTrain = (train: TrainID, data: TrainData | null): LayoutCommand => ({
  SetTrain: { train, data },
});

const tool = (name: ToolName, shortcut: string): Action => ({
  id: `tool.${name}`,
  label: name,
  shortcut,
  global: true,
  pressed: ({ interaction }) => interaction.tool === name,
  run: () => ({ tool: name }),
});

export const actions: Action[] = [
  tool("Select", "v"),
  tool("Draw", "b"),
  tool("Pan", "h"),
  {
    id: "undo",
    label: "Undo",
    shortcut: "Mod+z",
    global: true,
    disabled: ({ session }) => (session.canUndo ? null : "Nothing to undo"),
    run: () => ({ command: "Undo" }),
  },
  {
    id: "redo",
    label: "Redo",
    shortcut: "Mod+Shift+z",
    global: true,
    disabled: ({ session }) => (session.canRedo ? null : "Nothing to redo"),
    run: () => ({ command: "Redo" }),
  },
  {
    id: "block.add",
    label: "Add block",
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
    label: (ctx) => `Delete ${count(tracks(ctx).length, "track")}`,
    shortcut: "Delete",
    run: (ctx) => {
      const removed = tracks(ctx);
      return removed.length ? { command: { RemoveTracks: removed } } : null;
    },
  },
  {
    id: "block.remove",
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
    id: "train.reverse",
    label: "Reverse train",
    run: (ctx) => {
      const [id, data] = train(ctx) ?? [];
      if (id === undefined || !data?.home) return null;
      const direction = data.home.direction === "Aligned" ? "Against" : "Aligned";
      return { command: setTrain(id, { ...data, home: { ...data.home, direction } }) };
    },
  },
  {
    id: "train.relocate",
    label: "Move to another block",
    run: (ctx) => {
      const [id, data] = train(ctx) ?? [];
      if (id === undefined || !data) return null;
      return {
        pick: {
          prompt: `Choose the block ${data.name} moves to`,
          kinds: ["Block"],
          next: (element) => {
            if (!("Block" in element) || element.Block === data.home?.block) {
              return null;
            }
            const home: DirectedBlockID = {
              block: element.Block,
              direction: data.home?.direction ?? "Aligned",
            };
            return { command: setTrain(id, { ...data, home }) };
          },
        },
      };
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
  return actions.flatMap((action): Offer[] => {
    const effect = action.run(ctx);
    if (!effect) return [];
    // An action that says for itself whether it can be had is not asked of
    // the layout: undo and redo are the history's, which a mirror lacks.
    const rejected = action.disabled ? null : ctx.interaction.rejection(effect);
    const reason =
      action.disabled?.(ctx) ??
      (rejected ? `Rejected: ${JSON.stringify(rejected)}` : null);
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
