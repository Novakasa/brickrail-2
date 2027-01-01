import {
  Flag,
  Link2,
  MapPin,
  Move,
  Navigation,
  NavigationOff,
  OctagonAlert,
  Pause,
  Play,
  Plug,
  Plus,
  Redo2,
  Save,
  Shuffle,
  Square,
  SquarePlus,
  Star,
  StarOff,
  TrainFront,
  Trash2,
  Undo2,
  Unplug,
  Zap,
  type LucideIcon,
} from "lucide-react";
import type { Interaction } from "./interaction";
import type { Session } from "./session";
import { titleText } from "./subjects";
import { t, type Text } from "./text";
import type {
  Action,
  ActionOffer,
  ActionUnavailableReason,
  ActionWording,
  LayoutCommandRefusal,
  Request,
  RequestPrompt,
} from "./types";

/**
 * The groups of the toolbar, in the order they sit in: what the layout is,
 * then what holds in either mode, then the mode and after it the mode's own.
 * The emergency stop sits right beside the mode, where it is found at once.
 */
export const BAR_GROUPS = ["layout", "history", "mode", "emergency", "run", "control"] as const;
export type BarGroup = (typeof BAR_GROUPS)[number];

/**
 * How the control of an action shows, beside what the core says of it. What
 * it does, what it is called, where it applies and why it may not be had
 * are the core's: see "Actions" in `docs/design/interaction.md`.
 */
type Showing = {
  /**
   * The symbol its control shows in place of the label, for the few actions
   * a symbol says to everyone. The label then names the control.
   */
  icon?: LucideIcon;
  /**
   * The symbol its control shows where there is no room for the label: in
   * a row of the inventory. The label then names the control.
   */
  glyph?: LucideIcon;
  /** A key that runs it, as `KeyboardEvent.key`, with `Mod+` and `Shift+`. */
  shortcut?: string;
  /** The group of the toolbar it sits in, where it sits there. */
  bar?: BarGroup;
  /** Whether its control is a checkbox with the label beside it: it sets something that stays. */
  checkbox?: boolean;
  /** Whether it is for when something is wrong: its control has the colour of that. */
  urgent?: boolean;
  /** Whether it sits in the layout menu, with what else is done to a layout. */
  menu?: boolean;
  /**
   * Whether it is one of the few every kind of subject has in its own way,
   * such as moving and deleting: they sit together, apart from the rest.
   */
  common?: boolean;
};

/** Deleting what the selection covers of one kind. The key takes the first. */
const removes: Showing = { shortcut: "Delete", common: true, glyph: Trash2 };

/** Saying where a train stands, in either mode. */
const teleports: Showing = { shortcut: "m", glyph: Zap };

/** The actions whose control shows as more than its label in the inspector. */
const showings: Partial<Record<Action, Showing>> = {
  ModeEdit: { bar: "mode" },
  ModeControl: { bar: "mode" },
  VirtualOnlyToggle: { bar: "run", checkbox: true },
  StrategiesStart: { icon: Play, bar: "control" },
  StrategiesPause: { icon: Pause, bar: "control" },
  TrainsStop: { icon: Square, bar: "control" },
  EmergencyStop: { icon: OctagonAlert, bar: "emergency", urgent: true },
  Undo: { icon: Undo2, shortcut: "Mod+z", bar: "history" },
  Redo: { icon: Redo2, shortcut: "Mod+Shift+z", bar: "history" },
  // Saving a layout without unsaved changes does nothing, and the key must
  // not fall through to the browser's own save.
  LayoutSave: { icon: Save, shortcut: "Mod+s", bar: "layout" },
  LayoutRevert: { menu: true },
  TrackMove: { shortcut: "m", common: true, glyph: Move },
  TrainRelocate: teleports,
  TrainPut: teleports,
  TrainPlace: { glyph: TrainFront },
  DestinationWrap: { glyph: Flag },
  TrainSend: { shortcut: "g", glyph: Navigation },
  TrainHalt: { glyph: NavigationOff },
  TrainStrategyStart: { glyph: Play },
  TrainStrategyPause: { glyph: Pause },
  SwitchThrow: { shortcut: "t", glyph: Shuffle },
  StrategyDefaultSet: { glyph: Star },
  StrategyDefaultUnset: { glyph: StarOff },
  HubPrepare: { glyph: Plug },
  HubDisconnect: { glyph: Unplug },
  BlockAdd: { glyph: SquarePlus },
  MarkerAdd: { glyph: MapPin },
  PortalAdd: { glyph: Link2 },
  DeleteTracks: removes,
  DeleteBlocks: removes,
  DeleteMarkers: removes,
  DeletePortals: removes,
  DeleteTrain: removes,
  DeleteDestination: removes,
  DeleteStrategy: removes,
  DeleteHub: removes,
  DeletePulseMotor: removes,
  TrainAdd: { icon: Plus },
  DestinationAdd: { icon: Plus },
  StrategyAdd: { icon: Plus },
  HubAdd: { icon: Plus },
  PulseMotorAdd: { icon: Plus },
};

/** What the core calls an action as it is offered, in words. */
function actionLabel(wording: ActionWording): Text {
  if ("Named" in wording) return t(`action.${wording.Named}`);
  const [label, count] = wording.Counted;
  return t(`action.${label}`, count);
}

/** Why a layout command is refused, in words. */
export function refusalText(refusal: LayoutCommandRefusal): Text {
  if (refusal === "ControlRuns") return t("reason.control_runs");
  if (refusal === "Connecting") return t("reason.connecting");
  return t("reason.rejected", JSON.stringify(refusal.Rejected));
}

function reasonText(reason: ActionUnavailableReason): Text {
  return typeof reason === "string" ? t(`reason.${reason}`) : refusalText(reason.refused);
}

/** An offered action with what a control for it shows. */
export type Offered = {
  action: Action;
  label: Text;
  icon?: LucideIcon;
  glyph?: LucideIcon;
  shortcut?: string;
  bar?: BarGroup;
  checkbox: boolean;
  urgent: boolean;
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

/** Offers of the core, each with what a control for it shows. */
export function shownAs(offers: ActionOffer[]): Offered[] {
  return offers.map((offer) => {
    const { icon, glyph, shortcut, bar, checkbox, urgent, menu, common } =
      showings[offer.action] ?? {};
    return {
      action: offer.action,
      label: actionLabel(offer.label),
      icon,
      glyph,
      shortcut,
      bar,
      checkbox: checkbox ?? false,
      urgent: urgent ?? false,
      menu: menu ?? false,
      common: common ?? false,
      pressed: offer.pressed,
      underWay: offer.under_way,
      otherMode: offer.other_mode_only,
      reason: offer.reason && reasonText(offer.reason),
    };
  });
}

/** The actions offered as things stand, each with what a control for it shows. */
export const offered = (interaction: Interaction): Offered[] => shownAs(interaction.offers());

/** A prompt of the core in words. */
export function promptText(prompt: RequestPrompt): Text {
  if ("Named" in prompt) return t(`prompt.${prompt.Named}`);
  const [label, train] = prompt.ForTrain;
  return t(`prompt.${label}`, titleText(train));
}

/** What a request asks, in words. */
export const promptOf = (request: Request, session: Session): Text =>
  promptText(session.prompt(request));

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
