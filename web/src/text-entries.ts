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

  "action.mode_edit": {
    where: "Toolbar: the button that enters edit mode",
    text: "Edit",
  },
  "action.mode_control": {
    where: "Toolbar: the button that enters control mode",
    text: "Control",
  },
  "action.undo": {
    where: "Toolbar",
    text: "Undo",
  },
  "reason.nothing_to_undo": {
    where: "Tooltip of Undo while it is disabled",
    text: "Nothing to undo",
  },
  "action.redo": {
    where: "Toolbar",
    text: "Redo",
  },
  "reason.nothing_to_redo": {
    where: "Tooltip of Redo while it is disabled",
    text: "Nothing to redo",
  },
  "action.strategies_start": {
    where: "Toolbar, in control mode: starts the strategy of every train",
    text: "Start strategies",
  },
  "action.strategies_pause": {
    where: "Toolbar, in control mode: pauses the strategy of every train",
    text: "Pause strategies",
  },
  "reason.no_strategies": {
    where: "Toolbar, in control mode: why Start strategies and Pause strategies are disabled when no train on the track follows a strategy",
    text: "No active strategies",
  },
  "reason.all_strategies_run": {
    where: "Toolbar, in control mode: why Start strategies is disabled when every strategy runs",
    text: "No inactive strategies",
  },
  "reason.no_strategy_runs": {
    where: "Toolbar, in control mode: why Pause strategies is disabled when no strategy runs",
    text: "No active strategies",
  },
  "action.trains_stop": {
    where: "Toolbar, in control mode, beside Start strategies and Pause strategies: pauses every strategy and clears every train's destination",
    text: "Stop trains",
  },
  "action.emergency_stop": {
    where: "Toolbar, in control mode, right after the mode switch: stops every train at once and ends control mode",
    text: "Emergency stop",
  },
  "reason.nothing_to_stop": {
    where: "Toolbar, in control mode: why Stop trains is disabled when no train has a destination and no strategy runs",
    text: "No active strategies or plans",
  },
  "action.layout_save": {
    where: "Toolbar",
    text: "Save",
  },
  "action.layout_revert": {
    where: "Layout menu: button under the list of layouts",
    text: "Revert",
  },
  "reason.nothing_to_revert": {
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
      "Tooltip of a disabled action, field button or dropdown entry, under a field, among the notices at the foot of the inventory, and in the status bar: a rejection, shown as its JSON",
    text: (rejection: string) => `Rejected action: ${rejection}`,
  },
  "field.invalid": {
    where: "Under a field whose typed value is not one it takes, and tooltip of a dropdown entry that stands for no value",
    text: "Invalid value",
  },

  // The status bar and tooltips.

  "hint.stroke": {
    where: "Status bar, while a drag lays track",
    text: "Building tracks",
  },
  "hint.select": {
    where: "Status bar, while a drag selects tracks",
    text: "Selecting tracks",
  },
  "hint.grip": {
    where: "Status bar, while the pointer is on what a drag lays track from: the grip of a selected track or of a selected slot",
    text: "Drag to build tracks",
  },
  "hint.slot": {
    where: "Status bar, while the pointer is on a slot no track touches that is not selected",
    text: "Track slot",
  },
  "hint.home": {
    where: "Status bar, while the pointer is on a train's home ring",
    text: (train: string) => `Home of ${train}`,
  },
  "hint.carry_send": {
    where: "Status bar, in control mode, while a train is dragged by its symbol",
    text: "Release to send here",
  },
  "hint.carry_relocate": {
    where: "Status bar, in edit mode, while a train is dragged by its symbol",
    text: "Release to teleport",
  },
  "hint.carry_home": {
    where: "Status bar, while a train's home ring is dragged",
    text: "Release to move home",
  },
  "key.mod": {
    where: "Tooltip and status bar: the key that goes with a letter in a shortcut, off a Mac",
    text: "Ctrl",
  },
  "key.mod.mac": {
    where: "Tooltip and status bar: the key that goes with a letter in a shortcut, on a Mac",
    text: "⌘",
  },
  "key.shift": {
    where: "Tooltip and status bar: a key of a shortcut",
    text: "Shift",
  },
  "key.delete": {
    where: "Tooltip and status bar: a key of a shortcut",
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
  },
  "layouts.error.host_lost": {
    where: "Layout menu: error of a store call when the connection to the daemon has ended",
    text: "Lost connection to host",
  },

  // The inspector and what every panel shares.

  "panel.inventory": {
    where: "Toolbar, at its start: tooltip of the button that shows and shuts the inventory",
    text: "Toggle Inventory panel",
  },
  "panel.inspector": {
    where: "Toolbar, at its end: tooltip of the button that shows and shuts the inspector",
    text: "Toggle Inspector panel",
  },

  "request.cancel": {
    where:
      "Inspector: button that ends a pick or place request, beside its prompt at the field that started it, else under the prompt",
    text: "Cancel",
  },
  "inspector.empty": {
    where: "Inspector: all it shows while nothing is selected",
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
  "connecting.heading": {
    where: "Connecting dialog, over the canvas for as long as connecting mode lasts: its heading",
    text: "Entering control mode",
  },
  "connecting.under_way": {
    where: "Connecting dialog: under the heading while a hub the run waits for is being prepared",
    text: "Preparing hubs",
  },
  "connecting.waits_for_user": {
    where:
      "Connecting dialog: under the heading while none of the hubs the run waits for is being prepared, so nothing goes on until the user prepares one",
    text: "Preparing hubs: needs action",
  },
  "connecting.cancel": {
    where: "Connecting dialog: button that ends connecting mode, back to edit mode",
    text: "Cancel",
  },
  "host_lost.heading": {
    where: "Host lost dialog, over the whole page once the connection to the daemon has ended: its heading",
    text: "Lost connection to host",
  },
  "host_lost.explanation": {
    where: "Host lost dialog: under the heading, what the loss means for what the page shows",
    text: "To recover, reload the page after ensuring the host process is running.",
  },
  "host_lost.reload": {
    where: "Host lost dialog: button that loads the page anew, which connects again, if the host is reachable",
    text: "Reload",
  },
  "host_lost.unreachable": {
    where: "Host lost dialog: over the button, after it was pressed and the host was not reachable, so the page was not loaded anew",
    text: "Host not reachable. Please check if host process is running and reachable.",
    placeholder: true,
  },
  "daemon_unreachable.heading": {
    where:
      "Daemon unreachable dialog, in place of the whole UI when the page was opened with the address of a daemon and did not reach it: its heading",
    text: "Cannot reach host",
    placeholder: true,
  },
  "daemon_unreachable.explanation": {
    where: "Daemon unreachable dialog: under the heading, the address that was tried and what to do",
    text: (address: string) =>
      `No host answered at ${address}. To connect, retry after ensuring the host process is running.`,
    placeholder: true,
  },
  "daemon_unreachable.retry": {
    where: "Daemon unreachable dialog: button that loads the page anew, which tries the address again",
    text: "Retry",
    placeholder: true,
  },
  "inventory.status_shown": {
    where: "Inventory, at its top: label of the checkbox that shows each listed subject's status under it, or leaves it out",
    text: "Details",
  },
  "notices.heading": {
    where: "Inventory, at its foot: the heading over the notices and a rejection, shown while there is one",
    text: "Messages",
  },
  "notice.displaced": {
    where: "Notices, at the foot of the inventory, in control mode",
    text: (train: string, block: string) =>
      `${train} was displaced to ${block}: Original block occupied.`,
  },
  "notice.unreachable": {
    where: "Notices, at the foot of the inventory, in control mode: a train's strategy passed over a destination the train could not reach",
    text: (train: string, destination: string) =>
      `${train}: ${destination} unreachable. Destination skipped.`,
  },
  "notice.strategyFailed": {
    where: "Notices, at the foot of the inventory, in control mode: a train's strategy found no destination the train could go to, and stopped",
    text: (train: string) =>
      `${train}: No destination in strategy reachable.`,
  },
  "notice.positionUnverified": {
    where: "Notices, at the foot of the inventory, in either mode: an emergency stop ended control while a hub drove the train, or over the train itself",
    text: (train: string) => `${train}: Emergency stop reset train position to its target.`,
  },
  "notice.stopped.hardwareLost": {
    where: "Notices, at the foot of the inventory, in either mode: why an emergency stop ended control",
    text: "Emergency stop: A hub dropped out of ready",
  },
  "notice.stopped.unaccountedMarkerHit": {
    where: "Notices, at the foot of the inventory, in either mode: why an emergency stop ended control; the train's hub reported a marker while the train had none to pass",
    text: (train: string) => `Emergency stop: ${train} detected marker despite not moving.`,
  },
  "notice.stopped.fault.UnexpectedMarker": {
    where: "Notices, at the foot of the inventory, in either mode: why an emergency stop ended control; the train's hub saw a marker of another colour than the next, or one with no leg to drive",
    text: (train: string) => `Emergency stop: ${train} detected an unexpected marker.`,
  },
  "notice.stopped.fault.NoSensor": {
    where: "Notices, at the foot of the inventory, in either mode: why an emergency stop ended control; the train's hub found no sensor on the port it is bound to",
    text: (train: string) => `Emergency stop: ${train} sensor missing.`,
  },
  "notice.stopped.fault.Unnamed": {
    where: "Notices, at the foot of the inventory, in either mode: why an emergency stop ended control; the train's hub reported a fault this build has no name for",
    text: (train: string) => `Emergency stop: ${train} reported Error.`,
  },
  "notice.dismiss": {
    where: "Notices, at the foot of the inventory: tooltip and name of the button with a cross on each notice and on a rejection",
    text: "Dismiss",
  },
  "notice.dismiss_all": {
    where: "Notices, at the foot of the inventory: button beside the heading, which dismisses every notice and rejection",
    text: "Dismiss all",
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
  "field.track_travel": {
    where: "Inspector: label of a track's field for which ways trains may travel along it",
    text: "Travel directions",
  },
  "field.track_travel_both": {
    where: "Inspector: a track's travel field, trains travel along the track both ways",
    text: "No restriction",
  },
  "field.track_travel_only": {
    where: "Inspector: a track's travel field, trains travel along the track only toward the given compass direction",
    text: (compass: string) => `${compass.toLowerCase()} only`,
  },
  "field.track_travel_neither": {
    where: "Inspector: a track's travel field, no train travels along the track",
    text: "Closed",
  },
  "action.move": {
    where: "Inspector action on tracks and blocks, beside Delete",
    text: "Move",
  },
  "action.delete": {
    where: "Inspector action on a selected subject, beside Move",
    text: "Delete",
  },
  "action.track_delete": {
    where: "Inspector action on a selection of tracks",
    text: (n: number) => (n === 1 ? "Delete track" : `Delete ${n} tracks`),
  },
  "prompt.track_move": {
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
  "field.block_waiting": {
    where: "Inspector: label of a block's field for which way round a train may wait in it",
    text: "Stopped trains allowed",
  },
  "field.block_waiting_either": {
    where: "Inspector: a block's waiting field, a train may wait in the block either way round",
    text: "Always",
  },
  "field.block_waiting_facing": {
    where: "Inspector: a block's waiting field, a train may wait in the block only when it points the given compass direction",
    text: (compass: string) => `Facing ${compass.toLowerCase()}`,
  },
  "field.block_waiting_never": {
    where: "Inspector: a block's waiting field, no train waits in the block",
    text: "Never",
  },
  "field.block_reversing": {
    where: "Inspector: label of a block's checkbox for whether a train may reverse in it",
    text: "Reversing allowed",
  },
  "field.block_passthrough_speed": {
    where: "Inspector: label of a block's passthrough speed for one way of travelling, named by the compass direction it leads",
    text: (compass: string) => `Passthrough speed ${compass.toLowerCase()}`,
  },
  "field.speed_slow": {
    where: "Inspector: the slow speed, an option of a block's passthrough speed field",
    text: "Slow",
  },
  "field.speed_cruise": {
    where: "Inspector: the cruise speed, an option of a block's passthrough speed field",
    text: "Cruise",
  },
  "field.speed_fast": {
    where: "Inspector: the fast speed, an option of a block's passthrough speed field",
    text: "Fast",
  },
  "action.block_remove": {
    where: "Inspector action on a selection of tracks that covers blocks",
    text: (n: number) => (n === 1 ? "Remove block" : `Remove ${n} blocks`),
  },
  "block.new_name": {
    where: "The name a new block is given, with the first number no block's name has yet",
    text: (n: number) => `Block ${n}`,
  },
  "action.block_add": {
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
  "action.marker_remove": {
    where: "Inspector action on a selection of tracks that covers markers",
    text: (n: number) => (n === 1 ? "Remove marker" : `Remove ${n} markers`),
  },
  "action.marker_add": {
    where: "Inspector action on a track without a marker",
    text: "Create marker",
  },
  "field.marker_color": {
    where: "Inspector: label of a marker's colour",
    text: "Color",
  },
  "field.marker_color_any": {
    where: "Inspector: a marker's colour, for the marker that matches every colour",
    text: "Any color",
  },
  "field.marker_color_red": {
    where: "Inspector: a marker's colour",
    text: "Red",
  },
  "field.marker_color_yellow": {
    where: "Inspector: a marker's colour",
    text: "Yellow",
  },
  "field.marker_color_green": {
    where: "Inspector: a marker's colour",
    text: "Green",
  },
  "field.marker_color_blue": {
    where: "Inspector: a marker's colour",
    text: "Blue",
  },
  "field.marker_color_cyan": {
    where: "Inspector: a marker's colour",
    text: "Cyan",
  },
  "field.marker_color_white": {
    where: "Inspector: a marker's colour",
    text: "White",
  },
  "field.marker_color_black": {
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
  "action.portal_add": {
    where: "Inspector action on an open end",
    text: "Create portal",
  },
  "prompt.portal_add": {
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
  "status.switch_position": {
    where: "Inspector: a switch's status in control mode, label of the slot for its position",
    text: "Position",
  },
  "state.switch_no_position": {
    where: "Inspector: a switch's status in control mode, its position while it has none: it has no pulse motor, one of its pulse motors is unknown, or no branch is mapped to the states they are in",
    text: "Unknown",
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
  "action.switch_throw": {
    where: "Inspector action on a switch, in control mode",
    text: "Cycle switch position",
  },
  "reason.pulse_motor_held": {
    where: "Tooltip of Throw switch while it is disabled: a leg a train has committed needs a pulse motor of the switch to stay in its state",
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
  },
  "kind.slots": {
    where: "Not shown yet",
    text: "slots",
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
  "mark.train_not_placed": {
    where: "Mark on a train that has no home",
    text: "inactive",
  },
  "action.train_add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the trains",
    text: "Create train",
  },
  "action.train_place": {
    where: "Inspector action on a block that is no train's home",
    text: "Create train",
  },
  "prompt.train_home": {
    where: "Inspector and status bar: prompt while a train's home waits for a pick, from its field or its home ring",
    text: (_train: string) => `Click to set home`,
  },
  "action.train_teleport": {
    where: "Inspector action on a train, in either mode",
    text: "Teleport",
  },
  "prompt.train_relocate": {
    where: "Inspector and status bar: prompt while Teleport waits for a pick of where a train stands",
    text: (_train: string) => `Click to teleport`,
  },
  "reason.train_drives": {
    where: "Tooltip of Teleport on a train while it is disabled, in control mode",
    text: "Train busy",
  },
  "action.train_send": {
    where: "Inspector action on a train, in control mode",
    text: "Send to block",
  },
  "prompt.train_send": {
    where: "Inspector and status bar: prompt while Send to block or marker waits for a pick",
    text: (_train: string) =>
      `Click to send to block`,
  },
  "action.train_halt": {
    where: "Inspector action on a train with a destination, in control mode",
    text: "Clear destination",
  },
  "action.train_strategy_start": {
    where: "Inspector action on a train whose strategy is paused, in control mode",
    text: "Start strategy",
  },
  "action.train_strategy_pause": {
    where: "Inspector action on a train whose strategy runs, in control mode",
    text: "Pause strategy",
  },
  "field.train_strategy": {
    where: "Inspector: label of a train's strategy",
    text: "Strategy",
  },
  "field.train_strategy_none": {
    where:
      "Inspector: the option of a train's strategy dropdown for having none of its own, and what stands before the default strategy's name, which follows in brackets, while the train has none",
    text: "Default",
  },
  "field.train_home": {
    where: "Inspector: label of a train's home",
    text: "Home block",
  },
  "field.train_home_none": {
    where: "Inspector: a train's home while it has none",
    text: "Inactive",
  },
  "status.block_occupancy": {
    where: "Inspector: a block's status in control mode, label of the slot for whether a train holds it",
    text: "Occupancy",
  },
  "state.block_free": {
    where: "Inspector: a block's status in control mode, occupancy slot while no train holds it",
    text: "Free",
  },
  "state.block_held": {
    where: "Inspector: a block's status in control mode, occupancy slot while a train holds it, before a link to that train",
    text: "Occupied by",
  },
  "status.train_leg": {
    where: "Inspector: a train's status in control mode, label of the slot for the leg it is on",
    text: "Leg",
  },
  "status.train_plan": {
    where: "Inspector: a train's status in control mode, label of the slot for its plan",
    text: "Plan",
  },
  "status.train_strategy": {
    where: "Inspector: a train's status in control mode, label of the slot for the strategy it follows",
    text: "Strategy",
  },
  "state.train_standing": {
    where: "Inspector: a train's status in control mode, leg slot while it stands, before a link to its block",
    text: "Stationed at",
  },
  "state.train_driving": {
    where: "Inspector: a train's status in control mode, leg slot while it drives, before a link to the block its leg ends in",
    text: "Moving to",
  },
  "state.heading": {
    where: "Inspector: a train's status in control mode, leg and plan slots: after a block, the heading the train has there or is to have",
    text: (heading: string) => `facing ${heading}`,
  },
  "state.train_bound": {
    where: "Inspector: a train's status in control mode, plan slot while it has a destination, before a link to that destination or to the blocks it was sent to",
    text: "Bound for",
  },
  "state.train_unbound": {
    where: "Inspector: a train's status in control mode, plan slot while it has no destination",
    text: "No destination",
  },
  "state.train_strategy_none": {
    where: "Inspector: a train's status in control mode, strategy slot of a train that follows no strategy",
    text: "None",
  },
  "state.strategy_running": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, while it runs",
    text: "plan set",
  },
  "state.strategy_paused": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, while it is paused",
    text: "paused",
  },
  "state.strategy_failed": {
    where: "Inspector: a train's status in control mode, strategy slot, after a link to the strategy, after it found no destination the train could go to and stopped",
    text: "failed",
  },
  "state.strategy_dwelling": {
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
  "destination.block_name": {
    where:
      "The name a destination made from a block reached any way round is given, with the block's name",
    text: (block: string) => `Dest-${block}`,
  },
  "destination.block_name.heading": {
    where:
      "The name a destination made from a block reached with a heading is given, with the block's name and the heading",
    text: (block: string, heading: string) => `Dest-${block}-${heading}`,
  },
  "destination.block_name.again": {
    where:
      "The name a destination made from a block is given while another destination has the name it would get, with that name and the first number from 2 that makes it new",
    text: (name: string, n: number) => `${name} (${n})`,
  },
  "action.destination_add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the destinations",
    text: "Create destination",
  },
  "action.destination_wrap": {
    where: "Inspector action on a block, and on a selection of tracks that covers blocks",
    text: "Create destination",
  },
  "field.destination_blocks": {
    where: "Inspector: label of a destination's blocks",
    text: "Blocks",
  },
  "field.destination_blocks_add": {
    where: "Inspector: on the button that adds a block to a destination, before an ellipsis",
    text: "Add block",
  },
  "prompt.destination_blocks_add": {
    where: "Inspector and status bar: prompt while a destination waits for a pick of another block",
    text: "Click to add block",
  },
  "field.destination_way_facing": {
    where:
      "Inspector: how a destination's block is reached, by a train standing there that points the given compass direction",
    text: (compass: string) => compass,
  },
  "field.destination_way_any": {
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
  "mark.strategy_default": {
    where: "Mark on the default strategy",
    text: "default",
  },
  "strategy.new_name": {
    where: "The name a new strategy is given, with the first number no strategy's name has yet",
    text: (n: number) => `Strategy ${n}`,
  },
  "action.strategy_add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the strategies",
    text: "Create strategy",
  },
  "action.strategy_default_set": {
    where: "Inspector action on a strategy that is not the default",
    text: "Set as default",
  },
  "action.strategy_default_unset": {
    where: "Inspector action on the default strategy",
    text: "Clear as default",
  },
  "field.strategy_kind": {
    where: "Inspector: label of a strategy's kind",
    text: "Policy",
  },
  "field.strategy_kind_schedule": {
    where: "Inspector: a strategy's kind",
    text: "Schedule",
  },
  "field.strategy_kind_random": {
    where: "Inspector: a strategy's kind",
    text: "Random",
  },
  "field.strategy_dwell": {
    where: "Inspector: label of a strategy's dwell",
    text: "Wait duration",
  },
  "field.strategy_seed": {
    where: "Inspector: label of a random strategy's seed",
    text: "Seed",
  },
  "field.strategy_stops": {
    where: "Inspector: label of a schedule's destinations",
    text: "Stops",
  },
  "field.strategy_stops_add": {
    where: "Inspector: in the dropdown that adds a destination to a schedule, before an ellipsis",
    text: "Add stop",
  },
  "field.strategy_stops_add_block": {
    where:
      "Inspector: under a schedule's stops, the button that starts the pick of a block to add as a stop",
    text: "Add from block…",
  },
  "field.strategy_destinations_add_block": {
    where:
      "Inspector: under a random strategy's destinations, the button that starts the pick of a block to add as a destination",
    text: "Add from block…",
  },
  "field.strategy_stops_add_block_hint": {
    where:
      "Inspector: tooltip of the button under a schedule's stops or a random strategy's destinations that starts the pick of a block",
    text: "Will create new destination if none exists",
  },
  "prompt.strategy_stops_add": {
    where:
      "Inspector and status bar: prompt while a schedule or a random strategy waits for the pick of a block to add as a destination",
    text: "Click block...",
  },
  "field.strategy_stops_add_none": {
    where:
      "Inspector: tooltip of the disabled button that adds a destination to a schedule or a random strategy, while the layout has no destinations",
    text: "No destinations available",
  },
  "field.strategy_destinations": {
    where: "Inspector: label of a random strategy's destinations",
    text: "Destinations",
  },
  "field.strategy_destinations_add": {
    where: "Inspector: in the dropdown that adds a destination to a random strategy, before an ellipsis",
    text: "Add destination",
  },
  "field.strategy_destinations_add_all": {
    where:
      "Inspector: tooltip of the disabled button that adds a destination to a random strategy, while it already has every destination",
    text: "No destinations available",
  },

  // Hubs, what is bound to them, and real runs.

  "action.run_virtual_only": {
    where: "Toolbar, beside the mode switch: label of the checkbox that makes every run a virtual one, which drives no hub; checked while it is set, during a virtual run, and on a host that cannot reach hubs",
    text: "Virtual only",
  },
  "reason.connecting": {
    where: "Tooltip of an action or a field button that changes the layout, and under a field, in connecting mode",
    text: "Disabled while entering control mode",
  },
  "reason.no_transport": {
    where: "Tooltip of the virtual only checkbox and of a hub's Prepare and Disconnect on a host that cannot reach hubs, such as the browser alone",
    text: "This host has no hardware",
  },
  "action.hub_prepare": {
    where: "Action on a hub that is disconnected, brings it to ready: in the inspector, as a symbol's tooltip in the hub's inventory row, and as a button in the connecting dialog",
    text: "Prepare",
  },
  "action.hub_retry": {
    where: "The same action on a hub that failed, in the same places",
    text: "Retry",
  },
  "action.hub_disconnect": {
    where: "Action on a hub that is ready or being prepared: in the inspector, as a symbol's tooltip in the hub's inventory row, and as a button in the connecting dialog",
    text: "Disconnect",
  },
  "action.hub_add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the hubs",
    text: "Create hub",
  },
  "action.pulse_motor_add": {
    where: "Inventory: tooltip and name of the plus button in the heading of the pulse motors",
    text: "Create pulse motor",
  },
  "kind.hub": {
    where: "What a hub without a name is called, before its id",
    text: "hub",
  },
  "kind.hubs": {
    where: "Inventory: heading over the hubs; inspector: label over the hubs related to a train or a pulse motor",
    text: "hubs",
  },
  "kind.pulse_motor": {
    where: "What a pulse motor without a name is called, before its id",
    text: "pulse motor",
  },
  "kind.pulse_motors": {
    where: "Inventory: heading over the pulse motors; inspector: label over the pulse motors related to a hub or a switch",
    text: "pulse motors",
  },
  "status.hub_state": {
    where: "Inspector: a hub's status, label of the slot for its hub state: disconnected, the preparation step it is at, or ready",
    text: "State",
  },
  "status.hub_failure": {
    where: "Inspector: a hub's status, label of the slot for why it became disconnected unasked",
    text: "Failure",
  },
  "hub.state.disconnected": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Disconnected",
  },
  "hub.state.scanning": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog while the hub is looked for by its name",
    text: "Scanning",
  },
  "hub.state.connecting": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Connecting",
  },
  "hub.state.downloading": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog while the hub program is sent to it",
    text: "Downloading program",
  },
  "hub.state.starting": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog while the hub program starts",
    text: "Starting program",
  },
  "hub.state.configuring": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog while the hub takes its configuration",
    text: "Configuring",
  },
  "hub.state.ready": {
    where: "A hub's status, state slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Ready",
  },
  "hub.failure.state.Scanning": {
    where: "A hub's failure, after its reason: the hub state the hub was in when it failed",
    text: "scanning",
  },
  "hub.failure.state.Connecting": {
    where: "A hub's failure, after its reason: the hub state the hub was in when it failed",
    text: "connecting",
  },
  "hub.failure.state.Downloading": {
    where: "A hub's failure, after its reason: the hub state the hub was in when it failed",
    text: "downloading",
  },
  "hub.failure.state.Starting": {
    where: "A hub's failure, after its reason: the hub state the hub was in when it failed",
    text: "starting",
  },
  "hub.failure.state.Configuring": {
    where: "A hub's failure, after its reason: the hub state the hub was in when it failed",
    text: "configuring",
  },
  "hub.failure.state.Ready": {
    where: "A hub's failure, after its reason: the hub state the hub was in when it failed",
    text: "ready",
  },
  "hub.failure.firmware_too_old": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Firmware outdated",
  },
  "hub.failure.hub_unfit": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: the hub cannot take the program or what is written to it",
    text: "Hub type not supported",
  },
  "hub.failure.download_rejected": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Program rejected",
  },
  "hub.failure.program_failed": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: the program was started and did not report as expected",
    text: "Program failed",
  },
  "hub.failure.configuration_not_taken": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Configuration failure",
  },
  "hub.failure.status_overdue": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: nothing was heard of the hub for too long",
    text: "Hub not answering",
  },
  "hub.failure.program_ended": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog",
    text: "Program stopped",
  },
  "hub.failure.unresponsive": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: the hub left a write unanswered",
    text: "No write response",
  },
  "hub.failure.connection_ended": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: the Bluetooth connection ended after it was made",
    text: "Connection dropped",
  },
  "hub.failure.could_not_connect": {
    where: "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: the hub was found and the Bluetooth connection could not be made",
    text: "Connection error",
  },
  "hub.failure.while": {
    where:
      "A hub's status, failure slot: in the inspector, in the hub's inventory row and in the connecting dialog: a failure that can happen in several hub states, with the state the hub was in, as its mark words it",
    text: (reason: string, hubState: string) => `${reason} while ${hubState}`,
  },
  "field.binding_hub": {
    where: "Inspector: label of the hub a pulse motor or one of a train's motors is plugged into",
    text: "Hub",
  },
  "field.binding_port": {
    where: "Inspector: label of the port of its hub a pulse motor or one of a train's motors is plugged into",
    text: "Port",
  },
  "field.binding_none": {
    where: "Inspector: a part's hub while it is plugged into none, and that option of the hub's dropdown",
    text: "No hub",
  },
  "field.train_sensor_hub": {
    where: "Inspector: label of the hub a train's sensor is plugged into",
    text: "Sensor hub",
  },
  "field.train_sensor_port": {
    where: "Inspector: label of the port a train's sensor is plugged into",
    text: "Sensor port",
  },
  "field.train_motors": {
    where: "Inspector: label of a train's motors, each a titled group with its hub, its port and whether it is inverted",
    text: "Motors",
  },
  "row_action.train_motor_add": {
    where: "Inspector: button under a train's motors that adds a motor, plugged in nowhere yet",
    text: "Add motor",
  },
  "row_action.hub_create": {
    where: "Inspector: button beside the hub of a train's sensor, of one of a train's motors or of a pulse motor while it is plugged into none, which creates a hub and plugs the part into it",
    text: "Create hub",
  },
  "field.train_motor_title": {
    where: "Inspector: title of one motor in a train's motors, with its number counted from one",
    text: (number: string) => `Motor ${number}`,
  },
  "field.train_speeds": {
    where: "Inspector: label of the group that holds a train's speed configuration",
    text: "Speeds",
  },
  "field.train_speed_slow": {
    where: "Inspector: in the group of a train's speeds, label of the duty of its motors at slow speed, in percent",
    text: "Slow (%)",
  },
  "field.train_speed_cruise": {
    where: "Inspector: in the group of a train's speeds, label of the duty of its motors at cruise speed, in percent",
    text: "Cruise (%)",
  },
  "field.train_speed_fast": {
    where: "Inspector: in the group of a train's speeds, label of the duty of its motors at fast speed, in percent",
    text: "Fast (%)",
  },
  "field.train_acceleration": {
    where: "Inspector: in the group of a train's speeds, label of how fast the duty of its motors rises, in percent per second, zero for at once",
    text: "Acceleration (%/s)",
  },
  "field.train_deceleration": {
    where: "Inspector: in the group of a train's speeds, label of how fast the duty of its motors falls to that of a slower speed, in percent per second, zero for at once; a train that stops stands at once whatever it is",
    text: "Deceleration (%/s)",
  },
  "field.motor_inverted": {
    where: "Inspector: label of whether a pulse motor or one of a train's motors is inverted",
    text: "Invert direction",
  },
  "field.pulse_motor_pulse_length": {
    where: "Inspector: label of how long a pulse motor is powered, in seconds",
    text: "Pulse duration (s)",
  },
  "field.pulse_motor_pulse_strength": {
    where: "Inspector: label of the duty of a pulse motor's pulse, in percent",
    text: "Pulse dc (%)",
  },
  "field.switch_pulse_motor_slots": {
    where: "Inspector: label of a switch's pulse motor slots, each with the pulse motor in it",
    text: "Motors",
  },
  "field.switch_slot_pulse_motor": {
    where: "Inspector: accessible name of the dropdown on a switch's pulse motor slot that puts a pulse motor in it",
    text: "Pulse motor",
  },
  "field.switch_slot_empty": {
    where: "Inspector: a switch's pulse motor slot while no pulse motor is in it, that option of the slot's dropdown, and the slot's name beside its state for a branch",
    text: "No motor",
  },
  "row_action.switch_pulse_motor_slots_create": {
    where: "Inspector: button at a switch's list of pulse motor slots while it has fewer than its branches need: adds the missing ones, empty, and maps every branch",
    text: "Add default slots",
  },
  "row_action.switch_pulse_motor_slot_add": {
    where: "Inspector: button at a switch's list of pulse motor slots: adds one empty slot, beside those it has",
    text: "Add motor slot",
  },
  "row_action.pulse_motor_create": {
    where: "Inspector: button on a switch's pulse motor slot while it is empty, which creates a pulse motor for the slot, named after the switch and the slot",
    text: "Create motor",
  },
  "pulse_motor.name_for_switch": {
    where: "The name a pulse motor created for a switch's slot is given: the switch's id, then a letter for the slot's number among those of the switch, a for the first",
    text: (switchId: string, n: number) => `${switchId} ${String.fromCharCode(96 + n)}`,
  },
  "field.pulse_state_none": {
    where: "Inspector: on a switch, the state of a pulse motor for a branch that has no mapping",
    text: "None",
  },
  "field.pulse_state_a": {
    where: "Inspector: on a switch, one of the two states of a pulse motor; and a pulse motor's status in control mode, state slot while it is in that state",
    text: "L",
  },
  "field.pulse_state_b": {
    where: "Inspector: on a switch, the other of the two states of a pulse motor; and a pulse motor's status in control mode, state slot while it is in that state",
    text: "R",
  },
  "status.pulse_motor_state": {
    where: "Inspector and inventory row: a pulse motor's status in control mode, label of the slot for the state it is in",
    text: "Position",
  },
  "state.pulse_motor_unknown": {
    where: "Inspector and inventory row: a pulse motor's status in control mode, state slot while it is in neither of its states as far as is known",
    text: "Unknown",
  },
  "status.pulse_motor_hold": {
    where: "Inspector and inventory row: a pulse motor's status in control mode, label of the slot for whether a train's committed leg holds it in its state",
    text: "Lock",
  },
  "state.pulse_motor_free": {
    where: "Inspector and inventory row: a pulse motor's status in control mode, lock slot while no train holds it",
    text: "Free",
  },
  "state.pulse_motor_held": {
    where: "Inspector and inventory row: a pulse motor's status in control mode, lock slot while a train holds it, before a link to that train",
    text: "Locked by",
  },
  "hub.new_name": {
    where: "The name a new hub is given, with the first number no hub's name has yet; the user sets it to the hub's Bluetooth name",
    text: (n: number) => `Hub ${n}`,
  },
  "pulse_motor.new_name": {
    where: "The name a new pulse motor is given, with the first number no pulse motor's name has yet",
    text: (n: number) => `Pulse motor ${n}`,
  },
  "field.switch_branch_mappings": {
    where: "Inspector: label of the group on a switch that holds the mapping of each of its branches",
    text: "Switch motor mapping",
  },
  "field.switch_branch_straight": {
    where: "Inspector: in the group of a switch's branch mappings, label over the state the pulse motor of each slot is in for the branch that leads straight on",
    text: "Straight",
  },
  "field.switch_branch_left": {
    where: "Inspector: in the group of a switch's branch mappings, label over the state the pulse motor of each slot is in for the branch that turns off to the left",
    text: "Left",
  },
  "field.switch_branch_right": {
    where: "Inspector: in the group of a switch's branch mappings, label over the state the pulse motor of each slot is in for the branch that turns off to the right",
    text: "Right",
  },
  "row_action.hubs_discover": {
    where: "Inspector: button among a hub's fields, above the names discovery has heard: hears which hubs advertise, for about ten seconds, during which it shows as waiting",
    text: "Discover hubs",
  },
  "field.hub_discovered_name": {
    where: "Inspector: label of the dropdown that sets a hub's name to one of the hubs discovery has heard",
    text: "Discovered hub",
  },
} satisfies Record<string, Entry>;
