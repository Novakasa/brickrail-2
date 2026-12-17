import type { Action, ActionContext } from "./actions";
import { same, type PickRequest, type SubjectKind } from "./interaction";
import type { Session } from "./session";
import { given, NO_TEXT, t, verbatim, type Text } from "./text";
import type {
  BlockData,
  BlockDirection,
  BlockID,
  Compass,
  Destination,
  DestinationID,
  DirectedBlockID,
  DirectedTrackID,
  Duration,
  LayoutCommand,
  LogicalBlockID,
  Policy,
  Strategy,
  StrategyID,
  SwitchControl,
  Subject,
  TrackConnectionID,
  TrackID,
  TrainControl,
  TrainData,
  TrainID,
} from "./types";

/**
 * One part of a subject that the user can change: its value and, for a new
 * value, the layout command that sets it, or `null` for a value that is
 * none. Its kind decides the control it shows as. See "Fields" in
 * `docs/design/interaction.md`.
 */
export type Field = { label: Text } & (
  | { kind: "text"; value: string; set(value: string): LayoutCommand | null }
  | { kind: "toggle"; value: boolean; set(value: boolean): LayoutCommand | null }
  | {
      kind: "choice";
      value: string;
      options: { value: string; label: Text }[];
      set(value: string): LayoutCommand | null;
    }
  | {
      /** Another subject, shown as a panel handle for it. */
      kind: "reference";
      /** The kind of subject it names. */
      of: SubjectKind;
      value: Subject | null;
      /**
       * The subject that stands in while it names nothing, such as the
       * default strategy for a train with none of its own. It shows as the
       * panel handle; the field still names nothing.
       */
      fallback?: Subject | null;
      /**
       * What naming nothing is called. The panel handle of the subject
       * that stands in shows inside it.
       */
      none?: Text;
      /** The subjects it can be set to from the panel. */
      options: Subject[];
      /**
       * Why it has no options, where it may have none. Its control then
       * shows disabled, with this as the reason.
       */
      unavailable?: Text;
      /** The pick request that sets it on the canvas. */
      pick?: PickRequest;
      /**
       * What the control that starts the pick says, where the pick is not
       * of the kind of subject the field names.
       */
      pickLabel?: Text;
      /** What the pick does, where its label cannot say all of it. */
      pickHint?: Text;
      /** Whether it can be set to nothing. */
      optional: boolean;
      set(value: Subject | null): LayoutCommand | null;
    }
  | {
      kind: "list";
      rows: Row[];
      /** The field that adds a row once it is set. */
      add: Field | null;
      /**
       * The command that takes out every row that names `subject`, or
       * `null` where none does.
       */
      without(subject: Subject): LayoutCommand | null;
    }
);

/**
 * The references `from` holds to `to`: how many of its fields name it, rows
 * of a list each counted, and the command that takes them all out, or `null`
 * where they cannot be taken out. Also whether a field of `from` shows `to`
 * as its panel handle, which one that names nothing does for the subject
 * standing in.
 */
export function referencesTo(
  from: Subject,
  to: Subject,
  session: Session,
): { count: number; shown: boolean; remove: LayoutCommand | null } {
  const names = (field: Field) =>
    field.kind === "reference" && field.value !== null && same(field.value, to);
  let count = 0;
  let shown = false;
  const removes: (LayoutCommand | null)[] = [];
  for (const field of fieldsOf(from, session)) {
    if (names(field) && field.kind === "reference") {
      count += 1;
      removes.push(field.optional ? field.set(null) : null);
    } else if (field.kind === "reference") {
      shown ||= field.value === null && !!field.fallback && same(field.fallback, to);
    } else if (field.kind === "list") {
      const rows = field.rows.filter((row) => row.fields.some(names)).length;
      if (rows === 0) continue;
      count += rows;
      removes.push(field.without(to));
    }
  }
  // A command stands for one field, and those of two fields do not combine.
  return {
    count,
    shown: shown || count > 0,
    remove: removes.length === 1 ? removes[0] : null,
  };
}

/** A row of a list: its fields, and the commands that take it out or move it. */
export type Row = {
  key: string;
  fields: Field[];
  remove: LayoutCommand | null;
  up?: LayoutCommand | null;
  down?: LayoutCommand | null;
};

/** A part of a status slot: words, or a subject shown as its panel handle. */
export type StatusPart = Text | Subject;

/** One piece of a subject's status: what it is the state of, and that state. */
export type StatusSlot = { label: Text; parts: StatusPart[] };

/**
 * A kind of subject as the UI describes it, once, for every panel to read:
 * what it is called, its fields, its marks, the action that creates it and
 * what removing it is.
 */
export type Description = {
  /** What the kind is called, and several of it. */
  name: Text;
  plural: Text;
  /**
   * What makes the kind one the user names. Every subject of a named kind
   * has a name and no two of the kind share theirs; a kind without this has
   * no names at all. The name field, what a subject is called and the name
   * a new one is given all come from it.
   */
  named?: Naming;
  /**
   * What control state says of a subject, in slots that each say one thing
   * whatever the others say. Nothing in edit mode.
   */
  status?(subject: Subject, session: Session): StatusSlot[];
  fields?(subject: Subject, session: Session): Field[];
  /** Short flags that say what the title does not. Derived, never stored. */
  marks?(subject: Subject, session: Session): Text[];
  /** The subjects of the kind, where the inventory lists it. */
  listed?(session: Session): Subject[];
  create?: Action;
  /**
   * The command that removes what the selection covers of the kind, or
   * `null` where it covers none.
   */
  remove?(ctx: ActionContext): LayoutCommand | null;
  /**
   * What removing is called on a set of tracks, which may cover several
   * kinds and takes each away on its own. A lone subject is just deleted.
   */
  removeLabel?(ctx: ActionContext): Text;
};

/** How a kind is named: see `Description.named`. */
export type Naming = {
  /** The name of one subject of the kind. */
  of(subject: Subject, session: Session): string | undefined;
  /** The command that gives it another name. */
  rename(subject: Subject, session: Session, name: string): LayoutCommand | null;
  /** The entry a new one's name is made from, with a number. */
  fresh: NewName;
};
type NewName =
  | "block.new_name"
  | "train.new_name"
  | "destination.new_name"
  | "strategy.new_name";

/**
 * The naming of a kind whose definition holds the name: `found` gives a
 * subject's definition and the command that sets it, or `null` for a subject
 * of another kind or one the layout lacks.
 */
const naming = <D extends { name: string }>(
  fresh: NewName,
  found: (subject: Subject, session: Session) => [D, (data: D) => LayoutCommand] | null,
): Naming => ({
  fresh,
  of: (subject, session) => found(subject, session)?.[0].name,
  rename: (subject, session, name) => {
    const [data, set] = found(subject, session) ?? [];
    return data && set ? set({ ...data, name }) : null;
  },
});

const covered = <T>(ctx: ActionContext, pick: (subject: Subject) => T | null) =>
  (ctx.context?.covered ?? [])
    .map(pick)
    .filter((found): found is T => found !== null);
export const tracks = (ctx: ActionContext): TrackID[] =>
  covered(ctx, (subject) => ("Track" in subject ? subject.Track : null));
export const blocks = (ctx: ActionContext): BlockID[] =>
  covered(ctx, (subject) => ("Block" in subject ? subject.Block : null));
const markers = (ctx: ActionContext): TrackID[] =>
  covered(ctx, (subject) => ("Marker" in subject ? subject.Marker : null));
const portals = (ctx: ActionContext): TrackConnectionID[] =>
  covered(ctx, (subject) => ("Connection" in subject ? subject.Connection : null));

/** The one subject the selection covers, if it is of a kind. */
function only<T>(ctx: ActionContext, pick: (subject: Subject) => T | null): T | null {
  const all = ctx.context?.covered ?? [];
  return all.length === 1 ? pick(all[0]) : null;
}

/** The one train the selection covers, with its definition. */
export function train(ctx: ActionContext): [TrainID, TrainData] | null {
  const id = only(ctx, (subject) => ("Train" in subject ? subject.Train : null));
  const data = id === null ? undefined : ctx.session.trains().get(id);
  return id !== null && data ? [id, data] : null;
}

const batch = (commands: LayoutCommand[]): LayoutCommand =>
  commands.length === 1 ? commands[0] : { Batch: commands };

/**
 * The name a new subject of a named kind is given: the numbered one with
 * the first number none of the kind has yet.
 */
export function newName(kind: SubjectKind, session: Session): string {
  const { named, listed } = descriptions[kind];
  if (!named) return "";
  const taken = new Set(listed?.(session).map((subject) => named.of(subject, session)));
  let n = 1;
  while (taken.has(given(named.fresh, n))) n += 1;
  return given(named.fresh, n);
}

/**
 * The fields of a subject: its name, where its kind is a named one, then
 * those of its kind. A name is never empty.
 */
export function fieldsOf(subject: Subject, session: Session): Field[] {
  const { named, fields } = descriptions[Object.keys(subject)[0] as SubjectKind];
  const name = named?.of(subject, session);
  return [
    ...(named && name !== undefined
      ? [
          text(t("field.name"), name, (to) =>
            to.trim() ? named.rename(subject, session, to.trim()) : null,
          ),
        ]
      : []),
    ...(fields?.(subject, session) ?? []),
  ];
}

/** A new block over a section. */
const addBlock = (section: DirectedTrackID[], session: Session): LayoutCommand => ({
  AddBlock: {
    name: newName("Block", session),
    section,
    aligned: { passthrough_speed: null },
    against: { passthrough_speed: null },
    passthrough_only: [],
    non_reversible: false,
  },
});

const setMarker = (track: TrackID, color: string | null): LayoutCommand => ({
  SetMarker: { track, marker: color === null ? null : { color } },
});

export const setTrain = (train: TrainID, data: TrainData | null): LayoutCommand => ({
  SetTrain: { train, data },
});

export const setDestination = (
  destination: DestinationID,
  data: Destination | null,
): LayoutCommand => ({ SetDestination: { destination, data } });

const setStrategy = (strategy: StrategyID, data: Strategy | null): LayoutCommand => ({
  SetStrategy: { strategy, data },
});

/** An id no entry of a map has yet. */
export const fresh = (taken: Record<string, unknown>): number =>
  Math.max(-1, ...Object.keys(taken).map(Number)) + 1;

/**
 * A new destination that names one block, reached with a heading or any way
 * round. Its name says which block, and which heading where it has one: the
 * user's to change from then on, and not kept in step with the block.
 */
export function destinationOfBlock(
  block: BlockID,
  heading: BlockDirection | null,
  session: Session,
): Destination {
  const { blocks, destinations } = session.definitions();
  const headings = session.view().blocks.find(({ id }) => id === block)?.headings;
  const of = blocks[block]?.name ?? "";
  const toward = heading && headings?.[heading === "Aligned" ? "aligned" : "against"];
  const base = toward
    ? given(
        "destination.block_name.heading",
        of,
        given(`compass.${toward.toLowerCase() as Lowercase<Compass>}`),
      )
    : of;
  const taken = new Set(Object.values(destinations).map(({ name }) => name));
  let name = base;
  for (let n = 2; taken.has(name); n += 1) name = given("destination.block_name.again", base, n);
  return { name, blocks: { [block]: heading } };
}

/** The destination that names just this block, reached this way, if any. */
function destinationJust(
  block: BlockID,
  heading: BlockDirection | null,
  session: Session,
): DestinationID | null {
  const found = Object.entries(session.definitions().destinations).find(
    ([, { blocks }]) => Object.keys(blocks).length === 1 && blocks[block] === heading,
  );
  return found ? Number(found[0]) : null;
}

/** The block a marker is an endpoint marker of, and which end it is at. */
export function endOf(
  session: Session,
  marker: TrackID,
): { block: BlockID; end: "A" | "B" } | null {
  for (const { id, tracks } of session.view().blocks) {
    if (tracks[0] === marker) return { block: id, end: "A" };
    if (tracks[tracks.length - 1] === marker) return { block: id, end: "B" };
  }
  return null;
}

/**
 * The heading toward an end of a block: the way a train travels that stands
 * facing forward with its sensor past the endpoint marker there.
 */
export const headingToward = (end: "A" | "B"): BlockDirection =>
  end === "B" ? "Aligned" : "Against";

/**
 * The heading of a train that stands in a logical block: the direction it
 * would travel there facing forward.
 */
const headingOf = ({ direction, facing }: LogicalBlockID): BlockDirection =>
  (direction === "Aligned") === (facing === "Forward") ? "Aligned" : "Against";

/**
 * Asks for a block a train is to stand in: the block's handle stands for
 * the block any way round, an endpoint marker for the block with the heading
 * toward that end.
 */
const blockPick = (
  prompt: Text,
  session: Session,
  next: (block: BlockID, heading: BlockDirection | null) => LayoutCommand | null,
  select?: (created: Subject[]) => { Subject: Subject } | null,
): PickRequest => ({
  prompt,
  kinds: ["Block", "Marker"],
  next: (handle) => {
    const at = "Marker" in handle ? endOf(session, handle.Marker) : null;
    const command =
      "Block" in handle
        ? next(handle.Block, null)
        : at && next(at.block, headingToward(at.end));
    return command && { command, select };
  },
});

/**
 * Asks where a train's home becomes: one of a block's endpoint markers, for
 * the train to stand at home with its sensor past that marker. A block alone
 * does not say which way round. The home it has is nowhere to move it.
 */
export const homePick = (id: TrainID, data: TrainData, session: Session): PickRequest => ({
  prompt: t("action.train.home.prompt", data.name),
  carries: { train: id, by: "HomeRing" },
  kinds: ["Marker"],
  next: (handle) => {
    const at = "Marker" in handle ? endOf(session, handle.Marker) : null;
    if (!at) return null;
    const home: DirectedBlockID = { block: at.block, direction: headingToward(at.end) };
    return home.block === data.home?.block && home.direction === data.home.direction
      ? null
      : { command: setTrain(id, { ...data, home }) };
  },
});

/** The first subject of a kind among those a command created, selected. */
const selectCreated = (kind: SubjectKind) => (created: Subject[]) => {
  const made = created.find((subject) => kind in subject);
  return made ? { Subject: made } : null;
};

const text = (
  label: Text,
  value: string,
  set: (value: string) => LayoutCommand | null,
): Field => ({ kind: "text", label, value, set });

/** The colours a marker can have, as a choice has them. */
const MARKER_COLOURS: { value: string; label: Text }[] = [
  { value: "None", label: t("colour.any") },
  { value: "Red", label: t("colour.red") },
  { value: "Yellow", label: t("colour.yellow") },
  { value: "Green", label: t("colour.green") },
  { value: "Blue", label: t("colour.blue") },
  { value: "Cyan", label: t("colour.cyan") },
  { value: "White", label: t("colour.white") },
  { value: "Black", label: t("colour.black") },
];

const COMPASS: Record<Compass, Text> = {
  N: t("compass.n"),
  NE: t("compass.ne"),
  E: t("compass.e"),
  SE: t("compass.se"),
  S: t("compass.s"),
  SW: t("compass.sw"),
  W: t("compass.w"),
  NW: t("compass.nw"),
};

/** Where the branch a switch is set to leads. */
const TURN: Record<SwitchControl["turn"], Text> = {
  Straight: t("switch.turn.straight"),
  Left: t("switch.turn.left"),
  Right: t("switch.turn.right"),
};

/**
 * How a destination's block is reached, as a choice has it: any way round,
 * or with one of the block's two headings, each named by the way a train
 * standing there with it points.
 */
function ways(block: BlockID, session: Session): { value: string; label: Text }[] {
  const headings = session.view().blocks.find(({ id }) => id === block)?.headings;
  return [
    { value: "Any", label: t("way.any") },
    ...(headings
      ? [
          { value: "Against", label: COMPASS[headings.against] },
          { value: "Aligned", label: COMPASS[headings.aligned] },
        ]
      : []),
  ];
}

/**
 * Which way round a train may wait in a block: either, one of the block's
 * two headings, each named by the way a train standing there with it
 * points, or neither. The block is passthrough-only for the other headings.
 * And whether a train may reverse in it.
 */
function blockFields(block: BlockID, session: Session): Field[] {
  const data = session.definitions().blocks[block];
  const headings = session.view().blocks.find(({ id }) => id === block)?.headings;
  if (!data || !headings) return [];
  const waits = (heading: BlockDirection) => !data.passthrough_only.includes(heading);
  const value =
    waits("Aligned") && waits("Against")
      ? "Either"
      : waits("Aligned")
        ? "Aligned"
        : waits("Against")
          ? "Against"
          : "Neither";
  const set = (passthrough_only: BlockDirection[]): LayoutCommand => ({
    SetBlock: { block, data: { ...data, passthrough_only } },
  });
  return [
    {
      kind: "choice",
      label: t("field.block.waiting"),
      value,
      options: [
        { value: "Either", label: t("field.block.waiting.either") },
        {
          value: "Against",
          label: t("field.block.waiting.facing", COMPASS[headings.against]),
        },
        {
          value: "Aligned",
          label: t("field.block.waiting.facing", COMPASS[headings.aligned]),
        },
        { value: "Neither", label: t("field.block.waiting.never") },
      ],
      set: (way) =>
        set(
          way === "Either"
            ? []
            : way === "Aligned"
              ? ["Against"]
              : way === "Against"
                ? ["Aligned"]
                : ["Aligned", "Against"],
        ),
    },
    {
      kind: "toggle",
      label: t("field.block.reversing"),
      value: !data.non_reversible,
      set: (allowed) => ({
        SetBlock: { block, data: { ...data, non_reversible: !allowed } },
      }),
    },
  ];
}

const seconds = ({ secs, nanos }: Duration) => String(secs + nanos / 1e9);
function duration(value: string): Duration | null {
  const length = Number(value);
  if (value.trim() === "" || !Number.isFinite(length) || length < 0) return null;
  const secs = Math.floor(length);
  return { secs, nanos: Math.round((length - secs) * 1e9) };
}

/** A policy taken apart, whichever it is, and put together again. */
type PolicyParts = {
  kind: "Schedule" | "Random";
  destinations: DestinationID[];
  dwell: Duration;
  seed: number;
};
const parts = (policy: Policy): PolicyParts =>
  "Schedule" in policy
    ? { kind: "Schedule", seed: 0, ...policy.Schedule }
    : { kind: "Random", ...policy.Random };
const policy = ({ kind, destinations, dwell, seed }: PolicyParts): Policy =>
  kind === "Schedule"
    ? { Schedule: { destinations, dwell } }
    : { Random: { destinations, dwell, seed } };

function markerFields(track: TrackID, session: Session): Field[] {
  const data = session.definitions().markers[track];
  if (!data) return [];
  return [
    {
      kind: "choice",
      label: t("field.colour"),
      value: data.color,
      options: MARKER_COLOURS,
      set: (color) => setMarker(track, color),
    },
  ];
}

function trainFields(id: TrainID, session: Session): Field[] {
  const data = session.trains().get(id);
  if (!data) return [];
  const { strategies, default_strategy } = session.definitions();
  return [
    {
      kind: "reference",
      of: "Strategy",
      label: t("field.train.strategy"),
      value: data.strategy === null ? null : { Strategy: data.strategy },
      fallback: default_strategy === null ? null : { Strategy: default_strategy },
      none: t("field.train.strategy.none"),
      options: Object.keys(strategies).map((key) => ({ Strategy: Number(key) })),
      optional: true,
      set: (subject) =>
        subject === null
          ? setTrain(id, { ...data, strategy: null })
          : "Strategy" in subject
            ? setTrain(id, { ...data, strategy: subject.Strategy })
            : null,
    },
    {
      kind: "reference",
      of: "Block",
      label: t("field.train.home"),
      value: data.home ? { Block: data.home.block } : null,
      none: t("field.train.home.none"),
      options: [],
      pick: homePick(id, data, session),
      optional: true,
      set: (subject) => (subject === null ? setTrain(id, { ...data, home: null }) : null),
    },
  ];
}

/**
 * A train's status, a slot for each thing that has a state of its own: the
 * leg it is on, the plan it has and the strategy it follows. Every slot
 * shows whatever its state is, the lack of a plan or a strategy too.
 */
function trainStatus(id: TrainID, session: Session): StatusSlot[] {
  const train = session.controlView()?.trains.find((one) => one.id === id);
  if (!train) return [];
  // A block, with the heading a train has or is to have there where one
  // is known.
  const block = (block: BlockID, heading: BlockDirection | null): StatusPart[] => {
    const headings = session.view().blocks.find(({ id }) => id === block)?.headings;
    if (!headings || heading === null) return [{ Block: block }];
    const compass = heading === "Aligned" ? headings.aligned : headings.against;
    return [{ Block: block }, t("train.status.heading", COMPASS[compass])];
  };
  const standing = (at: LogicalBlockID) => block(at.block, headingOf(at));
  // The strategy it follows: its own, or else the layout's default.
  const strategy =
    session.trains().get(id)?.strategy ?? session.definitions().default_strategy;
  // Where it is bound for: the destination its plan serves, or the blocks
  // it was sent to directly.
  const bound = ({ destination_source, destination }: TrainControl): StatusPart[] => {
    if (destination_source !== null) return [{ Destination: destination_source }];
    const blocks = Object.entries(destination ?? {});
    return blocks.length === 1
      ? block(...blocks[0])
      : blocks.map(([one]) => ({ Block: one }));
  };
  const strategyState =
    train.strategy_status === "Running"
      ? train.dwells_until !== null
        ? t("train.status.strategy.dwelling")
        : t("train.status.strategy.running")
      : train.strategy_status === "Failed"
        ? t("train.status.strategy.failed")
        : t("train.status.strategy.paused");
  return [
    {
      label: t("train.status.leg"),
      parts:
        train.driving && train.leg_to !== null
          ? [t("train.status.driving"), ...standing(train.leg_to)]
          : [t("train.status.standing"), ...standing(train.position)],
    },
    {
      label: t("train.status.plan"),
      parts: train.destination
        ? [t("train.status.bound"), ...bound(train)]
        : [t("train.status.unbound")],
    },
    {
      label: t("train.status.strategy"),
      parts:
        train.has_strategy && strategy !== null
          ? [{ Strategy: strategy }, strategyState]
          : [t("train.status.strategy.none")],
    },
  ];
}

function destinationFields(id: DestinationID, session: Session): Field[] {
  const data = session.definitions().destinations[id];
  if (!data) return [];
  const set = (blocks: Destination["blocks"]) => setDestination(id, { ...data, blocks });
  const without = (block: BlockID) =>
    Object.fromEntries(Object.entries(data.blocks).filter(([key]) => key !== block));
  return [
    {
      kind: "list",
      label: t("field.destination.blocks"),
      rows: Object.entries(data.blocks).map(([block, heading]) => ({
        key: block,
        fields: [
          {
            kind: "reference",
            of: "Block",
            label: NO_TEXT,
            value: { Block: block },
            options: [],
            optional: false,
            set: () => null,
          },
          {
            kind: "choice",
            label: NO_TEXT,
            value: heading ?? "Any",
            options: ways(block, session),
            set: (way) =>
              set({ ...data.blocks, [block]: way === "Any" ? null : (way as BlockDirection) }),
          },
        ],
        remove: set(without(block)),
      })),
      without: (subject) =>
        "Block" in subject && subject.Block in data.blocks
          ? set(without(subject.Block))
          : null,
      add: {
        kind: "reference",
        of: "Block",
        label: t("field.destination.blocks.add"),
        value: null,
        options: [],
        optional: false,
        pick: blockPick(
          t("field.destination.blocks.add.prompt"),
          session,
          (block, heading) =>
            data.blocks[block] === heading ? null : set({ ...data.blocks, [block]: heading }),
        ),
        set: () => null,
      },
    },
  ];
}

function strategyFields(id: StrategyID, session: Session): Field[] {
  const { strategies, destinations } = session.definitions();
  const data = strategies[id];
  if (!data) return [];
  const now = parts(data.policy);
  const set = (change: Partial<PolicyParts>) =>
    setStrategy(id, { ...data, policy: policy({ ...now, ...change }) });
  const scheduled = now.kind === "Schedule";
  const stops = now.destinations;
  const swapped = (i: number, j: number) => {
    const next = [...stops];
    [next[i], next[j]] = [next[j], next[i]];
    return set({ destinations: next });
  };
  const all = Object.keys(destinations).map(Number);
  return [
    {
      kind: "choice",
      label: t("field.strategy.kind"),
      value: now.kind,
      options: [
        { value: "Schedule", label: t("field.strategy.kind.schedule") },
        { value: "Random", label: t("field.strategy.kind.random") },
      ],
      set: (kind) => set({ kind: kind as PolicyParts["kind"] }),
    },
    text(t("field.strategy.dwell"), seconds(now.dwell), (value) => {
      const dwell = duration(value);
      return dwell && set({ dwell });
    }),
    ...(scheduled
      ? []
      : [
          text(t("field.strategy.seed"), String(now.seed), (value) =>
            /^\d+$/.test(value.trim()) ? set({ seed: Number(value) }) : null,
          ),
        ]),
    {
      kind: "list",
      label: scheduled
        ? t("field.strategy.stops")
        : t("field.strategy.destinations"),
      rows: stops.map((stop, at) => ({
        key: `${at}:${stop}`,
        fields: [
          {
            kind: "reference",
            of: "Destination",
            label: NO_TEXT,
            value: { Destination: stop },
            options: [],
            optional: false,
            set: () => null,
          },
        ],
        remove: set({ destinations: stops.filter((_, i) => i !== at) }),
        // The order says something only where the stops are taken in order.
        up: scheduled && at > 0 ? swapped(at, at - 1) : undefined,
        down: scheduled && at < stops.length - 1 ? swapped(at, at + 1) : undefined,
      })),
      without: (subject) =>
        "Destination" in subject && stops.includes(subject.Destination)
          ? set({ destinations: stops.filter((stop) => stop !== subject.Destination) })
          : null,
      add: {
        kind: "reference",
        of: "Destination",
        label: scheduled
          ? t("field.strategy.stops.add")
          : t("field.strategy.destinations.add"),
        value: null,
        // A schedule may stop at a destination again; a set holds it once.
        options: all
          .filter((one) => scheduled || !stops.includes(one))
          .map((one) => ({ Destination: one })),
        unavailable:
          all.length === 0
            ? t("field.strategy.stops.add.none")
            : t("field.strategy.destinations.add.all"),
        // A block stands for the destination that names just it, which is
        // made first where the layout has none.
        pick: blockPick(t("field.strategy.stops.add.prompt"), session, (block, heading) => {
          const known = destinationJust(block, heading, session);
          if (known !== null) {
            return scheduled || !stops.includes(known)
              ? set({ destinations: [...stops, known] })
              : null;
          }
          const made = fresh(destinations);
          return {
            Batch: [
              setDestination(made, destinationOfBlock(block, heading, session)),
              set({ destinations: [...stops, made] }),
            ],
          };
        }),
        pickLabel: scheduled
          ? t("field.strategy.stops.add.block")
          : t("field.strategy.destinations.add.block"),
        pickHint: t("field.strategy.stops.add.block.hint"),
        optional: false,
        set: (subject) =>
          subject && "Destination" in subject
            ? set({ destinations: [...stops, subject.Destination] })
            : null,
      },
    },
  ];
}

/** The description of every kind of subject. */
export const descriptions: Record<SubjectKind, Description> = {
  Track: {
    name: t("kind.track"),
    plural: t("kind.tracks"),
    listed: (session) => session.view().tracks.map(({ id }) => ({ Track: id })),
    removeLabel: (ctx) => t("action.track.delete", tracks(ctx).length),
    remove: (ctx) => {
      const removed = tracks(ctx);
      return removed.length ? { RemoveTracks: removed } : null;
    },
  },
  Block: {
    name: t("kind.block"),
    plural: t("kind.blocks"),
    status: (subject, session) => {
      const found = session
        .controlView()
        ?.blocks.find(({ id }) => "Block" in subject && id === subject.Block);
      if (!found) return [];
      return [
        {
          label: t("block.status.occupancy"),
          parts:
            found.held_by === null
              ? [t("block.status.free")]
              : [t("block.status.held"), { Train: found.held_by }],
        },
      ];
    },
    named: naming<BlockData>("block.new_name", (subject, session) => {
      if (!("Block" in subject)) return null;
      const block = subject.Block;
      const data = session.definitions().blocks[block];
      return data ? [data, (data) => ({ SetBlock: { block, data } })] : null;
    }),
    fields: (subject, session) =>
      "Block" in subject ? blockFields(subject.Block, session) : [],
    create: {
      id: "block.add",
      label: t("action.block.add"),
      mode: "edit",
      run: ({ context, session }) =>
        context?.section
          ? {
              command: addBlock(context.section, session),
              // The tracks are a block now: it is what stays selected.
              select: selectCreated("Block"),
            }
          : null,
    },
    listed: (session) => session.view().blocks.map(({ id }) => ({ Block: id })),
    removeLabel: (ctx) => t("action.block.remove", blocks(ctx).length),
    remove: (ctx) => {
      const removed = blocks(ctx);
      return removed.length
        ? batch(removed.map((block) => ({ RemoveBlock: block })))
        : null;
    },
  },
  Marker: {
    name: t("kind.marker"),
    plural: t("kind.markers"),
    fields: (subject, session) =>
      "Marker" in subject ? markerFields(subject.Marker, session) : [],
    create: {
      // The one track the selection covers takes a marker, if it has none.
      id: "marker.add",
      mode: "edit",
      label: t("action.marker.add"),
      run: (ctx) => {
        const [track, ...more] = tracks(ctx);
        if (track === undefined || more.length) return null;
        if (ctx.session.definitions().markers[track]) return null;
        // A marker of no colour is the wildcard.
        return { command: setMarker(track, "None"), select: selectCreated("Marker") };
      },
    },
    listed: (session) =>
      Object.keys(session.definitions().markers).map((track) => ({ Marker: track })),
    removeLabel: (ctx) => t("action.marker.remove", markers(ctx).length),
    remove: (ctx) => {
      const removed = markers(ctx);
      return removed.length
        ? batch(removed.map((track) => setMarker(track, null)))
        : null;
    },
  },
  Connection: {
    name: t("kind.portal"),
    plural: t("kind.portals"),
    create: {
      // An open end leads on to another, wherever that lies.
      id: "portal.add",
      mode: "edit",
      label: t("action.portal.add"),
      run: (ctx) => {
        const from = only(ctx, (subject) =>
          "OpenEnd" in subject ? subject.OpenEnd : null,
        );
        if (!from) return null;
        return {
          pick: {
            prompt: t("action.portal.add.prompt"),
            kinds: ["OpenEnd"],
            next: (handle) => {
              if (!("OpenEnd" in handle) || handle.OpenEnd.track === from.track) {
                return null;
              }
              return {
                command: { AddConnection: { track_a: from, track_b: handle.OpenEnd } },
                select: selectCreated("Connection"),
              };
            },
          },
        };
      },
    },
    listed: (session) =>
      session.view().portals.map(({ id }) => ({ Connection: id })),
    remove: (ctx) => {
      const removed = portals(ctx);
      return removed.length
        ? batch(removed.map((portal) => ({ RemoveConnection: portal })))
        : null;
    },
  },
  Switch: {
    name: t("kind.switch"),
    plural: t("kind.switches"),
    status: (subject, session) => {
      const found = session
        .controlView()
        ?.switches.find(({ id }) => "Switch" in subject && id === subject.Switch);
      return found
        ? [{ label: t("switch.status.position"), parts: [TURN[found.turn]] }]
        : [];
    },
    listed: (session) =>
      session
        .view()
        .handles.flatMap(({ handle }) => ("Switch" in handle ? [handle] : [])),
  },
  OpenEnd: {
    name: t("kind.open_end"),
    plural: t("kind.open_ends"),
  },
  Cell: {
    name: t("kind.cell"),
    plural: t("kind.cells"),
  },
  Train: {
    name: t("kind.train"),
    plural: t("kind.trains"),
    named: naming<TrainData>("train.new_name", (subject, session) => {
      if (!("Train" in subject)) return null;
      const id = subject.Train;
      const data = session.trains().get(id);
      return data ? [data, (data) => setTrain(id, data)] : null;
    }),
    status: (subject, session) =>
      "Train" in subject ? trainStatus(subject.Train, session) : [],
    fields: (subject, session) =>
      "Train" in subject ? trainFields(subject.Train, session) : [],
    marks: (subject, session) =>
      "Train" in subject && !session.trains().get(subject.Train)?.home
        ? [t("train.mark.not_placed")]
        : [],
    listed: (session) => [...session.trains().keys()].map((id) => ({ Train: id })),
    create: {
      // A train that is not on the layout yet: its home puts it there.
      id: "train.add",
      label: t("action.train.add"),
      run: ({ session }) => {
        const { trains } = session.definitions();
        const id = fresh(trains);
        const name = newName("Train", session);
        return {
          command: setTrain(id, { name, strategy: null, home: null }),
          select: () => ({ Subject: { Train: id } }),
        };
      },
    },
    remove: (ctx) => {
      const [id] = train(ctx) ?? [];
      return id === undefined ? null : setTrain(id, null);
    },
  },
  Destination: {
    name: t("kind.destination"),
    plural: t("kind.destinations"),
    named: naming<Destination>("destination.new_name", (subject, session) => {
      if (!("Destination" in subject)) return null;
      const id = subject.Destination;
      const data = session.definitions().destinations[id];
      return data ? [data, (data) => setDestination(id, data)] : null;
    }),
    fields: (subject, session) =>
      "Destination" in subject ? destinationFields(subject.Destination, session) : [],
    listed: (session) =>
      Object.keys(session.definitions().destinations).map((id) => ({
        Destination: Number(id),
      })),
    create: {
      // A destination names at least one block: it begins with one chosen.
      id: "destination.add",
      label: t("action.destination.add"),
      run: ({ session }) => {
        const id = fresh(session.definitions().destinations);
        return {
          pick: blockPick(
            t("action.destination.add.prompt"),
            session,
            (block, heading) => setDestination(id, destinationOfBlock(block, heading, session)),
            () => ({ Subject: { Destination: id } }),
          ),
        };
      },
    },
    remove: (ctx) => {
      const id = only(ctx, (subject) =>
        "Destination" in subject ? subject.Destination : null,
      );
      return id === null ? null : setDestination(id, null);
    },
  },
  Strategy: {
    name: t("kind.strategy"),
    plural: t("kind.strategies"),
    named: naming<Strategy>("strategy.new_name", (subject, session) => {
      if (!("Strategy" in subject)) return null;
      const id = subject.Strategy;
      const data = session.definitions().strategies[id];
      return data ? [data, (data) => setStrategy(id, data)] : null;
    }),
    fields: (subject, session) =>
      "Strategy" in subject ? strategyFields(subject.Strategy, session) : [],
    marks: (subject, session) =>
      "Strategy" in subject &&
      session.definitions().default_strategy === subject.Strategy
        ? [t("strategy.mark.default")]
        : [],
    listed: (session) =>
      Object.keys(session.definitions().strategies).map((id) => ({
        Strategy: Number(id),
      })),
    create: {
      id: "strategy.add",
      label: t("action.strategy.add"),
      run: ({ session }) => {
        const id = fresh(session.definitions().strategies);
        const dwell = { secs: 5, nanos: 0 };
        return {
          command: setStrategy(id, {
            name: newName("Strategy", session),
            policy: { Schedule: { destinations: [], dwell } },
          }),
          select: () => ({ Subject: { Strategy: id } }),
        };
      },
    },
    remove: (ctx) => {
      const id = only(ctx, (subject) =>
        "Strategy" in subject ? subject.Strategy : null,
      );
      return id === null ? null : setStrategy(id, null);
    },
  },
};

/** The one strategy the selection covers. */
export const strategy = (ctx: ActionContext): StrategyID | null =>
  only(ctx, (subject) => ("Strategy" in subject ? subject.Strategy : null));

/**
 * A subject's id as it reads: every kind's in a form of its own, so that
 * with the name of the kind before it it names the subject.
 */
function idOf(subject: Subject): string {
  if ("Connection" in subject) {
    const { track_a, track_b } = subject.Connection;
    return `${track_a.track}..${track_b.track}`;
  }
  if ("OpenEnd" in subject) return `${subject.OpenEnd.track}>${subject.OpenEnd.direction}`;
  if ("Cell" in subject) return `${subject.Cell.x},${subject.Cell.y}`;
  return String(Object.values(subject)[0]);
}

/**
 * What a subject is called, wherever one is named: its name, or for one of
 * a kind without names the name of that kind and its id.
 */
export function titleOf(subject: Subject, session: Session): Text {
  const kind = Object.keys(subject)[0] as SubjectKind;
  const { name, named } = descriptions[kind];
  const own = named?.of(subject, session);
  return own ? verbatim(own) : t("title.unnamed", name, idOf(subject));
}
