// Derived from the core by `npm run types`. Not to be edited.

/**
 * Every action there is.
 */
export type Action = "ModeEdit" | "ModeControl" | "VirtualOnlyToggle" | "StrategiesStart" | "StrategiesPause" | "TrainsStop" | "EmergencyStop" | "Undo" | "Redo" | "LayoutSave" | "LayoutRevert" | "TrackMove" | "TrainPlace" | "DestinationWrap" | "TrainRelocate" | "TrainSend" | "TrainHalt" | "TrainStrategyStart" | "TrainStrategyPause" | "TrainPut" | "SwitchThrow" | "StrategyDefaultSet" | "StrategyDefaultUnset" | "HubPrepare" | "HubDisconnect" | "DeleteTracks" | "DeleteBlocks" | "DeleteMarkers" | "DeletePortals" | "DeleteTrain" | "DeleteDestination" | "DeleteStrategy" | "DeleteHub" | "DeletePulseMotor" | "BlockAdd" | "MarkerAdd" | "PortalAdd" | "TrainAdd" | "DestinationAdd" | "StrategyAdd" | "HubAdd" | "PulseMotorAdd";

/**
 * What an action is called. The UI has the words for each under its name.
 * Actions that every kind of subject has in its own way share one.
 */
export type ActionLabel = "mode_edit" | "mode_control" | "run_virtual_only" | "strategies_start" | "strategies_pause" | "trains_stop" | "emergency_stop" | "undo" | "redo" | "layout_save" | "layout_revert" | "move" | "delete" | "train_place" | "destination_wrap" | "train_teleport" | "train_send" | "train_halt" | "train_strategy_start" | "train_strategy_pause" | "switch_throw" | "strategy_default_set" | "strategy_default_unset" | "hub_prepare" | "hub_retry" | "hub_disconnect" | "block_add" | "marker_add" | "portal_add" | "train_add" | "destination_add" | "strategy_add" | "hub_add" | "pulse_motor_add";

/**
 * An action as a context offers it.
 */
export type ActionOffer = { action: Action, label: ActionWording, 
/**
 * Whether a control for it shows as pressed.
 */
pressed: boolean, 
/**
 * Whether what it asks for is under way and not yet there: control
 * mode while a hub that connecting mode waits for is on its way to
 * ready.
 */
under_way: boolean, 
/**
 * Why it is offered disabled, or `None`.
 */
reason: ActionUnavailableReason | null, 
/**
 * Whether it is disabled for belonging to the other mode alone, and
 * shows nothing there: a toolbar leaves such an action out, so that it
 * shows a mode's own.
 */
other_mode_only: boolean, };

/**
 * Why an action that applies cannot be had just now. The UI has the words
 * for each under its name.
 */
export type ActionUnavailableReason = "control_runs" | "connecting" | "control_only" | "no_transport" | "no_strategies" | "all_strategies_run" | "no_strategy_runs" | "nothing_to_stop" | "nothing_to_undo" | "nothing_to_redo" | "nothing_to_revert" | "train_drives" | "pulse_motor_held" | { "refused": LayoutCommandRefusal };

/**
 * What an action is called as it is offered.
 */
export type ActionWording = { "Named": ActionLabel } | { "Counted": [CountedActionLabel, number] };

/**
 * Where a part, a motor or a sensor, is plugged in: one port of one hub.
 */
export type Binding = { hub: HubID, port: Port, };

/**
 * A block in control mode.
 */
export type BlockControl = { id: BlockID, 
/**
 * The train holding the block's tracks: one that stands in it, is on
 * its way to it or has yet to leave it wholly.
 */
held_by: TrainID | null, };

/**
 * Layout data for a block.
 */
export type BlockData = { 
/**
 * Read leniently: a block once could go without a name, stored as
 * `null`. See [`crate::stored`].
 */
name: string, section: Array<DirectedTrackID>, 
/**
 * Config for travel aligned with the section direction.
 */
aligned: DirectedBlockConfig, 
/**
 * Config for travel against the section direction.
 */
against: DirectedBlockConfig, 
/**
 * The headings the block is passthrough-only for: a train with one of
 * them never waits in the block, and enters it only with its way out
 * already committed. A heading is named by the direction a train with
 * it would travel facing forward.
 */
passthrough_only: Array<BlockDirection>, 
/**
 * No train reverses in the block.
 */
non_reversible: boolean, };

/**
 * Travel direction through a block relative to its stored section direction.
 */
export type BlockDirection = "Aligned" | "Against";

/**
 * A field of a block.
 */
export type BlockField = "Waiting" | "Reversing" | { "PassthroughSpeed": BlockDirection };

/**
 * Identifies a block by the endpoint tracks of its section. Normalized: track_a <= track_b.
 * Serializes as a string, `<track_a>..<track_b>`, so it can key a map.
 */
export type BlockID = string;

/**
 * A block as a renderer draws it.
 */
export type BlockView = { id: BlockID, name: string, 
/**
 * The tracks of the section, in its stored order.
 */
tracks: Array<TrackID>, 
/**
 * The rail of the section, from its first track's centre to its last's:
 * the shapes of the connections between consecutive tracks. A portal
 * leaves a gap.
 */
rail: Array<ConnectionShape>, 
/**
 * The centreline of the block's panel, beside the middle of its rail
 * the way its section runs: where the trains that have to do with the
 * block show. A train whose sensor stops at one end of the block has
 * its home and its goal at that end of the panel.
 */
panel: Array<[number, number]> | null, 
/**
 * Where the symbol of a train in the block lies: the middle of the
 * panel's centreline, the way the panel runs. A train whose sensor
 * stops at the first track of the section has its sensor at the start
 * of the line, one whose sensor stops at the last at its end.
 */
symbol: Array<[number, number]> | null, 
/**
 * The way a train points that stands in the block with each heading:
 * along the chord of the track its sensor stops on, out of the block.
 * `None` for a block without a section, which no valid layout has.
 */
headings: Headings | null, };

/**
 * Which way round a train may wait in a block.
 */
export type BlockWaiting = "Either" | { "Only": BlockDirection } | "Neither";

/**
 * The state the pulse motor of each of a switch's slots is in when the
 * switch is set to one of its branches.
 */
export type BranchMapping = { branch: TrackConnectionID, 
/**
 * A state for every slot of the switch, in the slots' order.
 */
slot_states: Array<PulseState>, };

export type Cardinal = "N" | "S" | "E" | "W";

/**
 * From where a moved train sets out to where the pointer has it, or to
 * where it comes to stand on the candidate under the pointer. `out` and
 * `in` are the ways the train's front points at the two, unit vectors,
 * where they are known.
 */
export type CarryLink = { train: TrainID, from: [number, number], out: [number, number] | null, to: [number, number], in: [number, number] | null, stands: Stands | null, };

export type CellID = { x: number, y: number, l: number, };

/**
 * An option of a choice field.
 */
export type ChoiceOption = { choice: FieldChoice, label: Label, 
/**
 * Why the field cannot be set to it as things stand, or `None`.
 */
refusal: LayoutCommandRefusal | null, };

/**
 * Client → host. The host answers with a reply of the same `id`.
 */
export type ClientMessage = { id: number, request: ClientRequest, };

export type ClientRequest = { "Session": SessionInput } | { "Store": StoreRequest };

/**
 * One of the eight ways a chord of a track can point, north as +y.
 */
export type Compass = "N" | "NE" | "E" | "SE" | "S" | "SW" | "W" | "NW";

/**
 * What connecting mode waits for.
 */
export type ConnectingView = { 
/**
 * The hubs with a binding: the mode lasts until each is ready.
 */
hubs_with_binding: Array<HubID>, 
/**
 * Whether one of them is being prepared. With none, the mode waits
 * for the user.
 */
is_hub_being_prepared: boolean, };

/**
 * The rail of a continuous connection, from one track's centre to the
 * other's: a line from `from` toward `corner`, a circular arc of `radius`
 * tangent to both lines, and a line on to `to`. A radius of zero is a
 * straight line through the corner.
 */
export type ConnectionShape = { from: [number, number], corner: [number, number], to: [number, number], radius: number, };

/**
 * A connection as a renderer draws it; a portal has no shape.
 */
export type ConnectionView = { id: TrackConnectionID, shape: ConnectionShape | null, 
/**
 * Whether a train can pass: every switch the connection is a branch of
 * is set to it. Always so for a connection that is no switch's branch.
 */
set: boolean, };

/**
 * A request to the simulation, valid in control mode and answered with a
 * response.
 */
export type ControlCommand = { "RelocateTrain": { train: TrainID, block: LogicalBlockID, } } | { "DismissNotice": { notice: Notice, } } | { "SetDestination": { train: TrainID, destination: Destination, } } | { "ClearDestination": { train: TrainID, } } | { "SetSwitch": { switch: SwitchID, position: TrackConnectionID, } } | { "StartStrategy": { train: TrainID, } } | { "PauseStrategy": { train: TrainID, } } | "StartStrategies" | "PauseStrategies" | "StopTrains";

/**
 * Control state as a renderer draws it.
 */
export type ControlView = { trains: Array<TrainControl>, switches: Array<SwitchControl>, blocks: Array<BlockControl>, notices: Array<Notice>, };

/**
 * What an action is called that takes away so many of a kind. The UI has
 * the words for each under its name, with the number's place in them.
 */
export type CountedActionLabel = "track_delete" | "block_remove" | "marker_remove";

/**
 * An end of a track with no connection, as a renderer draws it: rail from
 * the track's centre at `from` along the chord toward `slot`, to a buffer
 * stop at `to`.
 */
export type DeadEnd = { track: TrackID, slot: SlotID, from: [number, number], to: [number, number], };

/**
 * A target a train wants to reach: any one of a set of blocks, each with a
 * heading or without. A block without a heading is reached any way round;
 * one with a heading by the train standing there with that heading, facing
 * forward.
 */
export type Destination = { name: string, 
/**
 * Each block with its heading, the direction a train standing there
 * would travel facing forward, or with `None` for any way round.
 */
blocks: { [key in BlockID]: BlockDirection | null }, };

/**
 * Numeric identifier of a destination defined in the layout.
 */
export type DestinationID = number;

/**
 * Per-travel-direction configuration for a block.
 */
export type DirectedBlockConfig = { 
/**
 * Read leniently: a passthrough speed once could be unset, stored as
 * `null`, and a train then passed at cruise speed. See
 * [`crate::stored`].
 */
passthrough_speed: TrainSpeed, };

/**
 * A block with a travel direction: a train's home.
 */
export type DirectedBlockID = { block: BlockID, direction: BlockDirection, };

/**
 * A track with a travel direction. The direction indicates which cardinal end
 * the travel is heading toward (First = first cardinal of orientation, Last = second).
 */
export type DirectedTrackID = { track: TrackID, direction: TrackDirection, };

/**
 * How far the download of a program to a hub is: how many of its writes
 * the hub has accepted.
 */
export type DownloadProgress = { accepted_write_count: number, write_count: number, };

/**
 * What a train's driver raises when it meets something it should not have.
 * It stops the train, and the outcome is an emergency stop.
 */
export type DriverFault = "UnexpectedMarker" | "NoSensor" | "Unnamed";

/**
 * What the editor answers a command with: the changes it applied, for every
 * mirror to apply in order, and the state of the history.
 */
export type EditResponse = { changes: Array<LayoutChange>, 
/**
 * The subjects the changes created, for a selection to move to.
 */
created_subjects: Array<Subject>, can_undo: boolean, can_redo: boolean, has_unsaved_changes: boolean, };

/**
 * What the host says of the editor's history, which a mirror lacks.
 */
export type EditorHistoryStatus = { can_undo: boolean, can_redo: boolean, 
/**
 * Whether the layout differs from its saved copy.
 */
has_unsaved_changes: boolean, };

/**
 * Why an emergency stop ended control, where it was not the user who asked
 * for it.
 */
export type EmergencyStopCause = { "TrainFaulted": { train: TrainID, fault: DriverFault, } } | "HardwareLost" | { "UnaccountedMarkerHit": { train: TrainID, } };

/**
 * Whether a train's sensor is on the leading or trailing side relative to travel direction.
 */
export type Facing = "Forward" | "Backward";

/**
 * Where a field or a row of a subject is. The UI reads nothing from it: it
 * hands it back with an answer.
 */
export type FieldAddress = { "Name": { subject: Subject, } } | { "TrackTravel": { track: TrackID, } } | { "MarkerColor": { track: TrackID, } } | { "Block": { block: BlockID, field: BlockField, } } | { "Train": { train: TrainID, field: TrainField, } } | { "TrainMotor": { train: TrainID, motor_number: number, field: TrainMotorField, } } | { "DestinationBlocks": { destination: DestinationID, } } | { "DestinationBlock": { destination: DestinationID, block: BlockID, } } | { "Strategy": { strategy: StrategyID, field: StrategyField, } } | { "StrategyStop": { strategy: StrategyID, stop_number: number, } } | { "HubDiscoveredName": { hub: HubID, } } | { "HubDiscovery": { hub: HubID, } } | { "PulseMotor": { pulse_motor: PulseMotorID, field: PulseMotorField, } } | { "SwitchSlots": { switch: SwitchID, } } | { "SwitchSlot": { switch: SwitchID, slot_number: number, } } | { "SwitchBranchMappings": { switch: SwitchID, } } | { "SwitchBranch": { switch: SwitchID, branch: TrackConnectionID, } } | { "SwitchBranchSlot": { switch: SwitchID, branch: TrackConnectionID, slot_number: number, } };

/**
 * What the user gives at a field address.
 */
export type FieldAnswer = { "Text": string } | { "Toggle": boolean } | { "Name": Subject | null } | { "Choose": FieldChoice } | { "AddRow": Subject } | "RemoveRow" | "MoveRowUp" | "MoveRowDown" | { "LetGoOf": Subject } | { "Run": RowAction };

/**
 * What a choice field can be set to.
 */
export type FieldChoice = { "TrackTravel": TrackTravel } | { "MarkerColor": MarkerColor } | { "BlockWaiting": BlockWaiting } | { "TrainSpeed": TrainSpeed } | { "DestinationWay": BlockDirection | null } | { "StrategyKind": StrategyKind } | { "PulseState": PulseState | null } | { "Port": Port } | { "DiscoveredHubName": string };

/**
 * What a field holds and can be set to, by its kind.
 */
export type FieldContent = { "Text": { value: string, } } | { "BoundedNumber": { value: number, most: number, } } | { "Toggle": { on: boolean, } } | { "Choice": { chosen: FieldChoice | null, options: Array<ChoiceOption>, } } | { "Reference": { of: SubjectKind, names: Subject | null, 
/**
 * The subject that stands in while it names nothing.
 */
fallback: Subject | null, 
/**
 * What naming nothing is called.
 */
none: FieldLabel | null, 
/**
 * Whether it can be set to name nothing.
 */
optional: boolean, candidates: Array<ReferenceCandidate>, 
/**
 * Why it has no candidates, where it may have none.
 */
unavailable: FieldLabel | null, pick: PickOffer | null, 
/**
 * What the reference offers to do as things stand, answered at its
 * address.
 */
actions: Array<RowAction>, } } | { "Shown": { of: SubjectKind, names: Subject | null, none: FieldLabel | null, } } | { "Operation": { action: RowAction, 
/**
 * Whether what it asks for is under way and not yet there.
 */
is_under_way: boolean, } } | { "List": { rows: Array<RowView>, 
/**
 * The field that adds a row once it is answered: a reference at
 * the list's address, which takes the subject as a row to add.
 */
add: FieldView | null, 
/**
 * What the list offers to do as things stand, answered at its
 * address.
 */
actions: Array<RowAction>, } } | { "Group": { fields: Array<FieldView>, } };

/**
 * What a field or one of its options is called. The UI has the words for
 * each under its name.
 */
export type FieldLabel = "name" | "track_travel" | "track_travel_both" | "track_travel_neither" | "marker_color" | "marker_color_any" | "marker_color_red" | "marker_color_yellow" | "marker_color_green" | "marker_color_blue" | "marker_color_cyan" | "marker_color_white" | "marker_color_black" | "block_waiting" | "block_waiting_either" | "block_waiting_never" | "block_reversing" | "speed_slow" | "speed_cruise" | "speed_fast" | "train_strategy" | "train_strategy_none" | "train_home" | "train_home_none" | "train_sensor_hub" | "train_sensor_port" | "train_motors" | "train_speeds" | "train_speed_slow" | "train_speed_cruise" | "train_speed_fast" | "train_acceleration" | "train_deceleration" | "destination_blocks" | "destination_blocks_add" | "destination_way_any" | "strategy_kind" | "strategy_kind_schedule" | "strategy_kind_random" | "strategy_dwell" | "strategy_seed" | "strategy_stops" | "strategy_destinations" | "strategy_stops_add" | "strategy_destinations_add" | "strategy_stops_add_none" | "strategy_destinations_add_all" | "strategy_stops_add_block" | "strategy_destinations_add_block" | "strategy_stops_add_block_hint" | "switch_pulse_motor_slots" | "switch_slot_pulse_motor" | "switch_slot_empty" | "switch_branch_mappings" | "switch_branch_straight" | "switch_branch_left" | "switch_branch_right" | "pulse_state_none" | "pulse_state_a" | "pulse_state_b" | "binding_hub" | "binding_port" | "binding_none" | "motor_inverted" | "pulse_motor_pulse_length" | "pulse_motor_pulse_strength" | "hub_discovered_name";

/**
 * A field of a subject as a panel shows it.
 */
export type FieldView = { 
/**
 * What the field is called, where its place does not say it.
 */
label: Label | null, address: FieldAddress, content: FieldContent, };

/**
 * Something the canvas shows that stands for one subject: its kind, with
 * what names the subject.
 */
export type Handle = { "Block": BlockID } | { "Track": TrackID } | { "Portal": TrackConnectionID } | { "Switch": SwitchID } | { "OpenEnd": DirectedTrackID } | { "Marker": TrackID } | { "Symbol": TrainID } | { "HomeRing": TrainID } | { "TrackGrip": TrackID } | { "Slot": SlotID } | { "SlotGrip": SlotID };

/**
 * The kinds of canvas handle.
 */
export type HandleKind = "Block" | "Track" | "Portal" | "Switch" | "OpenEnd" | "Marker" | "Symbol" | "HomeRing" | "TrackGrip" | "Slot" | "SlotGrip";

/**
 * A handle with its shape.
 */
export type HandleShape = { handle: Handle, shape: Shape, };

/**
 * The status of each hub, how far each download is, and what discovery
 * heard. A hub it holds nothing of is disconnected without a failure.
 */
export type HardwareMirror = { hubs: { [key in HubID]: HubStatus }, 
/**
 * The progress of the download to each hub that writes one.
 */
download_progress: { [key in HubID]: DownloadProgress }, discovery: HubDiscovery, };

/**
 * One change of hardware state.
 */
export type HardwareStateChange = { "HubStatusChanged": HubStatusChange } | { "HubDownloadProgressed": { hub: HubID, progress: DownloadProgress | null, } } | "HubDiscoveryBegan" | { "HubDiscovered": { hub_name: string, } } | "HubDiscoveryEnded";

/**
 * What a field or one of its options is called after a heading. The UI
 * has the words for each under its name, with the heading's place in them.
 */
export type HeadingLabel = "track_travel_only" | "destination_way_facing" | "block_waiting_facing" | "block_passthrough_speed";

/**
 * The two headings of a block as the user sees them: the way a train
 * points that stands there with each.
 */
export type Headings = { aligned: Compass, against: Compass, };

export type Highlight = { subject: Subject, role: HighlightRole, };

/**
 * The role a subject is drawn in: every handle of it shows the role.
 * Engaged is what the gesture under way works with, and added what the
 * preview of an edit adds to the layout.
 */
export type HighlightRole = "selected" | "hovered" | "candidate" | "engaged" | "added";

/**
 * What the pointer is doing or is at, for the UI to say in words: the one
 * thing nearest to hand, as `Back` takes it.
 */
export type Hint = { "Request": Request } | { "Carry": Pick } | "Stroke" | "Select" | { "Action": Action } | { "Subjects": Array<Subject> } | { "Handle": Handle };

/**
 * What a hint says where it has words of its own. The UI has the words for
 * each under its name.
 */
export type HintLabel = "stroke" | "select" | "carry_send" | "carry_home" | "carry_relocate" | "grip" | "slot";

/**
 * A hint as the status bar says it.
 */
export type HintWording = { "Named": HintLabel } | { "Prompt": RequestPrompt } | { "Action": Action } | { "Title": SubjectTitle } | { "HomeOf": SubjectTitle };

/**
 * Host → client. A client is sent `Opened` first, when it connects.
 */
export type HostMessage = { "Opened": Opened } | { "Renamed": string } | { "Updates": Array<SessionUpdate> } | { "SessionReply": { id: number, reply: { Ok : SessionReply } | { Err : SessionRejection }, } } | { "StoreReply": { id: number, reply: { Ok : StoreReply } | { Err : StoreRejection }, } };

/**
 * What the user asks of a hub. Valid in every mode.
 */
export type HubCommand = { "Connect": { hub: HubID, } } | { "Disconnect": { hub: HubID, } } | "DiscoverHubs";

/**
 * A hub's entry in the layout. What the hub does follows from what is bound
 * to it.
 */
export type HubData = { 
/**
 * The Bluetooth name the hub is discovered by.
 */
name: string, };

/**
 * The hubs every discovery since the layout was opened heard advertising,
 * by Bluetooth name, and whether a discovery goes on.
 */
export type HubDiscovery = { is_under_way: boolean, discovered_hub_names: Array<string>, };

/**
 * A hub became disconnected without the user asking for it.
 */
export type HubFailure = { 
/**
 * The hub state the hub was in when it failed.
 */
hub_state_when_failed: HubState, reason: HubFailureReason, };

/**
 * Why a hub became disconnected without the user asking for it.
 */
export type HubFailureReason = "FirmwareTooOld" | "HubUnfit" | "DownloadRejected" | "ProgramFailed" | "ConfigurationNotTaken" | "StatusOverdue" | "ProgramEnded" | "Unresponsive" | "ConnectionEnded";

/**
 * Numeric identifier of a hub defined in the layout. Its name, which is its
 * Bluetooth name, is stored in `HubData`.
 */
export type HubID = number;

/**
 * What a hub says of itself on connecting, as the transport read it.
 */
export type HubInfo = { 
/**
 * The firmware revision string, such as `4.1.3`.
 */
firmware: Array<number>, 
/**
 * The software revision string, which is the version of the Pybricks
 * profile, such as `1.7.0`.
 */
profile: Array<number>, 
/**
 * The hub capabilities characteristic.
 */
capabilities: Array<number>, };

/**
 * A line a hub's program printed, or a remark on the hub.
 */
export type HubLogLine = { hub: HubID, line: string, };

/**
 * How far a hub is toward being ready to drive.
 */
export type HubState = "Disconnected" | "Scanning" | "Connecting" | "Downloading" | "Starting" | "Configuring" | "Ready";

/**
 * A hub's state and, where it became disconnected unasked, why.
 */
export type HubStatus = { state: HubState, failure: HubFailure | null, };

/**
 * Hardware state changed: the hub now has this status.
 */
export type HubStatusChange = { hub: HubID, status: HubStatus, };

/**
 * Something for the UI to carry out: the interaction changes nothing but
 * itself.
 */
export type InteractionEffect = { "SendLayoutCommand": { command: LayoutCommand, select_after: SelectionAfterCommand | null, } } | { "SendControlCommand": ControlCommand } | { "RelocateTrain": { train: TrainID, block: LogicalBlockID, } } | "BeginControl" | { "SetLayoutVirtualOnly": boolean } | "EndControl" | "EmergencyStop" | { "SendHubCommand": HubCommand } | { "AskLayoutStore": LayoutStoreRequest };

/**
 * Something that reaches the interaction from outside. The pointer comes
 * as gestures the UI has recognised: it tells a tap from a drag.
 */
export type InteractionInput = { "Hover": Pointer | null } | { "Tap": Pointer } | { "DragBegin": Pointer } | { "DragMove": Pointer } | "DragEnd" | "Cancel" | "Back" | { "Run": Action } | { "PointAtAction": Action | null } | { "PointAt": Array<Subject> } | { "Preview": LayoutCommand | null } | { "Select": Selection | null } | { "Ask": Pick } | "EndRequest" | { "LayoutCommandApplied": { created_subjects: Array<Subject>, select_after: SelectionAfterCommand, } } | "Changed" | "Reset";

/**
 * What the UI shows of the interaction, derived from its state.
 */
export type InteractionView = { 
/**
 * The selection, or `None` once the layout has nothing of what it
 * names.
 */
selection: Selection | null, context: SelectionContext | null, 
/**
 * Every subject to mark on the canvas, with the role to mark it in.
 */
highlights: Array<Highlight>, 
/**
 * What the preview of an edit removes, to mark where it was.
 */
removed: Array<HandleShape>, overlay: Overlay, 
/**
 * The canvas handles that are not among the view's and carry a role:
 * the grip of the selected track, and the slots selected and pointed
 * at. Every other slot is among [`Interaction::slot_handles`].
 */
handles: Array<OrientedHandle>, 
/**
 * The request that stands.
 */
request: Request | null, 
/**
 * Why the edit pointed at cannot be previewed.
 */
refusal: LayoutCommandRefusal | null, hint: Hint | null, };

/**
 * A subject as the inventory lists it.
 */
export type InventoryRow = { subject: Subject, title: SubjectTitle, marks: Array<Mark>, 
/**
 * Whether its status has something the user should see now.
 */
needs_attention: boolean, };

/**
 * The subjects of one kind as the inventory lists them.
 */
export type InventorySection = { kind: SubjectKind, 
/**
 * The action that creates one, for a kind made from nothing. What is
 * made of tracks is created from a selection.
 */
create: Action | null, 
/**
 * Whether its rows show from the start: those of a kind made from
 * nothing do, and blocks, which are few. The rest of what the track is
 * made of is many.
 */
starts_unfolded: boolean, rows: Array<InventoryRow>, };

/**
 * What a field or an option of a choice is called: a name the UI has the
 * words for, one with a heading or a number in them, or the user's own data
 * as it is.
 */
export type Label = { "Named": FieldLabel } | { "Heading": [HeadingLabel, Compass] } | { "Numbered": [NumberedLabel, number] } | { "Verbatim": string };

/**
 * Everything the user authors: the model of the physical track, tracks,
 * connections, switches, markers and blocks, the trains, destinations and
 * strategies that run on it, and the hardware that moves it.
 *
 * All collections are ordered so that every derived structure and every
 * iteration over the layout is deterministic.
 */
export type Layout = unknown;

/**
 * A primitive change to one entry of one collection. A change carries both
 * the previous and the next value, so each has an inverse that is itself a
 * change. Layout changes are the only way the layout changes.
 */
export type LayoutChange = unknown;

/**
 * A user's intent to change the layout, as large as one gesture. The editor
 * resolves it into layout changes or rejects it. While control runs, the
 * host accepts it only when the simulation can take its changes.
 */
export type LayoutCommand = { "AddTracks": Array<TrackID> } | { "RemoveTracks": Array<TrackID> } | { "MoveTracks": { tracks: Array<TrackID>, dx: number, dy: number, } } | { "AddConnection": TrackConnectionID } | { "RemoveConnection": TrackConnectionID } | { "SetMarker": { track: TrackID, marker: MarkerData | null, } } | { "SetProhibitedDirections": { track: TrackID, directions: Array<TrackDirection>, } } | { "AddBlock": BlockData } | { "SetBlock": { block: BlockID, data: BlockData, } } | { "RemoveBlock": BlockID } | { "SetTrain": { train: TrainID, data: TrainData | null, } } | { "SetDestination": { destination: DestinationID, data: Destination | null, } } | { "SetStrategy": { strategy: StrategyID, data: Strategy | null, } } | { "SetDefaultStrategy": StrategyID | null } | { "SetSwitch": { switch: SwitchID, data: SwitchData, } } | { "SetHub": { hub: HubID, data: HubData | null, } } | { "SetPulseMotor": { pulse_motor: PulseMotorID, data: PulseMotorData | null, } } | { "Batch": Array<LayoutCommand> } | "Undo" | "Redo";

/**
 * Why a layout command is not to be had as things stand.
 */
export type LayoutCommandRefusal = { "Rejected": LayoutCommandRejection } | "ControlRuns" | "Connecting";

/**
 * Why a command was rejected. A command is rejected only when its own intent
 * cannot be met, never because of what depends on it.
 */
export type LayoutCommandRejection = unknown;

/**
 * What the host's layout store is asked for.
 */
export type LayoutStoreRequest = "Save" | "Revert";

/**
 * The layout as a renderer draws it.
 */
export type LayoutView = { tracks: Array<TrackView>, connections: Array<ConnectionView>, dead_ends: Array<DeadEnd>, portals: Array<PortalView>, blocks: Array<BlockView>, markers: Array<MarkerView>, switches: Array<SwitchView>, 
/**
 * The placed trains.
 */
trains: Array<TrainView>, 
/**
 * Every canvas handle with its shape, in handle order from the bottom:
 * what is drawn of each and what a pointer picks it by.
 */
handles: Array<HandleShape>, };

/**
 * What a train does in the block a committed leg ends in, by the driver's
 * speed rule ([`target_speed`]) and the leg queued after that one.
 */
export type LegEnd = { "Passes": TrainSpeed } | "Turns" | "Stops";

/**
 * The symbol a train will have at the end of one of its committed legs.
 */
export type LegPanel = { 
/**
 * The symbol's line, as [`TrainControl::in_panel`], for the way round
 * the train comes to be in the block.
 */
line: Array<[number, number]>, 
/**
 * The way the train faces there: its sensor will be past the marker
 * at that end the way the train travels.
 */
facing: Facing, 
/**
 * What the train does in the block once it is there.
 */
leg_end: LegEnd, };

/**
 * The layouts in a host's store and which of them is open.
 */
export type Listing = { names: Array<string>, open: string, };

/**
 * A block with travel direction and facing resolved. Used as input to pathfinding.
 */
export type LogicalBlockID = { block: BlockID, direction: BlockDirection, facing: Facing, };

/**
 * A short flag that says of a subject what its title does not. Derived,
 * never stored. The UI has the words for each under its name.
 */
export type Mark = "train_not_placed" | "strategy_default";

/**
 * Color of a physical marker tile. Used by the train's color sensor for
 * detection and validation. `None` acts as a wildcard (any color matches).
 */
export type MarkerColor = "None" | "Red" | "Yellow" | "Green" | "Blue" | "Cyan" | "White" | "Black";

/**
 * Layout data for a marker. A marker is identified by the track it sits on.
 */
export type MarkerData = { color: MarkerColor, };

/**
 * Driver → simulation: the train passed the next marker of its front leg.
 * The sole driver-to-simulation signal.
 */
export type MarkerHit = unknown;

/**
 * A marker hit the simulation cannot account for: a safety fault.
 */
export type MarkerHitError = unknown;

/**
 * How the sensor recognizes a marker: a sample shows one when its chroma,
 * saturation times value, reaches the threshold and its hue is within the
 * window of a colour's hue.
 */
export type MarkerRecognition = { 
/**
 * Of 10000.
 */
chroma_threshold: number, 
/**
 * In degrees to either side.
 */
hue_window: number, 
/**
 * The colours the sensor tells, each with its hue in degrees.
 */
colors: Array<[MarkerColor, number]>, };

/**
 * A marker as a renderer draws it, at its track's centre.
 */
export type MarkerView = { track: TrackID, position: [number, number], color: MarkerColor, };

/**
 * Something that happened which the user should know about. It says what it
 * is about and leaves the wording to the UI, and it stands until the user
 * dismisses it or what it is about is gone.
 */
export type Notice = { "TrainDisplaced": { train: TrainID, block: LogicalBlockID, } } | { "DestinationUnreachable": { train: TrainID, destination: DestinationID, } } | { "StrategyFailed": { train: TrainID, } } | { "EmergencyStop": { cause: EmergencyStopCause, } } | { "TrainPositionUnverified": { train: TrainID, } };

/**
 * What a row is called after its number among the rows. The UI has the
 * words for each under its name, with the number's place in them.
 */
export type NumberedLabel = "train_motor_title";

/**
 * A layout a host opened: its name in the layout store and where it stands.
 */
export type Opened = { name: string, snapshot: SessionSnapshot, };

/**
 * A handle with its shape and the direction of the line it lies along, for
 * a renderer to draw it by.
 */
export type OrientedHandle = { handle: Handle, shape: Shape, along: [number, number], };

/**
 * Feedback of a gesture or a request that stands for no subject.
 */
export type Overlay = { 
/**
 * The ways on from where a stroke is.
 */
guides?: StrokeGuides | null, 
/**
 * The box of a box selection.
 */
box?: [[number, number], [number, number]] | null, link?: CarryLink | null, };

/**
 * Where each train stands, the state of each pulse motor, the notices about the
 * table that stand and whether the layout is virtual only. A cache: a
 * record that no longer fits the layout is ignored when control begins.
 */
export type PersistentState = unknown;

/**
 * A request for a handle: what is asked, which says what a chosen handle
 * gives.
 */
export type Pick = { "Relocate": { train: TrainID, } } | { "Put": { train: TrainID, } } | { "Send": { train: TrainID, } } | { "Home": { train: TrainID, } } | { "Portal": { from: DirectedTrackID, } } | { "DestinationBlock": { destination: DestinationID, } } | { "StrategyStop": { strategy: StrategyID, } };

/**
 * The pick request that sets a reference on the canvas.
 */
export type PickOffer = { pick: Pick, 
/**
 * What the control that starts it is called, where the pick is not of
 * the kind of subject the field names.
 */
label: FieldLabel | null, 
/**
 * What the pick does, where its label cannot say all of it.
 */
hint: FieldLabel | null, };

/**
 * A request for a place: how many cells east and north of where it is the
 * pointer carries what is moved.
 */
export type Place = { "MoveTracks": { tracks: Array<TrackID>, whole: boolean, } };

/**
 * Where the pointer is, in layout coordinates, and how far off a handle it
 * still reaches it.
 */
export type Pointer = { point: [number, number], tolerance: number, layer: number, };

/**
 * A port of a hub, by its letter.
 */
export type Port = "A" | "B" | "C" | "D" | "E" | "F";

/**
 * A portal as a renderer draws it: at each of the two track ends it joins,
 * rail from the track's centre along the chord to where the portal's part
 * lies.
 */
export type PortalView = { id: TrackConnectionID, rails: [[[number, number], [number, number]], [[number, number], [number, number]]], };

/**
 * What a request asks. The UI has the words for each under its name.
 */
export type PromptLabel = "track_move" | "portal_add" | "destination_blocks_add" | "strategy_stops_add";

/**
 * A pulse motor's entry in the layout: a motor beside the track that is
 * powered briefly to throw something over. Which of its two states it is in
 * is control state.
 */
export type PulseMotorData = { name: string, binding: Binding | null, 
/**
 * Whether the motor is mounted the other way round, which swaps its two
 * states. No switch entry's mapping changes with it.
 */
inverted: boolean, pulse_length: { secs: number, nanos: number }, 
/**
 * The duty of a pulse, in percent.
 */
pulse_strength: number, };

/**
 * A field of a pulse motor.
 */
export type PulseMotorField = "Hub" | "Port" | "Inverted" | "PulseLength" | "PulseStrength";

/**
 * Numeric identifier of a pulse motor defined in the layout.
 */
export type PulseMotorID = number;

/**
 * One of the two states of a pulse motor.
 */
export type PulseState = "A" | "B";

/**
 * A subject a reference field can name.
 */
export type ReferenceCandidate = { subject: Subject, 
/**
 * Why the field cannot name it as things stand, or `None`.
 */
refusal: LayoutCommandRefusal | null, };

/**
 * A subject one relation away from another, with what it is to that one.
 */
export type Related = { relation: Relation, subject: Subject, };

/**
 * What a related subject is to the subject it is related to. Every relation
 * has an inverse, which the first subject is to the related one.
 */
export type Relation = "Structure" | "Home" | "HomeOf" | "Follows" | "FollowedBy" | "Names" | "NamedBy" | "Stop" | "StopOf" | "BoundTo" | "Binds" | "Moves" | "MovedBy";

/**
 * An action asking for one more choice on the canvas.
 */
export type Request = { "Pick": Pick } | { "Place": Place };

/**
 * What a request asks, as a panel or the status bar says it.
 */
export type RequestPrompt = { "Named": PromptLabel } | { "ForTrain": [TrainPromptLabel, SubjectTitle] };

/**
 * Something a row, a list or a reference offers to do besides setting its
 * fields. The UI has the words for it under its name.
 */
export type RowAction = "pulse_motor_create" | "train_motor_add" | "hub_create" | "switch_pulse_motor_slots_create" | "switch_pulse_motor_slot_add" | "hubs_discover";

/**
 * A row of a list field.
 */
export type RowView = { address: FieldAddress, 
/**
 * What the row is called, where its fields do not say it.
 */
title: Label | null, fields: Array<FieldView>, 
/**
 * Whether the row can be taken out of its list.
 */
removable: boolean, 
/**
 * Whether it can change places with the row before it, and with the
 * one after.
 */
movable_up: boolean, movable_down: boolean, 
/**
 * What the row offers to do as things stand.
 */
actions: Array<RowAction>, };

/**
 * Whether a run drives the hardware the layout binds.
 */
export type RunKind = "Real" | "Virtual";

/**
 * What the user has chosen to inspect or act on.
 */
export type Selection = { "Subject": Subject } | { "Tracks": Array<TrackID> };

/**
 * What is selected once a layout command is applied.
 */
export type SelectionAfterCommand = { "Select": Selection } | { "FirstCreatedOfKind": SubjectKind } | { "MovedTracks": { whole: boolean, } };

/**
 * What a selection means in the layout.
 */
export type SelectionContext = { 
/**
 * The subjects the selection covers: a selected subject itself, or for
 * a set of tracks those tracks, the markers and switches on them, and
 * every block whose whole section lies in the set. Nothing the layout
 * does not have.
 */
covered: Array<Subject>, 
/**
 * The section a selected set of tracks forms, if it is one chain of
 * connected tracks.
 */
section: Array<DirectedTrackID> | null, 
/**
 * The subjects one relation away from a covered one, each with what it
 * is to the covered subject, grouped by that.
 */
related: Array<Related>, };

/**
 * Something that reaches the session from outside. Every input carries the
 * current time beside it.
 */
export type SessionInput = { "LayoutCommand": LayoutCommand } | { "ControlCommand": ControlCommand } | "BeginControl" | { "SetLayoutVirtualOnly": boolean } | "EndControl" | "EmergencyStop" | { "DismissNotice": { notice: Notice, } } | { "HubCommand": HubCommand } | { "Transport": TransportEvent } | { "RelocateTrain": { train: TrainID, block: LogicalBlockID, } } | { "MarkerHit": MarkerHit } | "AdvanceTime";

/**
 * The mode the application is in.
 */
export type SessionMode = "Edit" | "Connecting" | { "Control": { run: RunKind, 
/**
 * Whether the command that ends control was given while a train
 * that a hub drives was moving: the trains have been told to
 * stop, and control ends by itself once those trains stand.
 */
ends_once_trains_stand: boolean, } };

/**
 * What one input produced.
 */
export type SessionOutcome = { 
/**
 * For every client, in order. Time that passed before the input was
 * handled may have produced updates even where the input is rejected.
 */
updates: Array<SessionUpdate>, 
/**
 * For the sender of the input.
 */
reply: { Ok : SessionReply } | { Err : SessionRejection }, 
/**
 * The next time at which something happens without an input: a virtual
 * train passes a marker, a deadline of the simulation falls or the
 * hardware component has something to do. The host calls back with
 * `AdvanceTime` then, or sooner.
 */
wake_at: Time | null, 
/**
 * For the host's transport to carry out, in order.
 */
transport_requests: Array<TransportRequest>, 
/**
 * The Bluetooth names of the hubs a download completed to, for the
 * host's record.
 */
downloaded_hub_names: Array<string>, hub_log_lines: Array<HubLogLine>, 
/**
 * Whether persistent state differs from what it was before the input:
 * the host's cue to write it.
 */
persistent_state_changed: boolean, 
/**
 * Marker hits from virtual drivers that the simulation could not
 * account for. Always a defect in the core.
 */
virtual_marker_hit_errors: Array<MarkerHitError>, };

/**
 * Why an input was not carried out. Nothing it asked for has happened.
 */
export type SessionRejection = unknown;

/**
 * What the sender of an accepted input is answered with.
 */
export type SessionReply = "Done" | { "LayoutEdited": EditResponse };

/**
 * The layout, whether it has unsaved changes and, in control mode, the
 * control state: what a client that connects starts from.
 */
export type SessionSnapshot = { layout: Layout, 
/**
 * Whether the layout differs from what was last saved.
 */
has_unsaved_changes: boolean, mode: SessionMode, hardware_state: HardwareMirror, 
/**
 * Whether the host has a transport: without one it rejects hub commands
 * and every run is a virtual one.
 */
has_transport: boolean, control_state: SimulationState | null, 
/**
 * Persistent state: in edit mode, where the trains stand and how the
 * switches are set.
 */
persistent_state: PersistentState, };

/**
 * One step of what every holder of the mirrors has to follow, in order.
 */
export type SessionUpdate = { "LayoutChanges": Array<LayoutChange> } | { "StateEvents": Array<StateEvent> } | { "HardwareStateChanged": HardwareStateChange } | "ConnectingBegan" | "ConnectingEnded" | { "ControlEndsOnceTrainsStand": boolean } | { "ControlBegan": { run: RunKind, state: SimulationState, } } | "ControlEnded" | { "PersistentStateChanged": PersistentState };

/**
 * The area a handle takes on the canvas, in layout coordinates: what is
 * drawn of it and what a pointer picks it by.
 */
export type Shape = { parts: Array<ShapePart>, };

/**
 * One piece of a shape, on one layer.
 */
export type ShapePart = { "Band": { layer: number, line: Array<[number, number]>, half_width: number, } } | { "Disc": { layer: number, centre: [number, number], radius: number, } };

/**
 * Control state: the positions and leg queues of the placed trains, the
 * lock table, the pulse motor states, where each train is going, how its
 * strategy runs and the notices that stand. Which
 * trains exist, and which strategy each is assigned, is the layout's
 * business.
 */
export type SimulationState = unknown;

/**
 * A slot: the middle of the side a cell shares with a neighbour. Normalized
 * to the north or east side of its cell, so one slot has one identity.
 */
export type SlotID = { cell: CellID, side: Cardinal, };

/**
 * A train's speed configuration: what the speed names mean on its motors.
 */
export type SpeedConfiguration = { 
/**
 * The duty of each speed, in percent.
 */
slow: number, cruise: number, fast: number, 
/**
 * How fast the duty rises, and falls to a slower speed, in percent per
 * second. Zero takes a change at once. A train that is to stand does so
 * at once whatever these are.
 */
acceleration: number, deceleration: number, };

/**
 * A part of a train's speed configuration.
 */
export type SpeedPart = "Slow" | "Cruise" | "Fast" | "Acceleration" | "Deceleration";

/**
 * A train's symbol as it would lie in the panel of the block it is dragged
 * to: a line from the sensor toward the train's rear. The sensor shows over
 * a marker, which says the way round the train arrives, and not over a
 * block, which leaves that open.
 */
export type Stands = { line: Array<[number, number]>, sensor: boolean, };

export type StateEvent = unknown;

/**
 * What a slot of a subject's status is the state of. The UI has the words
 * for each under its name.
 */
export type StatusLabel = "block_occupancy" | "switch_position" | "train_leg" | "train_plan" | "train_strategy" | "hub_state" | "hub_failure" | "pulse_motor_state" | "pulse_motor_hold";

/**
 * A part of a status slot.
 */
export type StatusPart = { "Word": StatusWord } | { "Subject": Subject } | { "Heading": Compass } | { "Turn": Turn } | { "HubState": HubState } | { "HubFailure": HubFailure } | { "PulseState": PulseState } | { "Progress": { done: number, total: number, } };

/**
 * One piece of a subject's status: what it is the state of, and that
 * state. Each slot says one thing whatever the others say.
 */
export type StatusSlot = { label: StatusLabel, 
/**
 * Whether it is something the user should see now, such as a hub's
 * failure.
 */
needs_attention: boolean, parts: Array<StatusPart>, };

/**
 * A state as a status slot says it. The UI has the words for each under
 * its name.
 */
export type StatusWord = "block_free" | "block_held" | "switch_no_position" | "train_standing" | "train_driving" | "train_bound" | "train_unbound" | "train_strategy_none" | "strategy_running" | "strategy_paused" | "strategy_failed" | "strategy_dwelling" | "pulse_motor_unknown" | "pulse_motor_free" | "pulse_motor_held";

/**
 * Why a store request was not carried out.
 */
export type StoreRejection = "NotInEditMode" | { "Missing": { name: string, } } | "Unnamed" | "NameTooLong" | { "Taken": { name: string, } } | { "NotOpened": { name: string, reason: string, } } | { "NotImported": { reason: string, } } | { "StoreFailed": { reason: string, } };

export type StoreReply = "Done" | { "Listing": Listing } | { "Named": string } | { "Document": string };

/**
 * Something a client asks of the layout store.
 */
export type StoreRequest = "Layouts" | { "Open": { name: string, } } | { "Create": { name: string, } } | { "Rename": { name: string, to: string, } } | { "Remove": { name: string, } } | "Save" | "Revert" | { "ExportLayout": { name: string, } } | { "ImportLayout": { name: string, document: string, } };

/**
 * A strategy as the user defines it. How it runs is simulation state.
 */
export type Strategy = { name: string, policy: StrategyPolicy, };

/**
 * A field of a strategy.
 */
export type StrategyField = "Kind" | "Dwell" | "Seed" | "Stops";

/**
 * Numeric identifier of a strategy defined in the layout.
 */
export type StrategyID = number;

/**
 * The kinds of policy a strategy can have.
 */
export type StrategyKind = "Schedule" | "Random";

/**
 * What a strategy does. Either policy names the layout destinations it
 * assigns and dwells between them.
 */
export type StrategyPolicy = { "Schedule": { destinations: Array<DestinationID>, dwell: { secs: number, nanos: number }, } } | { "Random": { destinations: Array<DestinationID>, dwell: { secs: number, nanos: number }, seed: number, } };

/**
 * Whether the strategy a train follows assigns destinations.
 */
export type StrategyStatus = "Paused" | "Running" | "Failed";

/**
 * The slot a drawing gesture crossed into the cell its pointer is in.
 */
export type StrokeEntry = { slot: SlotID, position: [number, number], 
/**
 * The direction the gesture goes on in from the slot: across its side,
 * into the cell the pointer is in.
 */
toward: [number, number], };

/**
 * A slot whose crossing takes a drawing gesture on.
 */
export type StrokeExit = { slot: SlotID, position: [number, number], 
/**
 * The direction the pointer crosses the slot's side in, out of its cell.
 */
toward: [number, number], 
/**
 * How near the pointer is to crossing, and so to laying the track from
 * the slot it entered by to this one: how far across the cell toward
 * this side it is, from nothing on the side opposite to one on the side
 * itself. Always nothing in the cell a gesture starts in, which gets no
 * track.
 */
progress: number, };

/**
 * Where a drawing gesture is and what it can do next from the cell the
 * pointer is in, for a renderer to hint at.
 */
export type StrokeGuides = { 
/**
 * The slot the cell was entered by, if it was entered by one.
 */
entered: StrokeEntry | null, 
/**
 * The ways on: all of the cell's slots but the one entered by.
 */
exits: Array<StrokeExit>, };

/**
 * Something of the layout the user can select and act on, named by its
 * layout ID.
 */
export type Subject = { "Block": BlockID } | { "Track": TrackID } | { "Connection": TrackConnectionID } | { "Switch": SwitchID } | { "OpenEnd": DirectedTrackID } | { "Marker": TrackID } | { "Train": TrainID } | { "Destination": DestinationID } | { "Strategy": StrategyID } | { "Hub": HubID } | { "PulseMotor": PulseMotorID } | { "Slot": SlotID };

/**
 * What a panel shows of a subject besides its title and its fields: its
 * status and the actions offered for it. The inspector shows it of the
 * selected subject and the inventory of each subject it lists.
 */
export type SubjectCard = { subject: Subject, status: Array<StatusSlot>, offers: Array<ActionOffer>, };

/**
 * What a panel says of a subject besides its fields.
 */
export type SubjectDescription = { title: SubjectTitle, marks: Array<Mark>, status: Array<StatusSlot>, };

/**
 * The kinds of subject.
 */
export type SubjectKind = "Block" | "Track" | "Connection" | "Switch" | "OpenEnd" | "Marker" | "Train" | "Destination" | "Strategy" | "Hub" | "PulseMotor" | "Slot";

/**
 * What a subject is called, wherever one is named: its name, or for one of
 * a kind without names its kind and its ID as it reads.
 */
export type SubjectTitle = { "Named": string } | { "Unnamed": { kind: SubjectKind, id: string, } };

/**
 * A switch in control mode: its branches and the one it is set to, if it
 * has a position.
 */
export type SwitchControl = { id: SwitchID, branches: Array<TrackConnectionID>, position: TrackConnectionID | null, 
/**
 * Where the branch it is set to leads.
 */
turn: Turn | null, 
/**
 * The train a committed leg of which holds a pulse motor of the
 * switch, which keeps it as it is set.
 */
held_by: TrainID | null, };

/**
 * A switch's configuration in the layout: the slots for the pulse motors
 * that move it and the states they are in for each branch. A switch is
 * identified by the track end its branches leave from and exists exactly
 * while that end has several connections; which branch it is set to
 * follows from the states of its pulse motors, which are control state.
 *
 * A switch with two branches needs one slot and one with three needs two,
 * but the entry may fall short of its switch: a branch without a mapping
 * cannot be set, and neither can a switch with an empty slot.
 */
export type SwitchData = { 
/**
 * The slots for the pulse motors that move the switch, in the order
 * the mappings give their states. A slot is empty until a pulse motor
 * is put in it. A pulse motor is in one slot of a switch at most, and
 * may be in slots of several switches.
 */
pulse_motor_slots: Array<PulseMotorID | null>, 
/**
 * At most one mapping for each branch, ordered by branch, and none
 * while the entry has no slot.
 */
branch_mappings: Array<BranchMapping>, };

/**
 * Identifies a switch by the track end its branches leave from: the track
 * directed toward that end. Serializes as a string, `<track>><cardinal>`,
 * so it can key a map.
 */
export type SwitchID = string;

/**
 * A switch as a renderer draws it.
 */
export type SwitchView = { id: SwitchID, 
/**
 * A short line along the branch the switch is set to. `None` while the
 * switch has no position.
 */
position_line: Array<[number, number]> | null, 
/**
 * A line along each branch, all from one base: the ways the switch can
 * be set.
 */
branch_lines: Array<Array<[number, number]>>, };

/**
 * An instant in milliseconds since an epoch the host chooses. The core only
 * ever compares instants and adds durations to them.
 */
export type Time = number;

/**
 * Identifies a physical connection between two tracks at a shared cell edge.
 * Both directed tracks point toward each other across the shared edge.
 * Normalized: track_a < track_b to avoid duplicate connections.
 */
export type TrackConnectionID = { track_a: DirectedTrackID, track_b: DirectedTrackID, };

export type TrackDirection = "First" | "Last";

/**
 * Identifies a track segment by its grid cell and orientation.
 */
export type TrackID = string;

/**
 * Which ways trains may travel along a track.
 */
export type TrackTravel = "Both" | { "Only": TrackDirection } | "Neither";

/**
 * A track as a renderer draws it.
 */
export type TrackView = { id: TrackID, centre: [number, number], 
/**
 * The two ends of the chord.
 */
ends: [[number, number], [number, number]], 
/**
 * The directions no train travels along the track: `First` is toward
 * the first of `ends`, `Last` toward the second.
 */
prohibited_directions: Array<TrackDirection>, 
/**
 * The way a train points that travels along the track in each
 * direction, along the chord: `First` and then `Last`.
 */
headings: [Compass, Compass], };

/**
 * A placed train in control mode. Rails are lines along the track, one or
 * several where a portal leaves a gap.
 */
export type TrainControl = { id: TrainID, name: string, 
/**
 * The block the train last fully entered.
 */
position: LogicalBlockID, 
/**
 * Whether the train is executing a leg.
 */
driving: boolean, 
/**
 * The block the leg a driving train is on ends in, the way round the
 * train comes to be there.
 */
leg_to: LogicalBlockID | null, 
/**
 * The speed a driving train's driver aims for, along
 * [`TrainControl::heading`]: its [`target_speed`] as the train's legs
 * and progress give it, not a measurement.
 */
speed: TrainSpeed | null, 
/**
 * Every connection between two tracks the train holds, however the
 * switches are set.
 */
held: Array<TrackConnectionID>, 
/**
 * The stretch of rail the train is in, as its connections in the order
 * the train passes them: the whole section of its block
 * while it stands, and while it drives the rail up to the marker whose
 * hit comes next, from the marker before that one on the rail of its
 * leg: the marker its sensor passed last. A train that turns around
 * awaits that marker again: its stretch reaches from it to the next
 * marker of the block on the side the train's body is on, or to the
 * block's end. It is what the train's legs and its progress say,
 * however the switches are set.
 */
stretch: Array<TrackConnectionID>, 
/**
 * The marker the train's sensor passed last: the one it stopped past
 * while it stands.
 */
passed: [number, number] | null, 
/**
 * The train's sensor as it is marked: a little past that marker the
 * way the train travels. A standing train's is there; a driving
 * train's is somewhere between that marker and the one it awaits.
 */
sensor: [number, number] | null, 
/**
 * The marker whose hit a driving train awaits next.
 */
awaited: [number, number] | null, 
/**
 * Which way round a driving train travels: forward with its sensor
 * leading, backward with it trailing. One that turns around travels
 * the way it will face once it has.
 */
travels: Facing | null, 
/**
 * The way a driving train goes: the rail of its committed legs from
 * the last marker it passed, and before that the leg it is on as far
 * back as the train still holds every track. One line for each connection,
 * from track centre to track centre, in travel order. Rail the legs
 * pass twice, as out and back round a reversal loop, is in it twice,
 * once each way. A portal has no line.
 */
route: Array<Array<[number, number]>>, 
/**
 * How many of the route's lines lie behind the stretch the train is
 * in.
 */
route_behind: number, 
/**
 * How many of the route's lines lie before the end of that stretch:
 * those behind it and its own. A train that turns around has the
 * stretch in its route the way it leaves by.
 */
route_awaited: number, 
/**
 * The blocks the train's plan leads to, if it has one, each with the
 * heading it is to be reached with or `None` for any way round.
 */
destination: { [key in BlockID]: BlockDirection | null } | null, 
/**
 * The destination of the layout that plan serves, where it serves one:
 * a train sent somewhere directly has none.
 */
destination_source: DestinationID | null, 
/**
 * The train's places in the panels of those blocks: in each the end
 * its sensor is to stop at, or both ends where either will do. Trains
 * heading for the same place of a block have the same point.
 */
goals: Array<[number, number]>, 
/**
 * The train's symbol in the panel of the block it is in: a line along
 * the middle of the panel, from the train's sensor toward its rear. The
 * sensor is toward the end of the block it stopped at, or would have.
 * Empty where the block has no panel.
 */
in_panel: Array<[number, number]>, 
/**
 * The symbols a driving train will have along its committed legs, one
 * in the panel of each block a leg ends in, in the order the train
 * comes to them. None for a standing train, for a block with no panel
 * or for the block the train is in, and one for a block the legs end
 * in more than once: the first. The train is pointed at by each as by
 * its own.
 */
leg_panels: Array<LegPanel>, 
/**
 * Whether the train follows a strategy: its own or the layout's default.
 */
has_strategy: boolean, 
/**
 * Whether that strategy runs, is paused or has failed.
 */
strategy_status: StrategyStatus, 
/**
 * Until when the train dwells before its strategy sends it on.
 */
dwells_until: Time | null, };

/**
 * A train's definition in the layout: its name, the strategy assigned to
 * it, if any, its home block, if any, and the hardware that drives it. A
 * train is placed exactly while it has a home block. Where it stands and
 * what it drives are simulation state.
 */
export type TrainData = { name: string, strategy: StrategyID | null, 
/**
 * The block the train stands in, and the travel direction it has
 * there, when nothing else is known about where it is; it stands there
 * facing forward. No two trains have their home in the same block.
 */
home: DirectedBlockID | null, hardware: TrainHardware, };

/**
 * A field of a train.
 */
export type TrainField = "Strategy" | "Home" | "SensorHub" | "SensorPort" | "Motors" | "Speeds" | { "Speed": SpeedPart };

/**
 * The hardware of a train: its motors and what the speed names mean on
 * them, and its sensor and how it recognizes a marker. See "Hubs and what
 * they drive" in `docs/design/layout.md`.
 */
export type TrainHardware = { motors: Array<TrainMotor>, speed_configuration: SpeedConfiguration, 
/**
 * Where the train's one sensor is plugged in. The hub it names is the
 * train's pilot hub and carries parts of this train only.
 */
sensor_binding: Binding | null, marker_recognition: MarkerRecognition, };

/**
 * Numeric train identifier. Human-readable name is stored in `TrainData`.
 */
export type TrainID = number;

/**
 * One motor of a train.
 */
export type TrainMotor = { binding: Binding | null, 
/**
 * Whether the motor is mounted so that it turns the other way round.
 */
inverted: boolean, };

/**
 * A motor of a train as a row, or a field of it.
 */
export type TrainMotorField = "Row" | "Hub" | "Port" | "Inverted";

/**
 * What a request asks about a train. The UI has the words for each under
 * its name, with the train's place in them.
 */
export type TrainPromptLabel = "train_relocate" | "train_send" | "train_home";

/**
 * Discrete speed level for trains.
 */
export type TrainSpeed = "Slow" | "Cruise" | "Fast";

/**
 * A placed train as a renderer draws it, standing in its home block.
 */
export type TrainView = { id: TrainID, name: string, home: DirectedBlockID, 
/**
 * The centreline of the body along the rail, from its leading end to
 * its trailing end. The sensor is at the leading end, just past the
 * home block's canonical enter marker.
 */
body: Array<[number, number]>, };

/**
 * Transport → hardware component.
 */
export type TransportEvent = { "Found": { hub: string, } } | { "Connected": { hub: string, info: HubInfo, } } | { "WriteAccepted": { hub: string, } } | { "WriteRejected": { hub: string, } } | { "Notification": { hub: string, bytes: Array<number>, } } | { "Disconnected": { hub: string, } } | { "Discovered": { hub: string, } };

/**
 * Hardware component → transport. A hub is named by its Bluetooth name.
 */
export type TransportRequest = { "Find": { hub: string, } } | { "StopFinding": { hub: string, } } | { "Connect": { hub: string, } } | { "Write": { hub: string, bytes: Array<number>, } } | { "Disconnect": { hub: string, } } | "Discover" | "StopDiscovering";

/**
 * Where a branch of a switch leads from the shared slot: what the branch is
 * named by. See "Switches" in `docs/design/layout.md`.
 */
export type Turn = "Straight" | "Left" | "Right";
