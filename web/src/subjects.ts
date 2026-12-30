import { same, type Interaction, type SubjectKind } from "./interaction";
import type { Session } from "./session";
import { t, verbatim, type Text } from "./text";
import type {
  Action,
  BlockDirection,
  BlockID,
  Compass,
  FieldLabel,
  FieldView,
  Label,
  HubFailure,
  HubID,
  HubState,
  LayoutCommand,
  LogicalBlockID,
  Request,
  Subject,
  TrainControl,
  TrainID,
  Turn,
} from "./types";

/**
 * What the core calls a field or one of its options, in words: the entry
 * that has the core's name for it.
 */
export const fieldLabel = (label: FieldLabel): Text => t(`field.${label}`);

/** A label of the core in words, or the user's own data as it is. */
export function labelText(label: Label): Text {
  if ("Named" in label) return fieldLabel(label.Named);
  if ("Verbatim" in label) return verbatim(label.Verbatim);
  if ("Numbered" in label) {
    const [name, number] = label.Numbered;
    return t(`field.${name}`, String(number));
  }
  const [name, heading] = label.Heading;
  return t(`field.${name}`, COMPASS[heading]);
}

/** The subject a field names, whether it sets it or only shows it. */
function named(field: FieldView): Subject | null {
  const content = field.content;
  if ("Reference" in content) return content.Reference.names;
  if ("Shown" in content) return content.Shown.names;
  return null;
}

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
  interaction: Interaction,
): { count: number; shown: boolean; remove: LayoutCommand | null } {
  const names = (field: FieldView) => {
    const subject = named(field);
    return subject !== null && same(subject, to);
  };
  let count = 0;
  let shown = false;
  const removes: (LayoutCommand | null)[] = [];
  for (const field of interaction.fields(from)) {
    const content = field.content;
    if (names(field)) {
      count += 1;
      const optional = "Reference" in content && content.Reference.optional;
      removes.push(optional ? interaction.fieldCommand(field.address, { Name: null }) : null);
    } else if ("Reference" in content) {
      const { fallback } = content.Reference;
      shown ||= fallback !== null && same(fallback, to);
    } else if ("List" in content) {
      const rows = content.List.rows.filter((row) => row.fields.some(names)).length;
      if (rows === 0) continue;
      count += rows;
      removes.push(interaction.fieldCommand(field.address, { LetGoOf: to }));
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
export function asks(field: FieldView, request: Request | null): boolean {
  if (request === null || !("Pick" in request)) return false;
  const content = field.content;
  if ("Reference" in content) {
    const offer = content.Reference.pick;
    return offer !== null && JSON.stringify(offer.pick) === JSON.stringify(request.Pick);
  }
  if (!("List" in content)) return false;
  const { rows, add } = content.List;
  return [...rows.flatMap((row) => row.fields), ...(add ? [add] : [])].some((one) =>
    asks(one, request),
  );
}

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
   * no names at all. What a subject is called comes from it.
   */
  named?: Naming;
  /**
   * What control state or hardware state says of a subject, in slots that
   * each say one thing whatever the others say. Of control state there is
   * nothing to say in edit mode.
   */
  status?(subject: Subject, session: Session): StatusSlot[];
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
};

/**
 * The heading of a train that stands in a logical block: the direction it
 * would travel there facing forward.
 */
const headingOf = ({ direction, facing }: LogicalBlockID): BlockDirection =>
  (direction === "Aligned") === (facing === "Forward") ? "Aligned" : "Against";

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

/** The hubs of the layout, as the inventory lists them and a reference offers them. */
const hubsOf = (session: Session): Subject[] =>
  Object.keys(session.definitions().hubs).map((id) => ({ Hub: Number(id) }));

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

/** What a hub's row says of how far it is toward being ready. */
function hubMarks(hub: HubID, session: Session): Text[] {
  const { state, failure } = session.hubStatus(hub);
  const mark = failure === null ? HUB_MARK[state] : t("hub.mark.failed");
  return mark === null ? [] : [mark];
}

/** The description of every kind of subject. */
export const descriptions: Record<SubjectKind, Description> = {
  Track: {
    name: t("kind.track"),
    plural: t("kind.tracks"),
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
    named: {
      of: (subject, session) =>
        "Block" in subject ? session.definitions().blocks[subject.Block]?.name : undefined,
    },
    create: "BlockAdd",
    listed: (session) => session.view().blocks.map(({ id }) => ({ Block: id })),
  },
  Marker: {
    name: t("kind.marker"),
    plural: t("kind.markers"),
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
    named: {
      of: (subject, session) =>
        "Train" in subject ? session.trains().get(subject.Train)?.name : undefined,
    },
    status: (subject, session) =>
      "Train" in subject ? trainStatus(subject.Train, session) : [],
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
    named: {
      of: (subject, session) =>
        "Destination" in subject ? session.definitions().destinations[subject.Destination]?.name : undefined,
    },
    listed: (session) =>
      Object.keys(session.definitions().destinations).map((id) => ({
        Destination: Number(id),
      })),
    create: "DestinationAdd",
  },
  Strategy: {
    name: t("kind.strategy"),
    plural: t("kind.strategies"),
    named: {
      of: (subject, session) =>
        "Strategy" in subject ? session.definitions().strategies[subject.Strategy]?.name : undefined,
    },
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
    named: {
      of: (subject, session) =>
        "Hub" in subject ? session.definitions().hubs[subject.Hub]?.name : undefined,
    },
    status: (subject, session) => ("Hub" in subject ? hubStatus(subject.Hub, session) : []),
    marks: (subject, session) => ("Hub" in subject ? hubMarks(subject.Hub, session) : []),
    listed: hubsOf,
    create: "HubAdd",
  },
  PulseMotor: {
    name: t("kind.pulse_motor"),
    plural: t("kind.pulse_motors"),
    named: {
      of: (subject, session) =>
        "PulseMotor" in subject ? session.definitions().pulse_motors[subject.PulseMotor]?.name : undefined,
    },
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
