import { same, type SubjectKind } from "./interaction";
import type { Session } from "./session";
import { NO_TEXT, t, verbatim, type Text } from "./text";
import type {
  Binding,
  BlockData,
  BlockDirection,
  BlockID,
  Action,
  Compass,
  Destination,
  DestinationID,
  Duration,
  HubData,
  HubFailure,
  HubID,
  HubState,
  LayoutCommand,
  LogicalBlockID,
  MarkerColor,
  Pick,
  Port,
  PulseMotorData,
  PulseMotorID,
  PulseState,
  SpeedConfiguration,
  StrategyPolicy,
  Request,
  Strategy,
  StrategyID,
  SwitchData,
  SwitchID,
  Subject,
  TrackConnectionID,
  TrackDirection,
  TrackID,
  TrainControl,
  TrainData,
  TrainHardware,
  TrainID,
  TrainMotor,
  TrainSpeed,
  Turn,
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
      pick?: Pick;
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
      /** What adds a row: a field, once it is set, or a command. */
      add: Field | RowAddition | null;
      /**
       * The command that takes out every row that names `subject`, or
       * `null` where none does.
       */
      without(subject: Subject): LayoutCommand | null;
    }
  | {
      /** Fields that belong together and show as one, none of them a reference. */
      kind: "group";
      fields: Field[];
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

/**
 * Whether `request` is the pick request a control of the field starts: the
 * field's own, or that of a row of it or of the field that adds one.
 */
export function asks(field: Field, request: Request | null): boolean {
  if (request === null || !("Pick" in request)) return false;
  if (field.kind === "reference") {
    return (
      field.pick !== undefined && JSON.stringify(field.pick) === JSON.stringify(request.Pick)
    );
  }
  if (field.kind !== "list") return false;
  return [...field.rows.flatMap((row) => row.fields), field.add].some(
    (one) => one !== null && one.kind !== "command" && asks(one, request),
  );
}

/** The command that adds a row to a list, where the new row needs no value to begin with. */
export type RowAddition = { kind: "command"; label: Text; command: LayoutCommand };

/** A row of a list: its fields, and the commands that take it out or move it. */
export type Row = {
  key: string;
  /**
   * What the row is called, where its fields do not say it. Such a row
   * shows as a group: its title, then each field under its own label.
   */
  title?: Text;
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
 * what it is called, its fields, its marks and the action that creates it.
 */
export type Description = {
  /** What the kind is called, and several of it. */
  name: Text;
  plural: Text;
  /**
   * What makes the kind one the user names. Every subject of a named kind
   * has a name and no two of the kind share theirs; a kind without this has
   * no names at all. The name field and what a subject is called come from
   * it.
   */
  named?: Naming;
  /**
   * What control state or hardware state says of a subject, in slots that
   * each say one thing whatever the others say. Of control state there is
   * nothing to say in edit mode.
   */
  status?(subject: Subject, session: Session): StatusSlot[];
  fields?(subject: Subject, session: Session): Field[];
  /** Short flags that say what the title does not. Derived, never stored. */
  marks?(subject: Subject, session: Session): Text[];
  /** The subjects of the kind, where the inventory lists it. */
  listed?(session: Session): Subject[];
  /** The action that creates one. */
  create?: Action;
};

/** How a kind is named: see `Description.named`. */
export type Naming = {
  /** The name of one subject of the kind. */
  of(subject: Subject, session: Session): string | undefined;
  /** The command that gives it another name. */
  rename(subject: Subject, session: Session, name: string): LayoutCommand | null;
};

/**
 * The naming of a kind whose definition holds the name: `found` gives a
 * subject's definition and the command that sets it, or `null` for a subject
 * of another kind or one the layout lacks.
 */
const naming = <D extends { name: string }>(
  found: (subject: Subject, session: Session) => [D, (data: D) => LayoutCommand] | null,
): Naming => ({
  of: (subject, session) => found(subject, session)?.[0].name,
  rename: (subject, session, name) => {
    const [data, set] = found(subject, session) ?? [];
    return data && set ? set({ ...data, name }) : null;
  },
});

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

const setMarker = (track: TrackID, color: MarkerColor | null): LayoutCommand => ({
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

/**
 * The heading of a train that stands in a logical block: the direction it
 * would travel there facing forward.
 */
const headingOf = ({ direction, facing }: LogicalBlockID): BlockDirection =>
  (direction === "Aligned") === (facing === "Forward") ? "Aligned" : "Against";

const text = (
  label: Text,
  value: string,
  set: (value: string) => LayoutCommand | null,
): Field => ({ kind: "text", label, value, set });

/** The colours a marker can have, as a choice has them. */
const MARKER_COLOURS: { value: MarkerColor; label: Text }[] = [
  { value: "None", label: t("colour.any") },
  { value: "Red", label: t("colour.red") },
  { value: "Yellow", label: t("colour.yellow") },
  { value: "Green", label: t("colour.green") },
  { value: "Blue", label: t("colour.blue") },
  { value: "Cyan", label: t("colour.cyan") },
  { value: "White", label: t("colour.white") },
  { value: "Black", label: t("colour.black") },
];

/** The speed names, as a choice has them. */
const SPEEDS: { value: TrainSpeed; label: Text }[] = [
  { value: "Slow", label: t("speed.slow") },
  { value: "Cruise", label: t("speed.cruise") },
  { value: "Fast", label: t("speed.fast") },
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

/** Where a branch of a switch leads. */
const TURN: Record<Turn, Text> = {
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
 * And whether a train may reverse in it, and the speed of a train that
 * passes through, for each way of travelling, named by the way it leads.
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
  const passthroughSpeed = (direction: "aligned" | "against"): Field => ({
    kind: "choice",
    label: t("field.block.passthrough_speed", COMPASS[headings[direction]]),
    value: data[direction].passthrough_speed,
    options: SPEEDS,
    set: (speed) => ({
      SetBlock: {
        block,
        data: { ...data, [direction]: { passthrough_speed: speed as TrainSpeed } },
      },
    }),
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
    passthroughSpeed("against"),
    passthroughSpeed("aligned"),
  ];
}

/**
 * Which ways trains may travel along a track: both, one of the two, each
 * named by the side of its cell it leads to, or neither. The other
 * directions are the track's prohibited directions.
 */
function trackFields(track: TrackID, session: Session): Field[] {
  const found = session.view().tracks.find(({ id }) => id === track);
  if (!found) return [];
  // A track's id ends in the two sides of its cell it joins, the side its
  // first direction leads to and then the side its last one does.
  const [first, last] = track.slice(-2).split("") as Compass[];
  const prohibited = found.prohibited_directions;
  const value =
    prohibited.length === 0 ? "Both" : prohibited.length === 2 ? "Neither" : prohibited[0];
  const set = (directions: TrackDirection[]): LayoutCommand => ({
    SetProhibitedDirections: { track, directions },
  });
  return [
    {
      kind: "choice",
      label: t("field.track.travel"),
      value: value === "First" ? "Last" : value === "Last" ? "First" : value,
      options: [
        { value: "Both", label: t("field.track.travel.both") },
        { value: "First", label: t("field.track.travel.only", COMPASS[first]) },
        { value: "Last", label: t("field.track.travel.only", COMPASS[last]) },
        { value: "Neither", label: t("field.track.travel.neither") },
      ],
      set: (allowed) =>
        set(
          allowed === "Both"
            ? []
            : allowed === "First"
              ? ["Last"]
              : allowed === "Last"
                ? ["First"]
                : ["First", "Last"],
        ),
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
const parts = (policy: StrategyPolicy): PolicyParts =>
  "Schedule" in policy
    ? { kind: "Schedule", seed: 0, ...policy.Schedule }
    : { kind: "Random", ...policy.Random };
const policy = ({ kind, destinations, dwell, seed }: PolicyParts): StrategyPolicy =>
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
      // A choice gives back one of its options.
      set: (color) => setMarker(track, color as MarkerColor),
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
      pick: { Home: { train: id } },
      optional: true,
      set: (subject) => (subject === null ? setTrain(id, { ...data, home: null }) : null),
    },
    ...trainHardwareFields(id, data, session),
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

const setHub = (hub: HubID, data: HubData | null): LayoutCommand => ({
  SetHub: { hub, data },
});

const setPulseMotor = (
  pulse_motor: PulseMotorID,
  data: PulseMotorData | null,
): LayoutCommand => ({ SetPulseMotor: { pulse_motor, data } });

const PORTS: Port[] = ["A", "B", "C", "D", "E", "F"];

/** The hubs of the layout, as the inventory lists them and a reference offers them. */
const hubsOf = (session: Session): Subject[] =>
  Object.keys(session.definitions().hubs).map((id) => ({ Hub: Number(id) }));

/** The first port of a hub that nothing is bound to, or its first port. */
function freePort(hub: HubID, session: Session): Port {
  const { trains, pulse_motors } = session.definitions();
  const bindings = [
    ...Object.values(trains).flatMap(({ hardware }) => [
      hardware.sensor_binding,
      ...hardware.motors.map((motor) => motor.binding),
    ]),
    ...Object.values(pulse_motors).map((motor) => motor.binding),
  ];
  const taken = bindings.flatMap((one) => (one?.hub === hub ? [one.port] : []));
  return PORTS.find((port) => !taken.includes(port)) ?? "A";
}

/**
 * Where a part is plugged in: its hub, and the port of that hub once it has
 * one. A part given a hub takes the first port of it that is free.
 */
function bindingFields(
  labels: { hub: Text; port: Text },
  binding: Binding | null,
  set: (binding: Binding | null) => LayoutCommand,
  session: Session,
): Field[] {
  return [
    {
      kind: "reference",
      of: "Hub",
      label: labels.hub,
      value: binding ? { Hub: binding.hub } : null,
      none: t("field.binding.none"),
      options: hubsOf(session),
      optional: true,
      set: (subject) => {
        if (subject === null) return set(null);
        if (!("Hub" in subject)) return null;
        if (subject.Hub === binding?.hub) return set(binding);
        return set({ hub: subject.Hub, port: freePort(subject.Hub, session) });
      },
    },
    ...(binding
      ? [
          {
            kind: "choice",
            label: labels.port,
            value: binding.port,
            options: PORTS.map((port) => ({ value: port, label: verbatim(port) })),
            // A choice gives back one of its options.
            set: (port) => set({ ...binding, port: port as Port }),
          } satisfies Field,
        ]
      : []),
  ];
}

/** A whole number from nothing to `most`, or `null` for anything else. */
function wholeNumber(value: string, most: number): number | null {
  const number = Number(value);
  return /^\d+$/.test(value.trim()) && number <= most ? number : null;
}

/**
 * The hardware of a train: where its sensor is plugged in, its motors,
 * each a row with where it is plugged in and whether it is inverted, and
 * its speed configuration.
 */
function trainHardwareFields(id: TrainID, data: TrainData, session: Session): Field[] {
  const hardware = data.hardware;
  const set = (change: Partial<TrainHardware>) =>
    setTrain(id, { ...data, hardware: { ...hardware, ...change } });
  const setMotor = (at: number, change: Partial<TrainMotor>) =>
    set({ motors: hardware.motors.map((one, i) => (i === at ? { ...one, ...change } : one)) });
  const on = (hub: HubID) => (motor: TrainMotor) => motor.binding?.hub === hub;
  const speeds = hardware.speed_configuration;
  const speed = (label: Text, part: keyof SpeedConfiguration, most: number): Field =>
    text(label, String(speeds[part]), (value) => {
      const number = wholeNumber(value, most);
      return number === null ? null : set({ speed_configuration: { ...speeds, [part]: number } });
    });
  return [
    ...bindingFields(
      { hub: t("field.train.sensor.hub"), port: t("field.train.sensor.port") },
      hardware.sensor_binding,
      (sensor_binding) => set({ sensor_binding }),
      session,
    ),
    {
      kind: "list",
      label: t("field.train.motors"),
      rows: hardware.motors.map((motor, at) => ({
        key: String(at),
        title: t("field.train.motor.title", String(at + 1)),
        fields: [
          ...bindingFields(
            { hub: t("field.binding.hub"), port: t("field.binding.port") },
            motor.binding,
            (binding) => setMotor(at, { binding }),
            session,
          ),
          {
            kind: "toggle",
            label: t("field.motor.inverted"),
            value: motor.inverted,
            set: (inverted) => setMotor(at, { inverted }),
          },
        ],
        remove: set({ motors: hardware.motors.filter((_, i) => i !== at) }),
      })),
      // A motor outlives its hub: it is unbound, not taken out.
      without: (subject) =>
        "Hub" in subject && hardware.motors.some(on(subject.Hub))
          ? set({
              motors: hardware.motors.map((motor) =>
                on(subject.Hub)(motor) ? { ...motor, binding: null } : motor,
              ),
            })
          : null,
      // A new motor is plugged in nowhere: its row asks for the hub.
      add: {
        kind: "command",
        label: t("field.train.motors.add"),
        command: set({ motors: [...hardware.motors, { binding: null, inverted: false }] }),
      },
    },
    {
      kind: "group",
      label: t("field.train.speeds"),
      fields: [
        speed(t("field.train.speed.slow"), "slow", 100),
        speed(t("field.train.speed.cruise"), "cruise", 100),
        speed(t("field.train.speed.fast"), "fast", 100),
        speed(t("field.train.acceleration"), "acceleration", 255),
        speed(t("field.train.deceleration"), "deceleration", 255),
      ],
    },
  ];
}

function pulseMotorFields(id: PulseMotorID, session: Session): Field[] {
  const data = session.definitions().pulse_motors[id];
  if (!data) return [];
  const set = (change: Partial<PulseMotorData>) => setPulseMotor(id, { ...data, ...change });
  return [
    ...bindingFields(
      { hub: t("field.binding.hub"), port: t("field.binding.port") },
      data.binding,
      (binding) => set({ binding }),
      session,
    ),
    {
      kind: "toggle",
      label: t("field.motor.inverted"),
      value: data.inverted,
      set: (inverted) => set({ inverted }),
    },
    text(t("field.pulse_motor.length"), seconds(data.pulse_length), (value) => {
      const pulse_length = duration(value);
      return pulse_length && set({ pulse_length });
    }),
    text(t("field.pulse_motor.strength"), String(data.pulse_strength), (value) => {
      const pulse_strength = wholeNumber(value, 100);
      return pulse_strength === null ? null : set({ pulse_strength });
    }),
  ];
}

const PULSE_STATES: { value: PulseState | "None"; label: Text }[] = [
  { value: "None", label: t("pulse.state.none") },
  { value: "A", label: t("pulse.state.a") },
  { value: "B", label: t("pulse.state.b") },
];

/**
 * A switch's entry: the pulse motors that move it, and for each branch the
 * state every one of them is in. A branch with no state set has no mapping
 * and cannot be set.
 */
function switchFields(id: SwitchID, session: Session): Field[] {
  const { switches, switch_branches, pulse_motors } = session.definitions();
  const data = switches[id];
  if (!data) return [];
  const set = (change: Partial<SwitchData>): LayoutCommand => ({
    SetSwitch: { switch: id, data: { ...data, ...change } },
  });
  const motors = data.pulse_motors;
  const is = (branch: TrackConnectionID) => (mapping: { branch: TrackConnectionID }) =>
    JSON.stringify(mapping.branch) === JSON.stringify(branch);
  // Without a pulse motor a mapping that no longer tells its branch from
  // another goes too, as it does where the pulse motor is removed.
  const without = (motor: PulseMotorID) => {
    const left = data.branch_mappings.map((mapping) => ({
      ...mapping,
      pulse_motor_states: Object.fromEntries(
        Object.entries(mapping.pulse_motor_states).filter(([key]) => Number(key) !== motor),
      ),
    }));
    const states = (mapping: (typeof left)[number]) => JSON.stringify(mapping.pulse_motor_states);
    const told = left.filter(
      (mapping) =>
        motors.length > 1 && left.filter((one) => states(one) === states(mapping)).length === 1,
    );
    return set({ pulse_motors: motors.filter((one) => one !== motor), branch_mappings: told });
  };
  const all = Object.keys(pulse_motors).map(Number);
  // Another pulse motor where one is listed, as a switch that shares the
  // motor of another has it: it takes over the states of the one it replaces.
  // One the switch lists already cannot be listed again.
  const inPlaceOf = (listed: PulseMotorID, other: PulseMotorID) =>
    motors.includes(other)
      ? null
      : set({
          pulse_motors: motors.map((one) => (one === listed ? other : one)),
          branch_mappings: data.branch_mappings.map((mapping) => ({
            ...mapping,
            pulse_motor_states: Object.fromEntries(
              Object.entries(mapping.pulse_motor_states).map(([key, state]) => [
                Number(key) === listed ? other : key,
                state,
              ]),
            ),
          })),
        });
  const motor = (id: PulseMotorID): Field => ({
    kind: "reference",
    of: "PulseMotor",
    label: NO_TEXT,
    value: { PulseMotor: id },
    options: [],
    optional: false,
    set: () => null,
  });
  return [
    {
      kind: "list",
      label: t("field.switch.pulse_motors"),
      rows: motors.map((one) => ({
        key: String(one),
        fields: [
          {
            kind: "reference",
            of: "PulseMotor",
            label: t("field.switch.pulse_motors.other"),
            value: { PulseMotor: one },
            options: all.map((each) => ({ PulseMotor: each })),
            optional: false,
            set: (subject) =>
              subject && "PulseMotor" in subject ? inPlaceOf(one, subject.PulseMotor) : null,
          },
        ],
        remove: without(one),
      })),
      without: (subject) =>
        "PulseMotor" in subject && motors.includes(subject.PulseMotor)
          ? without(subject.PulseMotor)
          : null,
      // The action that creates a switch's pulse motors adds them.
      add: null,
    },
    ...(motors.length === 0 ? [] : (switch_branches[id] ?? [])).map(
      ({ branch, turn }): Field => {
        const mapping = data.branch_mappings.find(is(branch));
        const others = data.branch_mappings.filter((one) => !is(branch)(one));
        return {
          kind: "list",
          label: t("field.switch.branch", TURN[turn]),
          rows: motors.map((one) => ({
            key: String(one),
            fields: [
              motor(one),
              {
                kind: "choice",
                label: NO_TEXT,
                value: mapping?.pulse_motor_states[one] ?? "None",
                options: PULSE_STATES,
                // A mapping gives every pulse motor a state: one that is
                // new starts the others at their first.
                set: (state) =>
                  state === "None"
                    ? set({ branch_mappings: others })
                    : set({
                        branch_mappings: [
                          ...others,
                          {
                            branch,
                            pulse_motor_states: {
                              ...(mapping?.pulse_motor_states ??
                                Object.fromEntries(motors.map((each) => [each, "A"]))),
                              [one]: state as PulseState,
                            },
                          },
                        ],
                      }),
              },
            ],
            remove: null,
          })),
          without: () => null,
          add: null,
        };
      },
    ),
  ];
}

const HUB_STATE: Record<HubState, Text> = {
  Disconnected: t("hub.state.disconnected"),
  Connecting: t("hub.state.connecting"),
  Downloading: t("hub.state.downloading"),
  Starting: t("hub.state.starting"),
  Configuring: t("hub.state.configuring"),
  Ready: t("hub.state.ready"),
};

/** What a hub's row says of a state; nothing of one that was never connected. */
const HUB_MARK: Record<HubState, Text | null> = {
  Disconnected: null,
  Connecting: t("hub.mark.connecting"),
  Downloading: t("hub.mark.downloading"),
  Starting: t("hub.mark.starting"),
  Configuring: t("hub.mark.configuring"),
  Ready: t("hub.mark.ready"),
};

const HUB_FAILURE: Record<HubFailure, Text> = {
  FirmwareTooOld: t("hub.failure.firmware_too_old"),
  HubUnfit: t("hub.failure.hub_unfit"),
  DownloadRejected: t("hub.failure.download_rejected"),
  ProgramFailed: t("hub.failure.program_failed"),
  ConfigurationNotTaken: t("hub.failure.configuration_not_taken"),
  StatusOverdue: t("hub.failure.status_overdue"),
  ProgramEnded: t("hub.failure.program_ended"),
  Unresponsive: t("hub.failure.unresponsive"),
  ConnectionLost: t("hub.failure.connection_lost"),
};

/**
 * A hub's status as hardware state has it, in every mode: how far it is
 * toward being ready, and why it became disconnected where it did unasked.
 */
function hubStatus(hub: HubID, session: Session): StatusSlot[] {
  const { state, failure } = session.hubStatus(hub);
  return [
    { label: t("hub.status.connection"), parts: [HUB_STATE[state]] },
    ...(failure === null
      ? []
      : [{ label: t("hub.status.failure"), parts: [HUB_FAILURE[failure]] }]),
  ];
}

/**
 * The name of a hub as a choice among the hubs discovery has heard. There is
 * nothing to choose from before a discovery.
 */
function hubFields(hub: HubID, session: Session): Field[] {
  const data = session.definitions().hubs[hub];
  const discovered = session.hubDiscovery().discovered_hub_names;
  if (!data || discovered.length === 0) return [];
  const named = discovered.includes(data.name);
  return [
    {
      kind: "choice",
      label: t("field.hub.discovered"),
      value: named ? data.name : "",
      options: [
        // A name that is none of them shows as the choice still to make.
        ...(named ? [] : [{ value: "", label: t("field.reference.choose") }]),
        ...discovered.map((name) => ({ value: name, label: verbatim(name) })),
      ],
      set: (name) => (name === "" ? null : setHub(hub, { ...data, name })),
    },
  ];
}

function hubMarks(hub: HubID, session: Session): Text[] {
  const { state, failure } = session.hubStatus(hub);
  const mark = failure === null ? HUB_MARK[state] : t("hub.mark.failed");
  return mark === null ? [] : [mark];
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
        pick: { DestinationBlock: { destination: id } },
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
        pick: { StrategyStop: { strategy: id } },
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
    fields: (subject, session) =>
      "Track" in subject ? trackFields(subject.Track, session) : [],
    listed: (session) => session.view().tracks.map(({ id }) => ({ Track: id })),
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
    named: naming<BlockData>((subject, session) => {
      if (!("Block" in subject)) return null;
      const block = subject.Block;
      const data = session.definitions().blocks[block];
      return data ? [data, (data) => ({ SetBlock: { block, data } })] : null;
    }),
    fields: (subject, session) =>
      "Block" in subject ? blockFields(subject.Block, session) : [],
    create: "BlockAdd",
    listed: (session) => session.view().blocks.map(({ id }) => ({ Block: id })),
  },
  Marker: {
    name: t("kind.marker"),
    plural: t("kind.markers"),
    fields: (subject, session) =>
      "Marker" in subject ? markerFields(subject.Marker, session) : [],
    create: "MarkerAdd",
    listed: (session) =>
      Object.keys(session.definitions().markers).map((track) => ({ Marker: track })),
  },
  Connection: {
    name: t("kind.portal"),
    plural: t("kind.portals"),
    create: "PortalAdd",
    listed: (session) =>
      session.view().portals.map(({ id }) => ({ Connection: id })),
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
    fields: (subject, session) =>
      "Switch" in subject ? switchFields(subject.Switch, session) : [],
    listed: (session) =>
      session
        .view()
        .handles.flatMap(({ handle }) => ("Switch" in handle ? [handle] : [])),
  },
  OpenEnd: {
    name: t("kind.open_end"),
    plural: t("kind.open_ends"),
  },
  Slot: {
    name: t("kind.slot"),
    plural: t("kind.slots"),
  },
  Train: {
    name: t("kind.train"),
    plural: t("kind.trains"),
    named: naming<TrainData>((subject, session) => {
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
    create: "TrainAdd",
  },
  Destination: {
    name: t("kind.destination"),
    plural: t("kind.destinations"),
    named: naming<Destination>((subject, session) => {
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
    create: "DestinationAdd",
  },
  Strategy: {
    name: t("kind.strategy"),
    plural: t("kind.strategies"),
    named: naming<Strategy>((subject, session) => {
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
    create: "StrategyAdd",
  },
  Hub: {
    name: t("kind.hub"),
    plural: t("kind.hubs"),
    named: naming<HubData>((subject, session) => {
      if (!("Hub" in subject)) return null;
      const id = subject.Hub;
      const data = session.definitions().hubs[id];
      return data ? [data, (data) => setHub(id, data)] : null;
    }),
    status: (subject, session) => ("Hub" in subject ? hubStatus(subject.Hub, session) : []),
    fields: (subject, session) => ("Hub" in subject ? hubFields(subject.Hub, session) : []),
    marks: (subject, session) => ("Hub" in subject ? hubMarks(subject.Hub, session) : []),
    listed: hubsOf,
    create: "HubAdd",
  },
  PulseMotor: {
    name: t("kind.pulse_motor"),
    plural: t("kind.pulse_motors"),
    named: naming<PulseMotorData>((subject, session) => {
      if (!("PulseMotor" in subject)) return null;
      const id = subject.PulseMotor;
      const data = session.definitions().pulse_motors[id];
      return data ? [data, (data) => setPulseMotor(id, data)] : null;
    }),
    fields: (subject, session) =>
      "PulseMotor" in subject ? pulseMotorFields(subject.PulseMotor, session) : [],
    listed: (session) =>
      Object.keys(session.definitions().pulse_motors).map((id) => ({
        PulseMotor: Number(id),
      })),
    create: "PulseMotorAdd",
  },
};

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
  if ("Slot" in subject) {
    const { cell, side } = subject.Slot;
    return `${cell.x},${cell.y},${cell.l}|${side}`;
  }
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
