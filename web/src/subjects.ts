import { same, type Interaction, type SubjectKind } from "./interaction";
import type { Session } from "./session";
import { t, verbatim, type Text } from "./text";
import type {
  Compass,
  FieldLabel,
  FieldView,
  HubFailure,
  HubFailureReason,
  HubState,
  Label,
  LayoutCommand,
  Mark,
  PulseState,
  Request,
  StatusLabel,
  StatusPart,
  Subject,
  SubjectTitle,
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

/** What a kind of subject is called, and several of it. */
export const kindWords: Record<SubjectKind, { name: Text; plural: Text }> = {
  Track: { name: t("kind.track"), plural: t("kind.tracks") },
  Block: { name: t("kind.block"), plural: t("kind.blocks") },
  Marker: { name: t("kind.marker"), plural: t("kind.markers") },
  Connection: { name: t("kind.portal"), plural: t("kind.portals") },
  Switch: { name: t("kind.switch"), plural: t("kind.switches") },
  OpenEnd: { name: t("kind.open_end"), plural: t("kind.open_ends") },
  Slot: { name: t("kind.slot"), plural: t("kind.slots") },
  Train: { name: t("kind.train"), plural: t("kind.trains") },
  Destination: { name: t("kind.destination"), plural: t("kind.destinations") },
  Strategy: { name: t("kind.strategy"), plural: t("kind.strategies") },
  Hub: { name: t("kind.hub"), plural: t("kind.hubs") },
  PulseMotor: { name: t("kind.pulse_motor"), plural: t("kind.pulse_motors") },
};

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

const PULSE_STATE: Record<PulseState, Text> = {
  A: t("field.pulse_state_a"),
  B: t("field.pulse_state_b"),
};

const HUB_STATE: Record<HubState, Text> = {
  Disconnected: t("hub.state.disconnected"),
  Scanning: t("hub.state.scanning"),
  Connecting: t("hub.state.connecting"),
  Downloading: t("hub.state.downloading"),
  Starting: t("hub.state.starting"),
  Configuring: t("hub.state.configuring"),
  Ready: t("hub.state.ready"),
};

const HUB_FAILURE_REASON: Record<HubFailureReason, Text> = {
  FirmwareTooOld: t("hub.failure.firmware_too_old"),
  HubUnfit: t("hub.failure.hub_unfit"),
  DownloadRejected: t("hub.failure.download_rejected"),
  ProgramFailed: t("hub.failure.program_failed"),
  ConfigurationNotTaken: t("hub.failure.configuration_not_taken"),
  StatusOverdue: t("hub.failure.status_overdue"),
  ProgramEnded: t("hub.failure.program_ended"),
  Unresponsive: t("hub.failure.unresponsive"),
  ConnectionEnded: t("hub.failure.connection_ended"),
};

/** The reasons a hub can fail for in several hub states. */
const IN_SEVERAL_HUB_STATES: HubFailureReason[] = [
  "StatusOverdue",
  "ProgramEnded",
  "Unresponsive",
  "ConnectionEnded",
];

/** A hub's failure in words: its reason, with the hub state it failed in where that tells more. */
export function hubFailureText({ hub_state_when_failed, reason }: HubFailure): Text {
  if (reason === "ConnectionEnded" && hub_state_when_failed === "Connecting") {
    return t("hub.failure.could_not_connect");
  }
  if (hub_state_when_failed === "Disconnected" || !IN_SEVERAL_HUB_STATES.includes(reason)) {
    return HUB_FAILURE_REASON[reason];
  }
  const hubState = t(`hub.failure.state.${hub_state_when_failed}`);
  return t("hub.failure.while", HUB_FAILURE_REASON[reason], hubState);
}

/** A mark of the core in words. */
export const markText = (mark: Mark): Text => t(`mark.${mark}`);

/** What a status slot is the state of, in words. */
export const statusLabel = (label: StatusLabel): Text => t(`status.${label}`);

/**
 * A part of a status slot in words, or `null` for a subject, which shows as
 * its panel handle.
 */
export function statusWords(part: StatusPart): Text | null {
  if ("Word" in part) return t(`state.${part.Word}`);
  if ("Heading" in part) return t("state.heading", COMPASS[part.Heading]);
  if ("Turn" in part) return TURN[part.Turn];
  if ("HubState" in part) return HUB_STATE[part.HubState];
  if ("HubFailure" in part) return hubFailureText(part.HubFailure);
  if ("PulseState" in part) return PULSE_STATE[part.PulseState];
  return null;
}

/** A title of the core in words, or the user's own name as it is. */
export function titleText(title: SubjectTitle): Text {
  if ("Named" in title) return verbatim(title.Named);
  const { kind, id } = title.Unnamed;
  return t("title.unnamed", kindWords[kind].name, id);
}

/** What a subject is called, wherever one is named. */
export const titleOf = (subject: Subject, session: Session): Text =>
  titleText(session.title(subject));
