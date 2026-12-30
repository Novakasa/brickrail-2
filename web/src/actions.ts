import { Pause, Play, Plus, Redo2, Save, Square, Undo2, type LucideIcon } from "lucide-react";
import type { Interaction } from "./interaction";
import type { Session } from "./session";
import { t, type Text } from "./text";
import type { Action, ActionOffer, ActionUnavailableReason, LayoutCommandRefusal, Request } from "./types";

/**
 * The groups of the toolbar, in the order they sit in: what the layout is,
 * then what holds in either mode, then the mode and after it the mode's own.
 */
export const BAR_GROUPS = ["layout", "history", "mode", "run", "control"] as const;
export type BarGroup = (typeof BAR_GROUPS)[number];

/**
 * How an action shows. What it does, where it applies and why it may not be
 * had are the core's: see "Actions" in `docs/design/interaction.md`.
 */
type Showing = {
  label: Text | ((offer: ActionOffer) => Text);
  /**
   * The symbol its control shows in place of the label, for the few actions
   * a symbol says to everyone. The label then names the control.
   */
  icon?: LucideIcon;
  /** A key that runs it, as `KeyboardEvent.key`, with `Mod+` and `Shift+`. */
  shortcut?: string;
  /** The group of the toolbar it sits in, where it sits there. */
  bar?: BarGroup;
  /**
   * Whether it keeps its place in the toolbar in a mode it cannot be had
   * in, because it shows something there too.
   */
  showsInEveryMode?: boolean;
  /** Whether its control is a checkbox with the label beside it: it sets something that stays. */
  checkbox?: boolean;
  /** Whether it sits in the layout menu, with what else is done to a layout. */
  menu?: boolean;
  /**
   * Whether it is one of the few every kind of subject has in its own way,
   * such as moving and deleting: they sit together, apart from the rest.
   */
  common?: boolean;
};

/**
 * Deleting what the selection covers of one kind. A selected subject has
 * the one, called just that; a set of tracks has one for each kind it
 * covers, named for what it takes away. The key takes the first.
 */
const removes = (several?: (count: number) => Text): Showing => ({
  label: ({ count }) => (count !== null && several ? several(count) : t("action.delete")),
  shortcut: "Delete",
  common: true,
});

const showings: Record<Action, Showing> = {
  ModeEdit: { label: t("action.mode.edit"), bar: "mode" },
  ModeControl: { label: t("action.mode.control"), bar: "mode" },
  // In control mode it says what kind of run this is.
  VirtualOnlyToggle: {
    label: t("action.run.virtual_only"),
    bar: "run",
    showsInEveryMode: true,
    checkbox: true,
  },
  StrategiesStart: { label: t("action.strategies.start"), icon: Play, bar: "control" },
  StrategiesPause: { label: t("action.strategies.pause"), icon: Pause, bar: "control" },
  TrainsStop: { label: t("action.trains.stop"), icon: Square, bar: "control" },
  Undo: { label: t("action.undo"), icon: Undo2, shortcut: "Mod+z", bar: "history" },
  Redo: { label: t("action.redo"), icon: Redo2, shortcut: "Mod+Shift+z", bar: "history" },
  // Saving a layout without unsaved changes does nothing, and the key must
  // not fall through to the browser's own save.
  LayoutSave: { label: t("action.layout.save"), icon: Save, shortcut: "Mod+s", bar: "layout" },
  LayoutRevert: { label: t("action.layout.revert"), menu: true },
  TrackMove: { label: t("action.move"), shortcut: "m", common: true },
  TrainPlace: { label: t("action.train.place") },
  DestinationWrap: { label: t("action.destination.wrap") },
  TrainRelocate: { label: t("action.move"), shortcut: "m", common: true },
  TrainSend: { label: t("action.train.send"), shortcut: "g" },
  TrainHalt: { label: t("action.train.halt") },
  TrainStrategyStart: { label: t("action.train.strategy.start") },
  TrainStrategyPause: { label: t("action.train.strategy.pause") },
  TrainPut: { label: t("action.move"), shortcut: "m", common: true },
  SwitchThrow: { label: t("action.switch.throw"), shortcut: "t" },
  StrategyDefaultSet: { label: t("action.strategy.default.set") },
  StrategyDefaultUnset: { label: t("action.strategy.default.unset") },
  DeleteTracks: removes((count) => t("action.track.delete", count)),
  DeleteBlocks: removes((count) => t("action.block.remove", count)),
  DeleteMarkers: removes((count) => t("action.marker.remove", count)),
  DeletePortals: removes(),
  DeleteTrain: removes(),
  DeleteDestination: removes(),
  DeleteStrategy: removes(),
  DeleteHub: removes(),
  DeletePulseMotor: removes(),
  HubConnect: { label: t("action.hub.connect") },
  HubDisconnect: { label: t("action.hub.disconnect") },
  HubsDiscover: { label: t("action.hubs.discover") },
  SwitchPulseMotorSlotsCreate: { label: t("action.switch.pulse_motor_slots.create") },
  SwitchPulseMotorSlotAdd: { label: t("action.switch.pulse_motor_slot.add") },
  BlockAdd: { label: t("action.block.add") },
  MarkerAdd: { label: t("action.marker.add") },
  PortalAdd: { label: t("action.portal.add") },
  TrainAdd: { label: t("action.train.add"), icon: Plus },
  DestinationAdd: { label: t("action.destination.add"), icon: Plus },
  StrategyAdd: { label: t("action.strategy.add"), icon: Plus },
  HubAdd: { label: t("action.hub.add"), icon: Plus },
  PulseMotorAdd: { label: t("action.pulse_motor.add"), icon: Plus },
};

/** Why a layout command is refused, in words. */
export function refusalText(refusal: LayoutCommandRefusal): Text {
  if (refusal === "ControlRuns") return t("reason.control_runs");
  if (refusal === "Connecting") return t("reason.connecting");
  return t("reason.rejected", JSON.stringify(refusal.Rejected));
}

function reasonText(reason: ActionUnavailableReason): Text {
  if (typeof reason !== "string") return refusalText(reason.Refused);
  switch (reason) {
    case "ControlRuns":
      return t("reason.control_runs");
    case "Connecting":
      return t("reason.connecting");
    case "ControlOnly":
      return t("reason.control_only");
    case "NoTransport":
      return t("reason.no_transport");
    case "NoStrategies":
      return t("action.strategies.none");
    case "AllStrategiesRun":
      return t("action.strategies.start.all");
    case "NoStrategyRuns":
      return t("action.strategies.pause.none");
    case "NothingToStop":
      return t("action.trains.stop.nothing");
    case "NothingToUndo":
      return t("action.undo.nothing");
    case "NothingToRedo":
      return t("action.redo.nothing");
    case "NothingToRevert":
      return t("action.layout.revert.nothing");
    case "TrainDrives":
      return t("action.train.relocate.driving");
    case "SwitchHeld":
      return t("action.switch.throw.held");
  }
}

/** An offered action with what a control for it shows. */
export type Offered = {
  action: Action;
  label: Text;
  icon?: LucideIcon;
  shortcut?: string;
  bar?: BarGroup;
  checkbox: boolean;
  menu: boolean;
  common: boolean;
  pressed: boolean;
  /** Whether what it asks for is under way and not yet there. */
  underWay: boolean;
  /**
   * Whether it is disabled for belonging to the other mode alone. The
   * toolbar leaves such an action out, so that it shows a mode's own.
   */
  otherMode: boolean;
  /** Why it is offered disabled, or `null`. */
  reason: Text | null;
};

/** The actions offered as things stand, each with what a control for it shows. */
export function offered(interaction: Interaction): Offered[] {
  return interaction.offers().map((offer) => {
    const { label, icon, shortcut, bar, checkbox, menu, common, showsInEveryMode } =
      showings[offer.action];
    return {
      action: offer.action,
      label: typeof label === "string" ? label : label(offer),
      icon,
      shortcut,
      bar,
      checkbox: checkbox ?? false,
      menu: menu ?? false,
      common: common ?? false,
      pressed: offer.pressed,
      underWay: offer.under_way,
      otherMode:
        !showsInEveryMode &&
        (offer.reason === "ControlRuns" || offer.reason === "ControlOnly"),
      reason: offer.reason && reasonText(offer.reason),
    };
  });
}

/** What a request asks, in words. */
export function promptOf(request: Request, session: Session): Text {
  if ("Place" in request) return t("action.track.move.prompt");
  const pick = request.Pick;
  const name = (train: number) => session.trains().get(train)?.name ?? "";
  if ("Relocate" in pick) return t("action.train.relocate.prompt", name(pick.Relocate.train));
  if ("Put" in pick) return t("action.train.relocate.prompt", name(pick.Put.train));
  if ("Send" in pick) return t("action.train.send.prompt", name(pick.Send.train));
  if ("Home" in pick) return t("action.train.home.prompt", name(pick.Home.train));
  if ("Portal" in pick) return t("action.portal.add.prompt");
  if ("DestinationBlock" in pick) return t("field.destination.blocks.add.prompt");
  return t("field.strategy.stops.add.prompt");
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
