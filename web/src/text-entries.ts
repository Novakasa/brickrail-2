/**
 * Every piece of text the UI shows, one entry each. The UI reads an entry
 * with `t` of `text.ts` and writes no text of its own.
 *
 * An entry marked `placeholder` was written by an agent and is not signed
 * off. The developer signs an entry off by removing the mark, and only the
 * developer does; an agent that adds an entry or changes its text sets the
 * mark. Opening the page with `?text` shows placeholders in ⟦brackets⟧.
 */
export type Entry = {
  /** Where it shows: a hint for whoever reviews it. */
  where: string;
  placeholder?: true;
  /** The text, or what makes it from the parts that vary. */
  text: string | ((...parts: never[]) => string);
};

export const entries = {
  // Modes and the toolbar.

  "action.mode.edit": {
    where: "Toolbar: the button that enters edit mode",
    text: "Edit",
  },
  "action.mode.control": {
    where: "Toolbar: the button that enters control mode",
    text: "Control",
  },
  "action.undo": {
    where: "Toolbar",
    text: "Undo",
  },
  "action.undo.nothing": {
    where: "Tooltip of Undo while it is disabled",
    text: "Nothing to undo",
  },
  "action.redo": {
    where: "Toolbar",
    text: "Redo",
  },
  "action.redo.nothing": {
    where: "Tooltip of Redo while it is disabled",
    text: "Nothing to redo",
  },
  "action.strategies.start": {
    where: "Toolbar, in control mode: starts the strategy of every train",
    text: "Start strategies",
  },
  "action.strategies.pause": {
    where: "Toolbar, in control mode: pauses the strategy of every train",
    text: "Pause strategies",
  },
  "action.strategies.none": {
    where: "Toolbar, in control mode: why Start strategies and Pause strategies are disabled when no train on the track follows a strategy",
    text: "No active strategies",
  },
  "action.strategies.start.all": {
    where: "Toolbar, in control mode: why Start strategies is disabled when every strategy runs",
    text: "No inactive strategies",
  },
  "action.strategies.pause.none": {
    where: "Toolbar, in control mode: why Pause strategies is disabled when no strategy runs",
    text: "No active strategies",
  },
  "action.trains.stop": {
    where: "Toolbar, in control mode, beside Start strategies and Pause strategies: pauses every strategy and clears every train's destination",
    text: "Stop trains",
  },
  "action.trains.stop.nothing": {
    where: "Toolbar, in control mode: why Stop trains is disabled when no train has a destination and no strategy runs",
    text: "No active strategies or plans",
  },
  "action.layout.save": {
    where: "Toolbar",
    text: "Save",
  },
  "action.layout.revert": {
    where: "Layout menu: button under the list of layouts",
    text: "Revert",
  },
  "action.layout.revert.nothing": {
    where: "Tooltip of Revert while it is disabled",
    text: "No unsaved changes",
  },
  "action.layout.revert.confirm": {
    where: "Browser dialog that asks before Revert goes ahead",
    text: "Revert to last saved state?",
  },

  // Why something cannot be had.

  "reason.control_runs": {
    where:
      "Tooltip of an edit-mode control and of the layout menu's button in control mode, the error of a store call, and inside a rejection",
    text: "Disabled in control mode",
  },
  "reason.control_only": {
    where: "Tooltip of a control-mode action in the inspector, in edit mode",
    text: "Disabled in control mode",
  },
  "reason.rejected": {
    where:
      "Tooltip of a disabled action, field button or dropdown entry, under a field, in the events panel, and in the status bar: a rejection, shown as its JSON",
    text: (rejection: string) => `Rejected action: ${rejection}`,
  },
  "field.invalid": {
    where: "Under a field whose typed value is not one it takes, and tooltip of a dropdown entry that stands for no value",
    text: "Invalid value",
  },

  // The status bar and tooltips.

  "hint.stroke": {
    where: "Status bar, while a drag lays track",
    placeholder: true,
    text: "Laying track",
  },
  "hint.select": {
    where: "Status bar, while a drag selects tracks",
    placeholder: true,
    text: "Selecting tracks",
  },
  "hint.grip": {
    where: "Status bar, while the pointer is on what a drag lays track from: the grip of a selected track or of a selected slot",
    placeholder: true,
    text: "Drag to lay track",
  },
  "hint.slot": {
    where: "Status bar, while the pointer is on a slot no track touches that is not selected",
    placeholder: true,
    text: "Click to select, then lay track from here",
  },
  "hint.home": {
    where: "Status bar, while the pointer is on a train's home ring",
    placeholder: true,
    text: (train: string) => `Home of ${train}`,
  },
  "hint.carry.send": {
    where: "Status bar, in control mode, while a train is dragged by its symbol",
    placeholder: true,
    text: "Release to send to block",
  },
  "hint.carry.relocate": {
    where: "Status bar, in edit mode, while a train is dragged by its symbol",
    placeholder: true,
    text: "Release to relocate",
  },
  "hint.carry.home": {
    where: "Status bar, while a train's home ring is dragged",
    placeholder: true,
    text: "Release to set home",
  },
  "key.mod": {
    where: "Tooltip and status bar: the key that goes with a letter in a shortcut, off a Mac",
    placeholder: true,
    text: "Ctrl",
  },
  "key.mod.mac": {
    where: "Tooltip and status bar: the key that goes with a letter in a shortcut, on a Mac",
    placeholder: true,
    text: "⌘",
  },
  "key.shift": {
    where: "Tooltip and status bar: a key of a shortcut",
    placeholder: true,
    text: "Shift",
  },
  "key.delete": {
    where: "Tooltip and status bar: a key of a shortcut",
    placeholder: true,
    text: "Del",
  },

  // The layout menu and the layouts of the store.

  "layouts.title": {
    where: "Tooltip of the toolbar button that opens the layout menu",
    text: "Layouts",
  },
  "layouts.rename": {
    where: "Layout menu: button on each layout",
    text: "Rename",
  },
  "layouts.rename.ask": {
    where: "Browser dialog that asks for the new name of a layout",
    text: "New layout name",
  },
  "layouts.export": {
    where: "Layout menu: button on each layout",
    text: "Export",
  },
  "layouts.delete": {
    where: "Layout menu: button on each layout",
    text: "Delete",
  },
  "layouts.delete.confirm": {
    where: "Browser dialog that asks before a layout is deleted",
    text: (name: string) => `Delete layout "${name}"?`,
  },
  "layouts.new": {
    where: "Layout menu: button below the list",
    text: "New",
  },
  "layouts.new.ask": {
    where: "Browser dialog that asks for the name of a new layout",
    text: "Name for new layout",
  },
  "layouts.import": {
    where: "Layout menu: button below the list",
    text: "Import…",
  },
  "layouts.name.untitled": {
    where: "Name of the layout made when the store has none",
    text: "Untitled",
  },
  "layouts.name.imported": {
    where: "Name of a layout imported from a file whose name gives none",
    text: "Imported",
  },
  "layouts.error.missing": {
    where: "Layout menu: error of a store call",
    text: (name: string) => `Layout missing: "${name}"`,
  },
  "layouts.error.taken": {
    where: "Layout menu: error of New and Rename",
    text: (name: string) => `Layout "${name}" already exists`,
  },
  "layouts.error.unnamed": {
    where: "Layout menu: error of New and Rename",
    text: "Can't set empty name",
  },
  "layouts.error.long_name": {
    where: "Layout menu: error of New and Rename",
    text: "Name too long",
  },
  "layouts.error.not_imported": {
    where: "Layout menu: error of Import, with the decoder's own message",
    text: (error: string) => `Error on import: ${error}`,
  },
  "layouts.error.not_opened": {
    where: "Layout menu: error of opening a layout, with the decoder's own message",
    text: (name: string, error: string) => `"${name}" could not be opened: ${error}`,
  },
  "layouts.error.store_failed": {
    where:
      "Layout menu: error of a store call on a daemon whose layout folder could not be read or written, with the system's own message",
    text: (error: string) => `Layout store error: ${error}`,
    placeholder: true,
  },
  "layouts.error.host_lost": {
    where: "Layout menu: error of a store call when the connection to the daemon has ended",
    text: "Connection to the host lost",
    placeholder: true,
  },

  // The inspector and what every panel shares.

  "panel.inventory": {
    where: "Toolbar, at its start: tooltip of the button that shows and shuts the inventory",
    placeholder: true,
    text: "Inventory",
  },
  "panel.inspector": {
    where: "Toolbar, at its end: tooltip of the button that shows and shuts the inspector",
    placeholder: true,
    text: "Inspector",
  },

  "request.cancel": {
    where:
      "Inspector: button that ends a pick or place request, beside its prompt at the field that started it, else under the prompt",
    text: "Cancel",
  },
  "inspector.empty": {
    where: "Inspector: all it shows while nothing is selected",
    placeholder: true,
    text: "Nothing selected",
  },
  "inspector.status": {
    where: "Inspector: heading over the selected subject's status: of a hub in every mode, of anything else in control mode",
    text: "Status",
  },
  "inspector.actions": {
    where:
      "Inspector: heading over the actions the selection offers, and over the prompt of a request that no field shown started",
    text: "Actions",
  },
  "inspector.fields": {
    where: "Inspector: heading over the selected subject's fields",
    text: "Properties",
  },
  "inspector.related": {
    where: "Inspector: heading over the related subjects",
    text: "Related",
  },
  "relation.home_of": {
    where: "Inspector, related subjects: label over the train that has its home in a block",
    text: "Home of",
  },
  "relation.followed_by": {
    where: "Inspector, related subjects: label over the trains that follow a strategy",
    text: "Assigned trains",
  },
  "relation.named_by": {
    where: "Inspector, related subjects: label over the destinations that name a block",
    text: "Destinations",
  },
  "relation.stop_of": {
    where:
      "Inspector, related subjects: label over the strategies that send trains to a destination",
    text: "Strategies",
  },
  "relation.remove": {
    where:
      "Inspector, related subjects: tooltip of the ✕ button that takes the selected subject out of the related one, with the related one's name",
    text: (from: string) => `Remove from ${from}`,
  },
  "relation.remove.several": {
    where:
      "Inspector, related subjects: tooltip of the ✕ button where the related subject names the selected one several times, with how often and the related one's name",
    text: (n: number, from: string) => `Remove all ${n} from ${from}`,
  },
  "relation.remove.symbol.several": {
    where:
      "Inspector, related subjects: the ✕ button where the related subject names the selected one several times, with how often",
    text: (n: number) => `✕ ×${n}`,
  },
  "inspector.covers": {
    where: "Inspector: under the heading of a selection of tracks, what else it covers",
    text: (counts: string[]) => `attached ${counts.join(", ")}`,
  },
  "title.unnamed": {
    where:
      "What a subject of a kind without names is called, everywhere one is named: the name of its kind and its id",
    text: (kind: string, id: string) =>
      `${kind.charAt(0).toUpperCase()}${kind.slice(1)} ${id}`,
  },
  count: {
    where:
      "Inspector: the heading of a selection of tracks, what it covers, the link to many related tracks, and a train's destination tag for several unnamed blocks",
    text: (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`),
  },
  "notice.displaced": {
    where: "Events panel, in control mode",
    text: (train: string, block: string) =>
      `${train} was displaced to ${block}: Original block occupied.`,
  },
  "notice.unreachable": {
    where: "Events panel, in control mode: a train's strategy passed over a destination the train could not reach",
    text: (train: string, destination: string) =>
      `${train}: ${destination} unreachable. Destination skipped.`,
  },
  "notice.strategyFailed": {
    where: "Events panel, in control mode: a train's strategy found no destination the train could go to, and stopped",
    text: (train: string) =>
      `${train}: No destination in strategy reachable.`,
  },
  "notice.dismiss": {
    where: "Events panel: tooltip and name of the button with a cross on each notice and on a rejection",
    text: "Dismiss",
  },

  // Fields.

  "field.name": {
    where: "Inspector: label of the name of a block, train, destination, strategy, hub or pulse motor",
    text: "Name",
  },
  "field.reference.choose": {
    where:
      "Inspector: a reference field's dropdown while the field names nothing and has to name something, and the dropdown of discovered hubs while the hub's name is none of them",
    text: "Choose…",
  },
  "field.reference.add": {
    where:
      "Inspector: the dropdown or the pick button under a list that adds a row to it, with the list's own text for adding",
    text: (adding: string) => `${adding}…`,
  },
  "field.reference.pick": {
    where:
      "Inspector: a reference field's button that starts a pick on the canvas, with the kind of subject picked",
    text: (kind: string) => `Click ${kind}…`,
  },
  "field.reference.clear": {
    where:
      "Inspector: the button of a reference field without a dropdown that sets it to nothing, and its tooltip",
    text: "Clear",
  },
  "row.up": {
    where: "Inspector: tooltip of a list row's ↑ button",
    text: "Move upward",
  },
  "row.up.symbol": {
    where: "Inspector: button on a list row",
    text: "↑",
  },
  "row.down": {
    where: "Inspector: tooltip of a list row's ↓ button",
    text: "Move below",
  },
  "row.down.symbol": {
    where: "Inspector: button on a list row",
    text: "↓",
  },
  "row.remove": {
    where: "Inspector: tooltip of a list row's ✕ button",
    text: "Remove",
  },
  "row.remove.symbol": {
    where: "Inspector: button on a list row",
    text: "✕",
  },

  // Tracks.

  "kind.track": {
    where: "Counts in the inspector; what a track without a name is called, before its id",
    text: "track",
  },
  "kind.tracks": {
    where: "Counts in the inspector, and inventory: heading over the tracks",
    text: "tracks",
  },
  "field.track.travel": {
    where: "Inspector: label of a track's field for which ways trains may travel along it",
    placeholder: true,
    text: "Travel allowed",
  },
  "field.track.travel.both": {
    where: "Inspector: a track's travel field, trains travel along the track both ways",
    placeholder: true,
    text: "Both ways",
  },
  "field.track.travel.only": {
    where: "Inspector: a track's travel field, trains travel along the track only toward the given compass direction",
    placeholder: true,
    text: (compass: string) => `Only ${compass.toLowerCase()}`,
  },
  "field.track.travel.neither": {
    where: "Inspector: a track's travel field, no train travels along the track",
    placeholder: true,
    text: "Neither way",
  },
  "action.move": {
    where: "Inspector action on tracks, blocks and trains, beside Delete",
    text: "Move",
  },
  "action.delete": {
    where: "Inspector action on a selected subject, beside Move",
    text: "Delete",
  },
  "action.track.delete": {
    where: "Inspector action on a selection of tracks",
    text: (n: number) => (n === 1 ? "Delete track" : `Delete ${n} tracks`),
  },
  "action.track.move.prompt": {
    where: "Inspector and status bar: prompt while Move waits for a place on the canvas",
    text: "Click to place",
  },

  // Blocks.

  "kind.block": {
    where: "Counts in the inspector; what a block without a name is called, before its id",
    text: "block",
  },
  "kind.blocks": {
    where: "Counts in the inspector, and inventory: heading over the blocks",
    text: "blocks",
  },
  "field.block.waiting": {
    where: "Inspector: label of a block's field for which way round a train may wait in it",
    text: "Stopped trains allowed",
  },
  "field.block.waiting.either": {
    where: "Inspector: a block's waiting field, a train may wait in the block either way round",
    text: "Always",
  },
  "field.block.waiting.facing": {
    where: "Inspector: a block's waiting field, a train may wait in the block only when it points the given compass direction",
    text: (compass: string) => `Facing ${compass.toLowerCase()}`,
  },
  "field.block.waiting.never": {
    where: "Inspector: a block's waiting field, no train waits in the block",
    text: "Never",
  },
  "field.block.reversing": {
    where: "Inspector: label of a block's checkbox for whether a train may reverse in it",
    text: "Reversing allowed",
  },
  "field.block.passthrough_speed": {
    where: "Inspector: label of a block's passthrough speed for one way of travelling, named by the compass direction it leads",
    placeholder: true,
    text: (compass: string) => `Passthrough speed ${compass.toLowerCase()}`,
  },
  "speed.slow": {
    where: "Inspector: the slow speed, an option of a block's passthrough speed field",
    placeholder: true,
    text: "Slow",
  },
  "speed.cruise": {
    where: "Inspector: the cruise speed, an option of a block's passthrough speed field",
    placeholder: true,
    text: "Cruise",
  },
  "speed.fast": {
    where: "Inspector: the fast speed, an option of a block's passthrough speed field",
    placeholder: true,
    text: "Fast",
  },
  "action.block.remove": {
    where: "Inspector action on a selection of tracks that covers blocks",
    text: (n: number) => (n === 1 ? "Remove block" : `Remove ${n} blocks`),
  },
  "block.new_name": {
    where: "The name a new block is given, with the first number no block's name has yet",
    text: (n: number) => `Block ${n}`,
  },
  "action.block.add": {
    where: "Inspector action on tracks that can form a block",
    text: "Create block",
  },

  // Markers.

  "kind.marker": {
    where: "Counts in the inspector; what a marker without a name is called, before its id",
    text: "marker",
  },
  "kind.markers": {
    where: "Counts in the inspector, and inventory: heading over the markers",
    text: "markers",
  },
  "action.marker.remove": {
    where: "Inspector action on a selection of tracks that covers markers",
    text: (n: number) => (n === 1 ? "Remove marker" : `Remove ${n} markers`),
  },
  "action.marker.add": {
    where: "Inspector action on a track without a marker",
    text: "Create marker",
  },
  "field.colour": {
    where: "Inspector: label of a marker's colour",
    text: "Color",
  },
  "colour.any": {
    where: "Inspector: a marker's colour, for the marker that matches every colour",
    text: "Any color",
  },
  "colour.red": {
    where: "Inspector: a marker's colour",
    text: "Red",
  },
  "colour.yellow": {
    where: "Inspector: a marker's colour",
    text: "Yellow",
  },
  "colour.green": {
    where: "Inspector: a marker's colour",
    text: "Green",
  },
  "colour.blue": {
    where: "Inspector: a marker's colour",
    text: "Blue",
  },
  "colour.cyan": {
    where: "Inspector: a marker's colour",
    text: "Cyan",
  },
  "colour.white": {
    where: "Inspector: a marker's colour",
    text: "White",
  },
  "colour.black": {
    where: "Inspector: a marker's colour",
    text: "Black",
  },

  // Portals, switches and open ends.

  "kind.portal": {
    where: "What a portal without a name is called, before its id",
    text: "portal",
  },
  "kind.portals": {
    where: "Inventory: heading over the portals",
    text: "portals",
  },
  "action.portal.add": {
    where: "Inspector action on an open end",
    text: "Create portal",
  },
  "action.portal.add.prompt": {
    where: "Inspector and status bar: prompt while Add portal waits for a pick",
    text: "Click to connect",
  },
  "kind.switch": {
    where: "Counts in the inspector; what a switch without a name is called, before its id",
    text: "switch",
  },
  "kind.switches": {
    where: "Counts in the inspector, and inventory: heading over the switches",
    text: "switches",
  },
  "switch.status.position": {
    where: "Inspector: a switch's status in control mode, label of the slot for its position",
    text: "Position",
  },
  "switch.turn.straight": {
    where: "Inspector: a switch's status in control mode, its position while set to the branch that leads straight on; and in the label of that branch's pulse motor states",
    text: "Straight",
  },
  "switch.turn.left": {
    where: "Inspector: a switch's status in control mode, its position while set to the branch that leads left; and in the label of that branch's pulse motor states",
    text: "Left",
  },
  "switch.turn.right": {
    where: "Inspector: a switch's status in control mode, its position while set to the branch that leads right; and in the label of that branch's pulse motor states",
    text: "Right",
  },
  "action.switch.throw": {
    where: "Inspector action on a switch, in control mode",
    text: "Cycle switch position",
  },
  "action.switch.throw.held": {
    where: "Tooltip of Throw switch while it is disabled",
    text: "Locked by train",
  },
  "kind.open_end": {
    where: "What an open end without a name is called, before its id",
    text: "dead end",
  },
  "kind.open_ends": {
    where: "Not shown yet",
    text: "dead ends",
  },
  "kind.slot": {
    where: "What a selected slot of the grid is called, before its id",
    text: "slot",
    placeholder: true,
  },
  "kind.slots": {
    where: "Not shown yet",
    text: "slots",
    placeholder: true,
  },

  // Trains.

  "kind.train": {
    where: "What a train without a name is called, before its id",
    text: "train",
  },
  "kind.trains": {
    where: "Inventory: heading over the trains",
    text: "trains",
  },
  "train.new_name": {
    where: "The name a new train is given, with the first number no train has yet",
    text: (n: number) => `Train ${n}`,
  },
  "train.mark.not_placed": {
    where: "Mark on a train that has no home",
    text: "inactive",
  },
  "action.train.add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the trains",
    text: "Create train",
  },
  "action.train.place": {
    where: "Inspector action on a block that is no train's home",
    text: "Place train",
  },
  "action.train.home.prompt": {
    where: "Inspector and status bar: prompt while a train's home waits for a pick, from its field or its home ring",
    text: (_train: string) => `Click to set home`,
  },
  "action.train.relocate.prompt": {
    where: "Inspector and status bar: prompt while Move waits for a pick of where a train stands",
    text: (_train: string) => `Click to relocate`,
  },
  "action.train.relocate.driving": {
    where: "Tooltip of Move on a train while it is disabled, in control mode",
    text: "Train busy",
  },
  "action.train.send": {
    where: "Inspector action on a train, in control mode",
    text: "Send to block",
  },
  "action.train.send.prompt": {
    where: "Inspector and status bar: prompt while Send to block or marker waits for a pick",
    text: (_train: string) =>
      `Click to send to block`,
  },
  "action.train.halt": {
    where: "Inspector action on a train with a destination, in control mode",
    text: "Clear destination",
  },
  "action.train.strategy.start": {
    where: "Inspector action on a train whose strategy is paused, in control mode",
    text: "Start strategy",
  },
  "action.train.strategy.pause": {
    where: "Inspector action on a train whose strategy runs, in control mode",
    text: "Pause strategy",
  },
  "field.train.strategy": {
    where: "Inspector: label of a train's strategy",
    text: "Strategy",
  },
  "field.train.strategy.none": {
    where:
      "Inspector: the option of a train's strategy dropdown for having none of its own, and what stands before the default strategy's name, which follows in brackets, while the train has none",
    text: "Default",
  },
  "field.train.home": {
    where: "Inspector: label of a train's home",
    text: "Home block",
  },
  "field.train.home.none": {
    where: "Inspector: a train's home while it has none",
    text: "Inactive",
  },
  "block.status.occupancy": {
    where: "Inspector: a block's status in control mode, label of the slot for whether a train holds it",
    text: "Occupancy",
  },
  "block.status.free": {
    where: "Inspector: a block's status in control mode, occupancy slot while no train holds it",
    text: "Free",
  },
  "block.status.held": {
    where: "Inspector: a block's status in control mode, occupancy slot while a train holds it, before a link to that train",
    text: "Occupied by",
  },
  "train.status.leg": {
    where: "Inspector: a train's status in control mode, label of the slot for the leg it is on",
    text: "Leg",
  },
  "train.status.plan": {
    where: "Inspector: a train's status in control mode, label of the slot for its plan",
    text: "Plan",
  },
  "train.status.strategy": {
    where: "Inspector: a train's status in control mode, label of the slot for the strategy it follows",
    text: "Strategy",
  },
  "train.status.standing": {
    where: "Inspector: a train's status in control mode, leg slot while it stands, before a link to its block",
    text: "Stationed at",
  },
  "train.status.driving": {
    where: "Inspector: a train's status in control mode, leg slot while it drives, before a link to the block its leg ends in",
    text: "Moving to",
  },
  "train.status.heading": {
    where: "Inspector: a train's status in control mode, leg and plan slots: after a block, the heading the train has there or is to have",
    text: (heading: string) => `facing ${heading}`,
  },
  "train.status.bound": {
    where: "Inspector: a train's status in control mode, plan slot while it has a destination, before a link to that destination or to the blocks it was sent to",
    text: "Bound for",
  },
  "train.status.unbound": {
    where: "Inspector: a train's status in control mode, plan slot while it has no destination",
    text: "No destination",
  },
  "train.status.strategy.none": {
    where: "Inspector: a train's status in control mode, strategy slot of a train that follows no strategy",
    text: "None",
  },
  "train.status.strategy.running": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, while it runs",
    text: "plan set",
  },
  "train.status.strategy.paused": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, while it is paused",
    text: "paused",
  },
  "train.status.strategy.failed": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, after it found no destination the train could go to and stopped",
    text: "failed",
  },
  "train.status.strategy.dwelling": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, while the train dwells before it is sent on",
    text: "waiting",
  },

  // Destinations.

  "kind.destination": {
    where: "What a destination without a name is called, before its id",
    text: "destination",
  },
  "kind.destinations": {
    where: "Inventory: heading over the destinations",
    text: "destinations",
  },
  "destination.new_name": {
    where: "The name a new destination is given, with the first number no destination's name has yet",
    text: (n: number) => `Destination ${n}`,
  },
  "destination.block_name.heading": {
    where:
      "The name a destination made from a block reached with a heading is given, with the block's name and the heading; one reached any way round is given the block's name alone",
    text: (block: string, heading: string) => `${block} (${heading})`,
  },
  "destination.block_name.again": {
    where:
      "The name a destination made from a block is given while another destination has the name it would get, with that name and the first number from 2 that makes it new",
    text: (name: string, n: number) => `${name} (${n})`,
  },
  "action.destination.add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the destinations",
    text: "Create destination",
  },
  "action.destination.wrap": {
    where: "Inspector action on a block, and on a selection of tracks that covers blocks",
    text: "Create destination",
  },
  "field.destination.blocks": {
    where: "Inspector: label of a destination's blocks",
    text: "Blocks",
  },
  "field.destination.blocks.add": {
    where: "Inspector: on the button that adds a block to a destination, before an ellipsis",
    text: "Add block",
  },
  "field.destination.blocks.add.prompt": {
    where: "Inspector and status bar: prompt while a destination waits for a pick of another block",
    text: "Click to add block",
  },
  "way.any": {
    where: "Inspector: how a destination's block is reached",
    text: "Any direction",
  },
  "compass.n": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "North",
  },
  "compass.ne": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "Northeast",
  },
  "compass.e": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "East",
  },
  "compass.se": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "Southeast",
  },
  "compass.s": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "South",
  },
  "compass.sw": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "Southwest",
  },
  "compass.w": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "West",
  },
  "compass.nw": {
    where:
      "Inspector: the heading a destination's block is reached with, and the heading in a train's status; and in the name given to a destination made from a block reached with a heading",
    text: "Northwest",
  },

  // Strategies.

  "kind.strategy": {
    where: "What a strategy without a name is called, before its id",
    text: "strategy",
  },
  "kind.strategies": {
    where: "Inventory: heading over the strategies",
    text: "strategies",
  },
  "strategy.mark.default": {
    where: "Mark on the default strategy",
    text: "default",
  },
  "strategy.new_name": {
    where: "The name a new strategy is given, with the first number no strategy's name has yet",
    text: (n: number) => `Strategy ${n}`,
  },
  "action.strategy.add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the strategies",
    text: "Create strategy",
  },
  "action.strategy.default.set": {
    where: "Inspector action on a strategy that is not the default",
    text: "Set as default",
  },
  "action.strategy.default.unset": {
    where: "Inspector action on the default strategy",
    text: "Clear as default",
  },
  "field.strategy.kind": {
    where: "Inspector: label of a strategy's kind",
    text: "Policy",
  },
  "field.strategy.kind.schedule": {
    where: "Inspector: a strategy's kind",
    text: "Schedule",
  },
  "field.strategy.kind.random": {
    where: "Inspector: a strategy's kind",
    text: "Random",
  },
  "field.strategy.dwell": {
    where: "Inspector: label of a strategy's dwell",
    text: "Wait duration",
  },
  "field.strategy.seed": {
    where: "Inspector: label of a random strategy's seed",
    text: "Seed",
  },
  "field.strategy.stops": {
    where: "Inspector: label of a schedule's destinations",
    text: "Stops",
  },
  "field.strategy.stops.add": {
    where: "Inspector: in the dropdown that adds a destination to a schedule, before an ellipsis",
    text: "Add stop",
  },
  "field.strategy.stops.add.block": {
    where:
      "Inspector: under a schedule's stops, the button that starts the pick of a block to add as a stop",
    text: "Add from block…",
  },
  "field.strategy.destinations.add.block": {
    where:
      "Inspector: under a random strategy's destinations, the button that starts the pick of a block to add as a destination",
    text: "Add from block…",
  },
  "field.strategy.stops.add.block.hint": {
    where:
      "Inspector: tooltip of the button under a schedule's stops or a random strategy's destinations that starts the pick of a block",
    text: "Will create new destination if none exists",
  },
  "field.strategy.stops.add.prompt": {
    where:
      "Inspector and status bar: prompt while a schedule or a random strategy waits for the pick of a block to add as a destination",
    text: "Click block...",
  },
  "field.strategy.stops.add.none": {
    where:
      "Inspector: tooltip of the disabled button that adds a destination to a schedule or a random strategy, while the layout has no destinations",
    text: "No destinations available",
  },
  "field.strategy.destinations": {
    where: "Inspector: label of a random strategy's destinations",
    text: "Destinations",
  },
  "field.strategy.destinations.add": {
    where: "Inspector: in the dropdown that adds a destination to a random strategy, before an ellipsis",
    text: "Add destination",
  },
  "field.strategy.destinations.add.all": {
    where:
      "Inspector: tooltip of the disabled button that adds a destination to a random strategy, while it already has every destination",
    text: "No destinations available",
  },

  // Hubs, what is bound to them, and real runs.

  "action.run.virtual_only": {
    where: "Toolbar, beside the mode switch: label of the checkbox that makes every run a virtual one, which drives no hub; checked while it is set, during a virtual run, and on a host that cannot reach hubs",
    placeholder: true,
    text: "Virtual only",
  },
  "reason.connecting": {
    where: "Tooltip of an action or a field button that changes the layout, and under a field, in connecting mode",
    placeholder: true,
    text: "Disabled while connecting",
  },
  "reason.no_transport": {
    where: "Tooltip of the virtual only checkbox and of a hub's Connect, Disconnect and Discover hubs on a host that cannot reach hubs, such as the browser alone",
    placeholder: true,
    text: "This host cannot reach hubs",
  },
  "action.hub.connect": {
    where: "Inspector action on a hub that is disconnected",
    placeholder: true,
    text: "Connect",
  },
  "action.hub.disconnect": {
    where: "Inspector action on a hub that is connected or on its way there",
    placeholder: true,
    text: "Disconnect",
  },
  "action.hub.add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the hubs",
    placeholder: true,
    text: "Create hub",
  },
  "action.pulse_motor.add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the pulse motors",
    placeholder: true,
    text: "Create pulse motor",
  },
  "kind.hub": {
    where: "What a hub without a name is called, before its id",
    placeholder: true,
    text: "hub",
  },
  "kind.hubs": {
    where: "Inventory: heading over the hubs; inspector: label over the hubs related to a train or a pulse motor",
    placeholder: true,
    text: "hubs",
  },
  "kind.pulse_motor": {
    where: "What a pulse motor without a name is called, before its id",
    placeholder: true,
    text: "pulse motor",
  },
  "kind.pulse_motors": {
    where: "Inventory: heading over the pulse motors; inspector: label over the pulse motors related to a hub or a switch",
    placeholder: true,
    text: "pulse motors",
  },
  "hub.status.connection": {
    where: "Inspector: a hub's status, label of the slot for how far it is toward being ready",
    placeholder: true,
    text: "Connection",
  },
  "hub.status.failure": {
    where: "Inspector: a hub's status, label of the slot for why it became disconnected unasked",
    placeholder: true,
    text: "Failure",
  },
  "hub.state.disconnected": {
    where: "Inspector: a hub's status, connection slot",
    placeholder: true,
    text: "Disconnected",
  },
  "hub.state.connecting": {
    where: "Inspector: a hub's status, connection slot",
    placeholder: true,
    text: "Connecting",
  },
  "hub.state.downloading": {
    where: "Inspector: a hub's status, connection slot while the hub program is sent to it",
    placeholder: true,
    text: "Downloading program",
  },
  "hub.state.starting": {
    where: "Inspector: a hub's status, connection slot while the hub program starts",
    placeholder: true,
    text: "Starting program",
  },
  "hub.state.configuring": {
    where: "Inspector: a hub's status, connection slot while the hub takes its configuration",
    placeholder: true,
    text: "Configuring",
  },
  "hub.state.ready": {
    where: "Inspector: a hub's status, connection slot",
    placeholder: true,
    text: "Ready",
  },
  "hub.mark.connecting": {
    where: "Mark on a hub",
    placeholder: true,
    text: "connecting",
  },
  "hub.mark.downloading": {
    where: "Mark on a hub while the hub program is sent to it",
    placeholder: true,
    text: "downloading",
  },
  "hub.mark.starting": {
    where: "Mark on a hub while the hub program starts",
    placeholder: true,
    text: "starting",
  },
  "hub.mark.configuring": {
    where: "Mark on a hub while it takes its configuration",
    placeholder: true,
    text: "configuring",
  },
  "hub.mark.ready": {
    where: "Mark on a hub",
    placeholder: true,
    text: "ready",
  },
  "hub.mark.failed": {
    where: "Mark on a hub that became disconnected unasked",
    placeholder: true,
    text: "failed",
  },
  "hub.failure.firmware_too_old": {
    where: "Inspector: a hub's status, failure slot",
    placeholder: true,
    text: "Firmware too old",
  },
  "hub.failure.hub_unfit": {
    where: "Inspector: a hub's status, failure slot: the hub cannot take the program or what is written to it",
    placeholder: true,
    text: "Hub type not supported",
  },
  "hub.failure.download_rejected": {
    where: "Inspector: a hub's status, failure slot",
    placeholder: true,
    text: "Hub rejected the program",
  },
  "hub.failure.program_failed": {
    where: "Inspector: a hub's status, failure slot: the program was started and did not report as expected",
    placeholder: true,
    text: "Program did not start",
  },
  "hub.failure.configuration_not_taken": {
    where: "Inspector: a hub's status, failure slot",
    placeholder: true,
    text: "Hub did not take its configuration",
  },
  "hub.failure.status_overdue": {
    where: "Inspector: a hub's status, failure slot: nothing was heard of the hub for too long",
    placeholder: true,
    text: "Hub went silent",
  },
  "hub.failure.program_ended": {
    where: "Inspector: a hub's status, failure slot",
    placeholder: true,
    text: "Program ended",
  },
  "hub.failure.unresponsive": {
    where: "Inspector: a hub's status, failure slot: the hub left a write unanswered",
    placeholder: true,
    text: "Hub did not respond",
  },
  "hub.failure.connection_lost": {
    where: "Inspector: a hub's status, failure slot: the connection ended or could not be made",
    placeholder: true,
    text: "Connection lost",
  },
  "field.binding.hub": {
    where: "Inspector: label of the hub a pulse motor or one of a train's motors is plugged into",
    placeholder: true,
    text: "Hub",
  },
  "field.binding.port": {
    where: "Inspector: label of the port of its hub a pulse motor or one of a train's motors is plugged into",
    placeholder: true,
    text: "Port",
  },
  "field.binding.none": {
    where: "Inspector: a part's hub while it is plugged into none, and that option of the hub's dropdown",
    placeholder: true,
    text: "Not bound",
  },
  "field.train.sensor.hub": {
    where: "Inspector: label of the hub a train's sensor is plugged into",
    placeholder: true,
    text: "Sensor hub",
  },
  "field.train.sensor.port": {
    where: "Inspector: label of the port a train's sensor is plugged into",
    placeholder: true,
    text: "Sensor port",
  },
  "field.train.motors": {
    where: "Inspector: label of a train's motors, each a titled group with its hub, its port and whether it is inverted",
    placeholder: true,
    text: "Motors",
  },
  "field.train.motors.add": {
    where: "Inspector: button under a train's motors that adds a motor, plugged in nowhere yet",
    placeholder: true,
    text: "Add motor",
  },
  "field.train.motor.title": {
    where: "Inspector: title of one motor in a train's motors, with its number counted from one",
    placeholder: true,
    text: (number: string) => `Motor ${number}`,
  },
  "field.train.speeds": {
    where: "Inspector: label of the group that holds a train's speed configuration",
    placeholder: true,
    text: "Speeds",
  },
  "field.train.speed.slow": {
    where: "Inspector: in the group of a train's speeds, label of the duty of its motors at slow speed, in percent",
    placeholder: true,
    text: "Slow (%)",
  },
  "field.train.speed.cruise": {
    where: "Inspector: in the group of a train's speeds, label of the duty of its motors at cruise speed, in percent",
    placeholder: true,
    text: "Cruise (%)",
  },
  "field.train.speed.fast": {
    where: "Inspector: in the group of a train's speeds, label of the duty of its motors at fast speed, in percent",
    placeholder: true,
    text: "Fast (%)",
  },
  "field.train.acceleration": {
    where: "Inspector: in the group of a train's speeds, label of how fast the duty of its motors rises, in percent per second, zero for at once",
    placeholder: true,
    text: "Acceleration (%/s)",
  },
  "field.train.deceleration": {
    where: "Inspector: in the group of a train's speeds, label of how fast the duty of its motors falls, in percent per second, zero for at once",
    placeholder: true,
    text: "Deceleration (%/s)",
  },
  "field.motor.inverted": {
    where: "Inspector: label of whether a pulse motor or one of a train's motors is inverted",
    placeholder: true,
    text: "Inverted",
  },
  "field.pulse_motor.length": {
    where: "Inspector: label of how long a pulse motor is powered, in seconds",
    placeholder: true,
    text: "Pulse length (s)",
  },
  "field.pulse_motor.strength": {
    where: "Inspector: label of the duty of a pulse motor's pulse, in percent",
    placeholder: true,
    text: "Pulse strength (%)",
  },
  "field.switch.pulse_motors": {
    where: "Inspector: label of the pulse motors that move a switch",
    placeholder: true,
    text: "Pulse motors",
  },
  "field.switch.pulse_motors.other": {
    where: "Inspector: accessible name of the dropdown on a switch's pulse motor that lists another pulse motor in its place",
    placeholder: true,
    text: "Pulse motor",
  },
  "action.switch.pulse_motors.create": {
    where: "Inspector action on a switch that lists fewer pulse motors than its branches need: creates the missing ones and maps every branch",
    placeholder: true,
    text: "Create pulse motors",
  },
  "action.switch.pulse_motor.add": {
    where: "Inspector action on a switch: creates one pulse motor and lists it on the switch, beside those it has",
    placeholder: true,
    text: "Add pulse motor",
  },
  "pulse_motor.name_for_switch": {
    where: "The name a pulse motor created for a switch is given: the switch's id, then a letter for the motor's number among those of the switch, a for the first",
    placeholder: true,
    text: (switchId: string, n: number) => `${switchId} ${String.fromCharCode(96 + n)}`,
  },
  "pulse.state.none": {
    where: "Inspector: on a switch, the state of a pulse motor for a branch that has no mapping",
    placeholder: true,
    text: "Not set",
  },
  "pulse.state.a": {
    where: "Inspector: on a switch, one of the two states of a pulse motor",
    placeholder: true,
    text: "A",
  },
  "pulse.state.b": {
    where: "Inspector: on a switch, the other of the two states of a pulse motor",
    placeholder: true,
    text: "B",
  },
  "hub.new_name": {
    where: "The name a new hub is given, with the first number no hub's name has yet; the user sets it to the hub's Bluetooth name",
    placeholder: true,
    text: (n: number) => `Hub ${n}`,
  },
  "pulse_motor.new_name": {
    where: "The name a new pulse motor is given, with the first number no pulse motor's name has yet",
    placeholder: true,
    text: (n: number) => `Pulse motor ${n}`,
  },
  "field.switch.branch": {
    where: "Inspector: label over the state each pulse motor of a switch is in for one branch, with where the branch leads",
    placeholder: true,
    text: (turn: string) => `Branch ${turn.toLowerCase()}`,
  },
  "action.hubs.discover": {
    where: "Inspector action on a hub: hears which hubs advertise, for about ten seconds, during which its button shows as waiting",
    placeholder: true,
    text: "Discover hubs",
  },
  "field.hub.discovered": {
    where: "Inspector: label of the dropdown that sets a hub's name to one of the hubs discovery has heard",
    placeholder: true,
    text: "Discovered hub",
  },
} satisfies Record<string, Entry>;
