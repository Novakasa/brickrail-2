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
  // Modes, tools and the toolbar.

  "action.mode.edit": {
    where: "Toolbar: the button that enters edit mode",
    text: "Edit",
  },
  "action.mode.control": {
    where: "Toolbar: the button that enters control mode",
    text: "Control",
  },
  "tool.select": {
    where: "Toolbar: the select tool",
    text: "Select",
  },
  "tool.pan": {
    where: "Toolbar: the pan tool",
    text: "Pan",
  },
  "tool.draw": {
    where: "Toolbar: the draw tool",
    text: "Draw",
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
    placeholder: true,
    text: "Start strategies",
  },
  "action.strategies.pause": {
    where: "Toolbar, in control mode: pauses the strategy of every train",
    placeholder: true,
    text: "Pause strategies",
  },
  "action.layout.save": {
    where: "Toolbar",
    text: "Save",
  },
  "action.layout.revert": {
    where: "Toolbar",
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
      "Tooltip of an edit-mode control in control mode, the error of a store call, and inside a rejection",
    text: "Disabled in control mode",
  },
  "reason.control_only": {
    where: "Tooltip of a control-mode toolbar button in edit mode",
    text: "Disabled in control mode",
  },
  "reason.rejected": {
    where:
      "Tooltip of a disabled action or field button, under a field, and beside the toolbar: a rejection, shown as its JSON",
    text: (rejection: string) => `Rejected action: ${rejection}`,
  },
  "field.invalid": {
    where: "Under a field whose typed value is not one it takes",
    text: "Invalid value",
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

  // The inspector and what every panel shares.

  "request.cancel": {
    where: "Inspector: button under the prompt of a pick or place request",
    text: "Cancel",
  },
  "inspector.related": {
    where: "Inspector: heading over the related subjects",
    text: "Related",
  },
  "inspector.covers": {
    where: "Inspector: under the heading of a selection of tracks, what else it covers",
    text: (counts: string[]) => `attached ${counts.join(", ")}`,
  },
  count: {
    where:
      "Inspector: the heading of a selection of tracks, what it covers, and the link to many related tracks",
    text: (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`),
  },
  "notice.displaced": {
    where: "Notice box in control mode",
    text: (train: string, block: string) =>
      `${train} was displaced to ${block}: Original block occupied.`,
  },
  "notice.dismiss": {
    where: "Notice box: button on each notice",
    text: "Dismiss",
  },

  // Fields.

  "field.name": {
    where: "Inspector: label of the name of a block, train, destination or strategy",
    text: "Name",
  },
  "field.reference.choose": {
    where: "Inspector: a reference field's dropdown while the field names nothing",
    text: "Choose…",
  },
  "field.reference.change": {
    where: "Inspector: a reference field's dropdown while the field names something",
    text: "Change…",
  },
  "field.reference.pick": {
    where: "Inspector: a reference field's button that starts a pick on the canvas",
    text: "Select…",
  },
  "field.reference.clear": {
    where: "Inspector: a reference field's button that sets it to nothing, and its tooltip",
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
    where: "Counts in the inspector",
    text: "track",
  },
  "kind.tracks": {
    where: "Counts in the inspector, and inventory: heading over the tracks",
    text: "tracks",
  },
  "title.track": {
    where: "What a track is called, in the inspector's heading and in links",
    text: (id: string) => `${id}`,
  },
  "action.move": {
    where: "Inspector action on tracks, blocks and trains, beside Delete",
    text: "Move",
  },
  "action.delete": {
    where: "Inspector action on a selected subject, beside Move",
    placeholder: true,
    text: "Delete",
  },
  "action.track.delete": {
    where: "Inspector action on a selection of tracks",
    text: (n: number) => (n === 1 ? "Delete track" : `Delete ${n} tracks`),
  },
  "action.track.move.prompt": {
    where: "Inspector: prompt while Move waits for a place on the canvas",
    text: "Click to place",
  },

  // Blocks.

  "kind.block": {
    where: "Counts in the inspector",
    text: "block",
  },
  "kind.blocks": {
    where: "Counts in the inspector, and inventory: heading over the blocks",
    text: "blocks",
  },
  "title.block": {
    where: "What a block is called, by its name or else its id",
    text: (name: string) => `Block ${name}`,
  },
  "action.block.remove": {
    where: "Inspector action on a selection of tracks that covers blocks",
    text: (n: number) => (n === 1 ? "Remove block" : `Remove ${n} blocks`),
  },
  "action.block.add": {
    where: "Inspector action on tracks that can form a block",
    text: "Create block",
  },

  // Markers.

  "kind.marker": {
    where: "Counts in the inspector",
    text: "marker",
  },
  "kind.markers": {
    where: "Counts in the inspector, and inventory: heading over the markers",
    text: "markers",
  },
  "title.marker": {
    where: "What a marker is called, by the track it is on",
    text: (track: string) => `Marker on ${track}`,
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
    where: "Not shown yet",
    text: "portal",
  },
  "kind.portals": {
    where: "Inventory: heading over the portals",
    text: "portals",
  },
  "title.portal": {
    where: "What a portal is called, by the tracks it joins",
    text: (from: string, to: string) => `Portal ${from} to ${to}`,
  },
  "action.portal.add": {
    where: "Inspector action on an open end",
    text: "Create portal",
  },
  "action.portal.add.prompt": {
    where: "Inspector: prompt while Add portal waits for a pick",
    text: "Click to connect",
  },
  "kind.switch": {
    where: "Counts in the inspector",
    text: "switch",
  },
  "kind.switches": {
    where: "Counts in the inspector, and inventory: heading over the switches",
    text: "switches",
  },
  "title.switch": {
    where: "What a switch is called",
    text: (id: string) => `Switch ${id}`,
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
    where: "Not shown yet",
    text: "dead end",
  },
  "kind.open_ends": {
    where: "Not shown yet",
    text: "dead ends",
  },
  "title.open_end": {
    where: "What an open end is called, by its track",
    text: (track: string) => `Dead end of ${track}`,
  },

  // Trains.

  "kind.train": {
    where: "Not shown yet",
    text: "train",
  },
  "kind.trains": {
    where: "Inventory: heading over the trains",
    text: "trains",
  },
  "title.train": {
    where: "What a train is called where its definition is not to be had",
    text: (id: number) => `Train ${id}`,
  },
  "train.new_name": {
    where: "The name a new train is given, with its number among the trains",
    text: (n: number) => `Train ${n}`,
  },
  "train.mark.not_placed": {
    where: "Mark on a train that has no home",
    text: "inactive",
  },
  "action.train.add": {
    where: "Inventory: button under the trains",
    text: "Create train",
  },
  "action.train.place": {
    where: "Inspector action on a block that is no train's home",
    text: "Place train",
  },
  "action.train.home.prompt": {
    where: "Inspector: prompt while a train's home waits for a pick, from its field or its home ring",
    text: (_train: string) => `Click to set home`,
  },
  "action.train.relocate.prompt": {
    where: "Inspector: prompt while Move waits for a pick of where a train stands",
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
    where: "Inspector: prompt while Send to block or marker waits for a pick",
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
    where: "Inspector: a train's strategy while it has none of its own",
    text: "Uses default",
  },
  "field.train.home": {
    where: "Inspector: label of a train's home",
    text: "Home block",
  },
  "field.train.home.none": {
    where: "Inspector: a train's home while it has none",
    text: "Inactive",
  },
  "train.driving_to": {
    where: "Inspector: under a train's heading, in control mode",
    text: (to: string) => `Travelling to ${to}`,
  },
  "train.driving_last_leg": {
    where: "Inspector: under a train's heading, while it drives with no destination",
    text: "Final leg",
  },
  "train.standing": {
    where: "Inspector: under a train's heading, in control mode",
    text: (block: string) => `Stationed at ${block}`,
  },
  "train.standing_waiting": {
    where: "Inspector: under a train's heading, while it has a destination and stands",
    text: (block: string, to: string) =>
      `Stationed at ${block}, queued to ${to}`,
  },
  "train.standing_dwelling": {
    where: "Inspector: under a train's heading, while it dwells",
    text: (block: string) => `Waiting at ${block}`,
  },
  "train.either": {
    where: "Inside a train's status: the blocks of its destination",
    text: (blocks: string[]) => blocks.join(" or "),
  },

  // Destinations.

  "kind.destination": {
    where: "Not shown yet",
    text: "destination",
  },
  "kind.destinations": {
    where: "Inventory: heading over the destinations",
    text: "destinations",
  },
  "title.destination": {
    where: "What a destination without a name is called",
    text: (id: number) => `Destination ${id}`,
  },
  "action.destination.add": {
    where: "Inventory: button under the destinations",
    text: "Create destination",
  },
  "action.destination.add.prompt": {
    where: "Inspector: prompt while New destination waits for a pick",
    text: "Click to add block",
  },
  "field.destination.blocks": {
    where: "Inspector: label of a destination's blocks",
    text: "Blocks",
  },
  "field.destination.blocks.add": {
    where: "Inspector: beside the control that adds a block to a destination",
    text: "Add block",
  },
  "field.destination.blocks.add.prompt": {
    where: "Inspector: prompt while a destination waits for a pick of another block",
    text: "Click to add block",
  },
  "way.any": {
    where: "Inspector: how a destination's block is reached",
    text: "Any direction",
  },
  "compass.n": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "North",
  },
  "compass.ne": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "Northeast",
  },
  "compass.e": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "East",
  },
  "compass.se": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "Southeast",
  },
  "compass.s": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "South",
  },
  "compass.sw": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "Southwest",
  },
  "compass.w": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "West",
  },
  "compass.nw": {
    where: "Inspector: the heading a destination's block is reached with",
    placeholder: true,
    text: "Northwest",
  },

  // Strategies.

  "kind.strategy": {
    where: "Not shown yet",
    text: "strategy",
  },
  "kind.strategies": {
    where: "Inventory: heading over the strategies",
    text: "strategies",
  },
  "title.strategy": {
    where: "What a strategy without a name is called",
    text: (id: number) => `Strategy ${id}`,
  },
  "strategy.mark.default": {
    where: "Mark on the default strategy",
    text: "default",
  },
  "action.strategy.add": {
    where: "Inventory: button under the strategies",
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
    where: "Inspector: beside the control that adds a destination to a schedule",
    text: "Add stop",
  },
  "field.strategy.destinations": {
    where: "Inspector: label of a random strategy's destinations",
    text: "Destinations",
  },
  "field.strategy.destinations.add": {
    where: "Inspector: beside the control that adds a destination to a random strategy",
    text: "Add destination",
  },
} satisfies Record<string, Entry>;
