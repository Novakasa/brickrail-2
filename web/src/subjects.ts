import type { Action, ActionContext } from "./actions";
import type { PickRequest, SubjectKind } from "./interaction";
import type { Session } from "./session";
import type {
  BlockDirection,
  BlockID,
  Destination,
  DestinationID,
  DirectedBlockID,
  DirectedTrackID,
  Duration,
  LayoutCommand,
  Policy,
  Strategy,
  StrategyID,
  Subject,
  TrackConnectionID,
  TrackID,
  TrainData,
  TrainID,
} from "./types";

/**
 * One part of a subject that the user can change: its value and, for a new
 * value, the layout command that sets it, or `null` for a value that is
 * none. Its kind decides the control it shows as. See "Fields" in
 * `docs/design/interaction.md`.
 */
export type Field = { label: string } & (
  | { kind: "text"; value: string; set(value: string): LayoutCommand | null }
  | {
      kind: "choice";
      value: string;
      options: { value: string; label: string }[];
      set(value: string): LayoutCommand | null;
    }
  | {
      /** Another subject, shown as a panel handle for it. */
      kind: "reference";
      value: Subject | null;
      /** What it shows as while it names nothing. */
      none?: string;
      /** The subjects it can be set to from the panel. */
      options: Subject[];
      /** The pick request that sets it on the canvas. */
      pick?: PickRequest;
      /** Whether it can be set to nothing. */
      optional: boolean;
      set(value: Subject | null): LayoutCommand | null;
    }
  | {
      kind: "list";
      rows: Row[];
      /** The field that adds a row once it is set. */
      add: Field | null;
    }
);

/** A row of a list: its fields, and the commands that take it out or move it. */
export type Row = {
  key: string;
  fields: Field[];
  remove: LayoutCommand | null;
  up?: LayoutCommand | null;
  down?: LayoutCommand | null;
};

/**
 * A kind of subject as the UI describes it, once, for every panel to read:
 * what it is called, its fields, its marks, and the actions that create and
 * remove it.
 */
export type Description = {
  /** What the kind is called, and several of it. */
  name: string;
  plural: string;
  /** What one subject of the kind is called. */
  title(subject: Subject, session: Session): string;
  fields?(subject: Subject, session: Session): Field[];
  /** Short flags that say what the title does not. Derived, never stored. */
  marks?(subject: Subject, session: Session): string[];
  /** The subjects of the kind, where the inventory lists it. */
  listed?(session: Session): Subject[];
  create?: Action;
  remove?: Action;
};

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

export const setTrain = (train: TrainID, data: TrainData | null): LayoutCommand => ({
  SetTrain: { train, data },
});

const setDestination = (
  destination: DestinationID,
  data: Destination | null,
): LayoutCommand => ({ SetDestination: { destination, data } });

const setStrategy = (strategy: StrategyID, data: Strategy | null): LayoutCommand => ({
  SetStrategy: { strategy, data },
});

/** An id no entry of a map has yet. */
const fresh = (taken: Record<string, unknown>): number =>
  Math.max(-1, ...Object.keys(taken).map(Number)) + 1;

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
 * Asks for a block a train is to stand in: the block's handle stands for
 * the block any way round, an endpoint marker for the block with the heading
 * toward that end.
 */
const blockPick = (
  prompt: string,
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
  prompt: `Choose the marker ${data.name}'s sensor stops on at home`,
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
  label: string,
  value: string,
  set: (value: string) => LayoutCommand | null,
): Field => ({ kind: "text", label, value, set });

const MARKER_COLOURS = ["None", "Red", "Yellow", "Green", "Blue", "Cyan", "White", "Black"];

/** How a destination's block is reached, as a choice has it. */
const WAYS: { value: string; label: string }[] = [
  { value: "Any", label: "Any way round" },
  { value: "Against", label: "Sensor at marker A" },
  { value: "Aligned", label: "Sensor at marker B" },
];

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

function blockFields(id: BlockID, session: Session): Field[] {
  const data = session.definitions().blocks[id];
  if (!data) return [];
  return [
    text("Name", data.name ?? "", (name) => ({
      SetBlock: { block: id, data: { ...data, name: name.trim() || null } },
    })),
  ];
}

function markerFields(track: TrackID, session: Session): Field[] {
  const data = session.definitions().markers[track];
  if (!data) return [];
  return [
    {
      kind: "choice",
      label: "Colour",
      value: data.color,
      options: MARKER_COLOURS.map((value) => ({
        value,
        label: value === "None" ? "Any colour" : value,
      })),
      set: (color) => setMarker(track, color),
    },
  ];
}

function trainFields(id: TrainID, session: Session): Field[] {
  const data = session.trains().get(id);
  if (!data) return [];
  const { strategies } = session.definitions();
  return [
    text("Name", data.name, (name) =>
      name.trim() ? setTrain(id, { ...data, name: name.trim() }) : null,
    ),
    {
      kind: "reference",
      label: "Strategy",
      value: data.strategy === null ? null : { Strategy: data.strategy },
      none: "The default strategy",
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
      label: "Home",
      value: data.home ? { Block: data.home.block } : null,
      none: "Not on the layout",
      options: [],
      pick: homePick(id, data, session),
      optional: true,
      set: (subject) => (subject === null ? setTrain(id, { ...data, home: null }) : null),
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
    text("Name", data.name, (name) => setDestination(id, { ...data, name: name.trim() })),
    {
      kind: "list",
      label: "Blocks",
      rows: Object.entries(data.blocks).map(([block, heading]) => ({
        key: block,
        fields: [
          {
            kind: "reference",
            label: "",
            value: { Block: block },
            options: [],
            optional: false,
            set: () => null,
          },
          {
            kind: "choice",
            label: "",
            value: heading ?? "Any",
            options: WAYS,
            set: (way) =>
              set({ ...data.blocks, [block]: way === "Any" ? null : (way as BlockDirection) }),
          },
        ],
        remove: set(without(block)),
      })),
      add: {
        kind: "reference",
        label: "Add a block",
        value: null,
        options: [],
        optional: false,
        pick: blockPick(
          "Choose a block, or the marker a train's sensor stops on there",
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
    text("Name", data.name, (name) => setStrategy(id, { ...data, name: name.trim() })),
    {
      kind: "choice",
      label: "Kind",
      value: now.kind,
      options: [
        { value: "Schedule", label: "Schedule: in order" },
        { value: "Random", label: "Random: any of them" },
      ],
      set: (kind) => set({ kind: kind as PolicyParts["kind"] }),
    },
    text("Dwell in seconds", seconds(now.dwell), (value) => {
      const dwell = duration(value);
      return dwell && set({ dwell });
    }),
    ...(scheduled
      ? []
      : [
          text("Seed", String(now.seed), (value) =>
            /^\d+$/.test(value.trim()) ? set({ seed: Number(value) }) : null,
          ),
        ]),
    {
      kind: "list",
      label: scheduled ? "Stops" : "Destinations",
      rows: stops.map((stop, at) => ({
        key: `${at}:${stop}`,
        fields: [
          {
            kind: "reference",
            label: "",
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
      add: {
        kind: "reference",
        label: scheduled ? "Add a stop" : "Add a destination",
        value: null,
        // A schedule may stop at a destination again; a set holds it once.
        options: all
          .filter((one) => scheduled || !stops.includes(one))
          .map((one) => ({ Destination: one })),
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
    name: "track",
    plural: "tracks",
    title: (subject) => ("Track" in subject ? `Track ${subject.Track}` : ""),
    remove: {
      id: "track.delete",
      mode: "edit",
      label: (ctx) => `Delete ${count(tracks(ctx).length, "track")}`,
      shortcut: "Delete",
      run: (ctx) => {
        const removed = tracks(ctx);
        return removed.length ? { command: { RemoveTracks: removed } } : null;
      },
    },
  },
  Block: {
    name: "block",
    plural: "blocks",
    title: (subject, session) => {
      if (!("Block" in subject)) return "";
      const name = session.definitions().blocks[subject.Block]?.name;
      return name ? `Block ${name}` : `Block ${subject.Block}`;
    },
    fields: (subject, session) =>
      "Block" in subject ? blockFields(subject.Block, session) : [],
    create: {
      id: "block.add",
      label: "Add block",
      mode: "edit",
      run: ({ context }) =>
        context?.section
          ? {
              command: addBlock(context.section),
              // The tracks are a block now: it is what stays selected.
              select: selectCreated("Block"),
            }
          : null,
    },
    remove: {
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
  },
  Marker: {
    name: "marker",
    plural: "markers",
    title: (subject) => ("Marker" in subject ? `Marker on ${subject.Marker}` : ""),
    fields: (subject, session) =>
      "Marker" in subject ? markerFields(subject.Marker, session) : [],
    create: {
      // The one track the selection covers takes a marker, if it has none.
      id: "marker.add",
      mode: "edit",
      label: "Add marker",
      run: (ctx) => {
        const [track, ...more] = tracks(ctx);
        if (track === undefined || more.length) return null;
        if (ctx.session.definitions().markers[track]) return null;
        // A marker of no colour is the wildcard.
        return { command: setMarker(track, "None"), select: selectCreated("Marker") };
      },
    },
    remove: {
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
  },
  Connection: {
    name: "portal",
    plural: "portals",
    title: (subject) => {
      if (!("Connection" in subject)) return "";
      const { track_a, track_b } = subject.Connection;
      return `Portal ${track_a.track} to ${track_b.track}`;
    },
    create: {
      // An open end leads on to another, wherever that lies.
      id: "portal.add",
      mode: "edit",
      label: "Add portal",
      run: (ctx) => {
        const from = only(ctx, (subject) =>
          "OpenEnd" in subject ? subject.OpenEnd : null,
        );
        if (!from) return null;
        return {
          pick: {
            prompt: "Choose the open end the portal leads to",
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
    remove: {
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
  },
  Switch: {
    name: "switch",
    plural: "switches",
    title: (subject) => ("Switch" in subject ? `Switch ${subject.Switch}` : ""),
  },
  OpenEnd: {
    name: "open end",
    plural: "open ends",
    title: (subject) =>
      "OpenEnd" in subject ? `Open end of ${subject.OpenEnd.track}` : "",
  },
  Train: {
    name: "train",
    plural: "trains",
    title: (subject, session) =>
      "Train" in subject
        ? (session.trains().get(subject.Train)?.name ?? `Train ${subject.Train}`)
        : "",
    fields: (subject, session) =>
      "Train" in subject ? trainFields(subject.Train, session) : [],
    marks: (subject, session) =>
      "Train" in subject && !session.trains().get(subject.Train)?.home
        ? ["not placed"]
        : [],
    listed: (session) => [...session.trains().keys()].map((id) => ({ Train: id })),
    create: {
      // A train that is not on the layout yet: its home puts it there.
      id: "train.add",
      label: "New train",
      run: ({ session }) => {
        const { trains } = session.definitions();
        const id = fresh(trains);
        const name = `Train ${Object.keys(trains).length + 1}`;
        return {
          command: setTrain(id, { name, strategy: null, home: null }),
          select: () => ({ Subject: { Train: id } }),
        };
      },
    },
    remove: {
      id: "train.remove",
      label: "Remove train",
      shortcut: "Delete",
      run: (ctx) => {
        const [id] = train(ctx) ?? [];
        return id === undefined ? null : { command: setTrain(id, null) };
      },
    },
  },
  Destination: {
    name: "destination",
    plural: "destinations",
    title: (subject, session) => {
      if (!("Destination" in subject)) return "";
      const name = session.definitions().destinations[subject.Destination]?.name;
      return name || `Destination ${subject.Destination}`;
    },
    fields: (subject, session) =>
      "Destination" in subject ? destinationFields(subject.Destination, session) : [],
    listed: (session) =>
      Object.keys(session.definitions().destinations).map((id) => ({
        Destination: Number(id),
      })),
    create: {
      // A destination names at least one block: it begins with one chosen.
      id: "destination.add",
      label: "New destination",
      run: ({ session }) => {
        const id = fresh(session.definitions().destinations);
        return {
          pick: blockPick(
            "Choose the destination's block, or the marker a train's sensor stops on there",
            session,
            (block, heading) =>
              setDestination(id, { name: "", blocks: { [block]: heading } }),
            () => ({ Subject: { Destination: id } }),
          ),
        };
      },
    },
    remove: {
      id: "destination.remove",
      label: "Remove destination",
      shortcut: "Delete",
      run: (ctx) => {
        const id = only(ctx, (subject) =>
          "Destination" in subject ? subject.Destination : null,
        );
        return id === null ? null : { command: setDestination(id, null) };
      },
    },
  },
  Strategy: {
    name: "strategy",
    plural: "strategies",
    title: (subject, session) => {
      if (!("Strategy" in subject)) return "";
      const name = session.definitions().strategies[subject.Strategy]?.name;
      return name || `Strategy ${subject.Strategy}`;
    },
    fields: (subject, session) =>
      "Strategy" in subject ? strategyFields(subject.Strategy, session) : [],
    marks: (subject, session) =>
      "Strategy" in subject &&
      session.definitions().default_strategy === subject.Strategy
        ? ["default"]
        : [],
    listed: (session) =>
      Object.keys(session.definitions().strategies).map((id) => ({
        Strategy: Number(id),
      })),
    create: {
      id: "strategy.add",
      label: "New strategy",
      run: ({ session }) => {
        const id = fresh(session.definitions().strategies);
        const dwell = { secs: 5, nanos: 0 };
        return {
          command: setStrategy(id, {
            name: "",
            policy: { Schedule: { destinations: [], dwell } },
          }),
          select: () => ({ Subject: { Strategy: id } }),
        };
      },
    },
    remove: {
      id: "strategy.remove",
      label: "Remove strategy",
      shortcut: "Delete",
      run: (ctx) => {
        const id = only(ctx, (subject) =>
          "Strategy" in subject ? subject.Strategy : null,
        );
        return id === null ? null : { command: setStrategy(id, null) };
      },
    },
  },
};

/** The one strategy the selection covers. */
export const strategy = (ctx: ActionContext): StrategyID | null =>
  only(ctx, (subject) => ("Strategy" in subject ? subject.Strategy : null));

/** What a subject is called in a panel. */
export function titleOf(subject: Subject, session: Session): string {
  const kind = Object.keys(subject)[0] as SubjectKind;
  return descriptions[kind].title(subject, session);
}
