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
    placeholder: true,
    text: "Edit",
  },
  "action.mode.control": {
    where: "Toolbar: the button that enters control mode",
    placeholder: true,
    text: "Control",
  },
  "tool.select": {
    where: "Toolbar: the select tool",
    placeholder: true,
    text: "Select",
  },
  "tool.pan": {
    where: "Toolbar: the pan tool",
    placeholder: true,
    text: "Pan",
  },
  "tool.draw": {
    where: "Toolbar: the draw tool",
    placeholder: true,
    text: "Draw",
  },
  "action.undo": {
    where: "Toolbar",
    placeholder: true,
    text: "Undo",
  },
  "action.undo.nothing": {
    where: "Tooltip of Undo while it is disabled",
    placeholder: true,
    text: "Nothing to undo",
  },
  "action.redo": {
    where: "Toolbar",
    placeholder: true,
    text: "Redo",
  },
  "action.redo.nothing": {
    where: "Tooltip of Redo while it is disabled",
    placeholder: true,
    text: "Nothing to redo",
  },
  "action.layout.save": {
    where: "Toolbar",
    placeholder: true,
    text: "Save",
  },
  "action.layout.revert": {
    where: "Toolbar",
    placeholder: true,
    text: "Revert",
  },
  "action.layout.revert.nothing": {
    where: "Tooltip of Revert while it is disabled",
    placeholder: true,
    text: "No unsaved changes",
  },
  "action.layout.revert.confirm": {
    where: "Browser dialog that asks before Revert goes ahead",
    placeholder: true,
    text: "Discard every change since the layout was last saved?",
  },

  // Why something cannot be had.

  "reason.control_runs": {
    where:
      "Tooltip of an edit-mode control in control mode, the error of a store call, and inside a rejection",
    placeholder: true,
    text: "Not while control runs",
  },
  "reason.control_only": {
    where: "Tooltip of a control-mode toolbar button in edit mode",
    placeholder: true,
    text: "Only while control runs",
  },
  "reason.rejected": {
    where:
      "Tooltip of a disabled action or field button, under a field, and beside the toolbar: a rejection, shown as its JSON",
    placeholder: true,
    text: (rejection: string) => `Rejected: ${rejection}`,
  },
  "field.invalid": {
    where: "Under a field whose typed value is not one it takes",
    placeholder: true,
    text: "Not a value it can take",
  },

  // The layout menu and the layouts of the store.

  "layouts.title": {
    where: "Tooltip of the toolbar button that opens the layout menu",
    placeholder: true,
    text: "Layouts",
  },
  "layouts.rename": {
    where: "Layout menu: button on each layout",
    placeholder: true,
    text: "Rename",
  },
  "layouts.rename.ask": {
    where: "Browser dialog that asks for the new name of a layout",
    placeholder: true,
    text: "New name",
  },
  "layouts.export": {
    where: "Layout menu: button on each layout",
    placeholder: true,
    text: "Export",
  },
  "layouts.delete": {
    where: "Layout menu: button on each layout",
    placeholder: true,
    text: "Delete",
  },
  "layouts.delete.confirm": {
    where: "Browser dialog that asks before a layout is deleted",
    placeholder: true,
    text: (name: string) => `Delete the layout "${name}" for good?`,
  },
  "layouts.new": {
    where: "Layout menu: button below the list",
    placeholder: true,
    text: "New",
  },
  "layouts.new.ask": {
    where: "Browser dialog that asks for the name of a new layout",
    placeholder: true,
    text: "Name of the new layout",
  },
  "layouts.import": {
    where: "Layout menu: button below the list",
    placeholder: true,
    text: "Import…",
  },
  "layouts.name.untitled": {
    where: "Name of the layout made when the store has none",
    placeholder: true,
    text: "Untitled",
  },
  "layouts.name.imported": {
    where: "Name of a layout imported from a file whose name gives none",
    placeholder: true,
    text: "Imported",
  },
  "layouts.error.missing": {
    where: "Layout menu: error of a store call",
    placeholder: true,
    text: (name: string) => `There is no layout "${name}"`,
  },
  "layouts.error.taken": {
    where: "Layout menu: error of New and Rename",
    placeholder: true,
    text: (name: string) => `There is a layout "${name}" already`,
  },
  "layouts.error.unnamed": {
    where: "Layout menu: error of New and Rename",
    placeholder: true,
    text: "A layout needs a name",
  },
  "layouts.error.long_name": {
    where: "Layout menu: error of New and Rename",
    placeholder: true,
    text: "That name is too long",
  },
  "layouts.error.not_imported": {
    where: "Layout menu: error of Import, with the decoder's own message",
    placeholder: true,
    text: (error: string) => `The file was not imported: ${error}`,
  },
  "layouts.error.not_opened": {
    where: "Layout menu: error of opening a layout, with the decoder's own message",
    placeholder: true,
    text: (name: string, error: string) => `"${name}" was not opened: ${error}`,
  },

  // The inspector and what every panel shares.

  "request.cancel": {
    where: "Inspector: button under the prompt of a pick or place request",
    placeholder: true,
    text: "Cancel",
  },
  "inspector.related": {
    where: "Inspector: heading over the related subjects",
    placeholder: true,
    text: "Related",
  },
  "inspector.covers": {
    where: "Inspector: under the heading of a selection of tracks, what else it covers",
    placeholder: true,
    text: (counts: string[]) => `with ${counts.join(", ")}`,
  },
  count: {
    where:
      "Inspector: the heading of a selection of tracks, what it covers, and the link to many related tracks",
    placeholder: true,
    text: (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`),
  },
  "notice.displaced": {
    where: "Notice box in control mode",
    placeholder: true,
    text: (train: string, block: string) =>
      `${train} was put in ${block}: its own block was taken. Check where it stands.`,
  },
  "notice.dismiss": {
    where: "Notice box: button on each notice",
    placeholder: true,
    text: "Dismiss",
  },

  // Fields.

  "field.name": {
    where: "Inspector: label of the name of a block, train, destination or strategy",
    placeholder: true,
    text: "Name",
  },
  "field.reference.choose": {
    where: "Inspector: a reference field's dropdown while the field names nothing",
    placeholder: true,
    text: "Choose…",
  },
  "field.reference.change": {
    where: "Inspector: a reference field's dropdown while the field names something",
    placeholder: true,
    text: "Change…",
  },
  "field.reference.pick": {
    where: "Inspector: a reference field's button that starts a pick on the canvas",
    placeholder: true,
    text: "Pick on the layout",
  },
  "field.reference.clear": {
    where: "Inspector: a reference field's button that sets it to nothing, and its tooltip",
    placeholder: true,
    text: "Clear",
  },
  "row.up": {
    where: "Inspector: tooltip of a list row's ↑ button",
    placeholder: true,
    text: "Earlier",
  },
  "row.up.symbol": {
    where: "Inspector: button on a list row",
    placeholder: true,
    text: "↑",
  },
  "row.down": {
    where: "Inspector: tooltip of a list row's ↓ button",
    placeholder: true,
    text: "Later",
  },
  "row.down.symbol": {
    where: "Inspector: button on a list row",
    placeholder: true,
    text: "↓",
  },
  "row.remove": {
    where: "Inspector: tooltip of a list row's ✕ button",
    placeholder: true,
    text: "Take out",
  },
  "row.remove.symbol": {
    where: "Inspector: button on a list row",
    placeholder: true,
    text: "✕",
  },

  // Tracks.

  "kind.track": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "track",
  },
  "kind.tracks": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "tracks",
  },
  "title.track": {
    where: "What a track is called, in the inspector's heading and in links",
    placeholder: true,
    text: (id: string) => `Track ${id}`,
  },
  "action.track.move": {
    where: "Inspector action on tracks and blocks",
    placeholder: true,
    text: "Move",
  },
  "action.track.move.prompt": {
    where: "Inspector: prompt while Move waits for a place on the canvas",
    placeholder: true,
    text: "Move the pointer to where it goes, and press",
  },
  "action.track.delete": {
    where: "Inspector action on tracks",
    placeholder: true,
    text: (n: number) => (n === 1 ? "Delete track" : `Delete ${n} tracks`),
  },

  // Blocks.

  "kind.block": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "block",
  },
  "kind.blocks": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "blocks",
  },
  "title.block": {
    where: "What a block is called, by its name or else its id",
    placeholder: true,
    text: (name: string) => `Block ${name}`,
  },
  "action.block.add": {
    where: "Inspector action on tracks that can form a block",
    placeholder: true,
    text: "Add block",
  },
  "action.block.remove": {
    where: "Inspector action on blocks",
    placeholder: true,
    text: (n: number) => (n === 1 ? "Remove block" : `Remove ${n} blocks`),
  },

  // Markers.

  "kind.marker": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "marker",
  },
  "kind.markers": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "markers",
  },
  "title.marker": {
    where: "What a marker is called, by the track it is on",
    placeholder: true,
    text: (track: string) => `Marker on ${track}`,
  },
  "action.marker.add": {
    where: "Inspector action on a track without a marker",
    placeholder: true,
    text: "Add marker",
  },
  "action.marker.remove": {
    where: "Inspector action on markers",
    placeholder: true,
    text: (n: number) => (n === 1 ? "Remove marker" : `Remove ${n} markers`),
  },
  "field.colour": {
    where: "Inspector: label of a marker's colour",
    placeholder: true,
    text: "Colour",
  },
  "colour.any": {
    where: "Inspector: a marker's colour, for the marker that matches every colour",
    placeholder: true,
    text: "Any colour",
  },
  "colour.red": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "Red",
  },
  "colour.yellow": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "Yellow",
  },
  "colour.green": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "Green",
  },
  "colour.blue": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "Blue",
  },
  "colour.cyan": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "Cyan",
  },
  "colour.white": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "White",
  },
  "colour.black": {
    where: "Inspector: a marker's colour",
    placeholder: true,
    text: "Black",
  },

  // Portals, switches and open ends.

  "kind.portal": {
    where: "Not shown yet",
    placeholder: true,
    text: "portal",
  },
  "kind.portals": {
    where: "Not shown yet",
    placeholder: true,
    text: "portals",
  },
  "title.portal": {
    where: "What a portal is called, by the tracks it joins",
    placeholder: true,
    text: (from: string, to: string) => `Portal ${from} to ${to}`,
  },
  "action.portal.add": {
    where: "Inspector action on an open end",
    placeholder: true,
    text: "Add portal",
  },
  "action.portal.add.prompt": {
    where: "Inspector: prompt while Add portal waits for a pick",
    placeholder: true,
    text: "Choose the open end the portal leads to",
  },
  "action.portal.remove": {
    where: "Inspector action on a portal",
    placeholder: true,
    text: "Remove portal",
  },
  "kind.switch": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "switch",
  },
  "kind.switches": {
    where: "Counts in the inspector",
    placeholder: true,
    text: "switches",
  },
  "title.switch": {
    where: "What a switch is called",
    placeholder: true,
    text: (id: string) => `Switch ${id}`,
  },
  "action.switch.throw": {
    where: "Inspector action on a switch, in control mode",
    placeholder: true,
    text: "Throw switch",
  },
  "action.switch.throw.held": {
    where: "Tooltip of Throw switch while it is disabled",
    placeholder: true,
    text: "A train holds the switch",
  },
  "kind.open_end": {
    where: "Not shown yet",
    placeholder: true,
    text: "open end",
  },
  "kind.open_ends": {
    where: "Not shown yet",
    placeholder: true,
    text: "open ends",
  },
  "title.open_end": {
    where: "What an open end is called, by its track",
    placeholder: true,
    text: (track: string) => `Open end of ${track}`,
  },

  // Trains.

  "kind.train": {
    where: "Not shown yet",
    placeholder: true,
    text: "train",
  },
  "kind.trains": {
    where: "Inventory: heading over the trains",
    placeholder: true,
    text: "trains",
  },
  "title.train": {
    where: "What a train is called where its definition is not to be had",
    placeholder: true,
    text: (id: number) => `Train ${id}`,
  },
  "train.new_name": {
    where: "The name a new train is given, with its number among the trains",
    placeholder: true,
    text: (n: number) => `Train ${n}`,
  },
  "train.mark.not_placed": {
    where: "Mark on a train that has no home",
    placeholder: true,
    text: "not placed",
  },
  "action.train.add": {
    where: "Inventory: button under the trains",
    placeholder: true,
    text: "New train",
  },
  "action.train.remove": {
    where: "Inspector action on a train",
    placeholder: true,
    text: "Remove train",
  },
  "action.train.place": {
    where: "Inspector action on a block that is no train's home",
    placeholder: true,
    text: "Place train",
  },
  "action.train.home": {
    where: "Inspector action on a train, in edit mode",
    placeholder: true,
    text: "Move home",
  },
  "action.train.home.prompt": {
    where: "Inspector: prompt while a train's home waits for a pick",
    placeholder: true,
    text: (train: string) => `Choose the marker ${train}'s sensor stops on at home`,
  },
  "action.train.relocate": {
    where: "Inspector action on a train, in both modes",
    placeholder: true,
    text: "Put on another block",
  },
  "action.train.relocate.prompt": {
    where: "Inspector: prompt while Put on another block waits for a pick",
    placeholder: true,
    text: (train: string) => `Choose the marker ${train}'s sensor is on`,
  },
  "action.train.relocate.driving": {
    where: "Tooltip of Put on another block while it is disabled, in control mode",
    placeholder: true,
    text: "The train is driving",
  },
  "action.train.send": {
    where: "Inspector action on a train, in control mode",
    placeholder: true,
    text: "Send to block or marker",
  },
  "action.train.send.prompt": {
    where: "Inspector: prompt while Send to block or marker waits for a pick",
    placeholder: true,
    text: (train: string) =>
      `Choose the block ${train} drives to, or the marker its sensor stops on`,
  },
  "action.train.halt": {
    where: "Inspector action on a train with a destination, in control mode",
    placeholder: true,
    text: "Clear destination",
  },
  "action.train.strategy.start": {
    where: "Inspector action on a train whose strategy is paused, in control mode",
    placeholder: true,
    text: "Start strategy",
  },
  "action.train.strategy.pause": {
    where: "Inspector action on a train whose strategy runs, in control mode",
    placeholder: true,
    text: "Pause strategy",
  },
  "field.train.strategy": {
    where: "Inspector: label of a train's strategy",
    placeholder: true,
    text: "Strategy",
  },
  "field.train.strategy.none": {
    where: "Inspector: a train's strategy while it has none of its own",
    placeholder: true,
    text: "The default strategy",
  },
  "field.train.home": {
    where: "Inspector: label of a train's home",
    placeholder: true,
    text: "Home",
  },
  "field.train.home.none": {
    where: "Inspector: a train's home while it has none",
    placeholder: true,
    text: "Not on the layout",
  },
  "train.driving_to": {
    where: "Inspector: under a train's heading, in control mode",
    placeholder: true,
    text: (to: string) => `Driving to ${to}`,
  },
  "train.driving_last_leg": {
    where: "Inspector: under a train's heading, while it drives with no destination",
    placeholder: true,
    text: "Driving its last leg",
  },
  "train.standing": {
    where: "Inspector: under a train's heading, in control mode",
    placeholder: true,
    text: (block: string) => `Standing in ${block}`,
  },
  "train.standing_waiting": {
    where: "Inspector: under a train's heading, while it has a destination and stands",
    placeholder: true,
    text: (block: string, to: string) =>
      `Standing in ${block}, waiting for the way to ${to}`,
  },
  "train.standing_dwelling": {
    where: "Inspector: under a train's heading, while it dwells",
    placeholder: true,
    text: (block: string) => `Standing in ${block}, dwelling`,
  },
  "train.either": {
    where: "Inside a train's status: the blocks of its destination",
    placeholder: true,
    text: (blocks: string[]) => blocks.join(" or "),
  },

  // Destinations.

  "kind.destination": {
    where: "Not shown yet",
    placeholder: true,
    text: "destination",
  },
  "kind.destinations": {
    where: "Inventory: heading over the destinations",
    placeholder: true,
    text: "destinations",
  },
  "title.destination": {
    where: "What a destination without a name is called",
    placeholder: true,
    text: (id: number) => `Destination ${id}`,
  },
  "action.destination.add": {
    where: "Inventory: button under the destinations",
    placeholder: true,
    text: "New destination",
  },
  "action.destination.add.prompt": {
    where: "Inspector: prompt while New destination waits for a pick",
    placeholder: true,
    text: "Choose the destination's block, or the marker a train's sensor stops on there",
  },
  "action.destination.remove": {
    where: "Inspector action on a destination",
    placeholder: true,
    text: "Remove destination",
  },
  "field.destination.blocks": {
    where: "Inspector: label of a destination's blocks",
    placeholder: true,
    text: "Blocks",
  },
  "field.destination.blocks.add": {
    where: "Inspector: beside the control that adds a block to a destination",
    placeholder: true,
    text: "Add a block",
  },
  "field.destination.blocks.add.prompt": {
    where: "Inspector: prompt while a destination waits for a pick of another block",
    placeholder: true,
    text: "Choose a block, or the marker a train's sensor stops on there",
  },
  "way.any": {
    where: "Inspector: how a destination's block is reached",
    placeholder: true,
    text: "Any way round",
  },
  "way.marker_a": {
    where: "Inspector: how a destination's block is reached",
    placeholder: true,
    text: "Sensor at marker A",
  },
  "way.marker_b": {
    where: "Inspector: how a destination's block is reached",
    placeholder: true,
    text: "Sensor at marker B",
  },

  // Strategies.

  "kind.strategy": {
    where: "Not shown yet",
    placeholder: true,
    text: "strategy",
  },
  "kind.strategies": {
    where: "Inventory: heading over the strategies",
    placeholder: true,
    text: "strategies",
  },
  "title.strategy": {
    where: "What a strategy without a name is called",
    placeholder: true,
    text: (id: number) => `Strategy ${id}`,
  },
  "strategy.mark.default": {
    where: "Mark on the default strategy",
    placeholder: true,
    text: "default",
  },
  "action.strategy.add": {
    where: "Inventory: button under the strategies",
    placeholder: true,
    text: "New strategy",
  },
  "action.strategy.remove": {
    where: "Inspector action on a strategy",
    placeholder: true,
    text: "Remove strategy",
  },
  "action.strategy.default.set": {
    where: "Inspector action on a strategy that is not the default",
    placeholder: true,
    text: "Make the default",
  },
  "action.strategy.default.unset": {
    where: "Inspector action on the default strategy",
    placeholder: true,
    text: "Stop being the default",
  },
  "field.strategy.kind": {
    where: "Inspector: label of a strategy's kind",
    placeholder: true,
    text: "Kind",
  },
  "field.strategy.kind.schedule": {
    where: "Inspector: a strategy's kind",
    placeholder: true,
    text: "Schedule: in order",
  },
  "field.strategy.kind.random": {
    where: "Inspector: a strategy's kind",
    placeholder: true,
    text: "Random: any of them",
  },
  "field.strategy.dwell": {
    where: "Inspector: label of a strategy's dwell",
    placeholder: true,
    text: "Dwell in seconds",
  },
  "field.strategy.seed": {
    where: "Inspector: label of a random strategy's seed",
    placeholder: true,
    text: "Seed",
  },
  "field.strategy.stops": {
    where: "Inspector: label of a schedule's destinations",
    placeholder: true,
    text: "Stops",
  },
  "field.strategy.stops.add": {
    where: "Inspector: beside the control that adds a destination to a schedule",
    placeholder: true,
    text: "Add a stop",
  },
  "field.strategy.destinations": {
    where: "Inspector: label of a random strategy's destinations",
    placeholder: true,
    text: "Destinations",
  },
  "field.strategy.destinations.add": {
    where: "Inspector: beside the control that adds a destination to a random strategy",
    placeholder: true,
    text: "Add a destination",
  },
} satisfies Record<string, Entry>;
