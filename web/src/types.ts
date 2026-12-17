// The core's values as they cross the wasm boundary or the socket, written
// by hand for what the UI touches so far. Ids are opaque strings; changes and
// rejections are passed on and shown, never taken apart.

export type TrackID = string;
export type BlockID = string;
export type TrainID = number;
export type DestinationID = number;
export type StrategyID = number;
/** A track with the end it heads toward; only its track is read here. */
export type DirectedTrackID = { track: TrackID; direction: string };
export type Point = [number, number];
export type CellID = { x: number; y: number; l: number };
export type SlotID = { cell: CellID; side: string };
/** Two track ends joined, each directed toward the other. */
export type TrackConnectionID = {
  track_a: DirectedTrackID;
  track_b: DirectedTrackID;
};
export type StrokeGuides = {
  exits: { at: Point; toward: Point; progress: number }[];
};

export type Layout = unknown;
export type LayoutChange = unknown;
export type Rejection = unknown;

export type LayoutCommand =
  | { AddTracks: TrackID[] }
  | { RemoveTracks: TrackID[] }
  | { MoveTracks: { tracks: TrackID[]; dx: number; dy: number } }
  | { AddConnection: TrackConnectionID }
  | { RemoveConnection: TrackConnectionID }
  | { SetMarker: { track: TrackID; marker: MarkerData | null } }
  | { AddBlock: BlockData }
  | { SetBlock: { block: BlockID; data: BlockData } }
  | { RemoveBlock: BlockID }
  | { SetTrain: { train: TrainID; data: TrainData | null } }
  | { SetDestination: { destination: DestinationID; data: Destination | null } }
  | { SetStrategy: { strategy: StrategyID; data: Strategy | null } }
  | { SetDefaultStrategy: StrategyID | null }
  | { Batch: LayoutCommand[] }
  | "Undo"
  | "Redo";

export type MarkerData = { color: string };
export type DirectedBlockConfig = { passthrough_speed: string | null };
export type BlockData = {
  name: string;
  section: DirectedTrackID[];
  aligned: DirectedBlockConfig;
  against: DirectedBlockConfig;
  /** The headings a train never waits in the block with. */
  passthrough_only: BlockDirection[];
  /** No train reverses in the block. */
  non_reversible: boolean;
};

/** A way through a block: with its section or against it. */
export type BlockDirection = "Aligned" | "Against";

/** A block with a travel direction: a train's home. */
export type DirectedBlockID = {
  block: BlockID;
  direction: BlockDirection;
};
export type TrainData = {
  name: string;
  strategy: number | null;
  home: DirectedBlockID | null;
};

/** A length of time, as the core writes it. */
export type Duration = { secs: number; nanos: number };

/** What a strategy does: the destinations it assigns and how. */
export type Policy =
  | { Schedule: { destinations: DestinationID[]; dwell: Duration } }
  | { Random: { destinations: DestinationID[]; dwell: Duration; seed: number } };
export type Strategy = { name: string; policy: Policy };

/**
 * What the layout defines beside the track, each kind by id. The keys of a
 * map are the ids as strings.
 */
export type Definitions = {
  blocks: Record<BlockID, BlockData>;
  markers: Record<TrackID, MarkerData>;
  trains: Record<string, TrainData>;
  destinations: Record<string, Destination>;
  strategies: Record<string, Strategy>;
  default_strategy: StrategyID | null;
};

export type Result<T, E> = { Ok: T } | { Err: E };

export type EditResponse = {
  changes: LayoutChange[];
  /** The subjects the changes created, for a selection to move to. */
  created: Subject[];
  can_undo: boolean;
  can_redo: boolean;
  dirty: boolean;
};

export type ConnectionShape = {
  from: Point;
  corner: Point;
  to: Point;
  radius: number;
};

export type LayoutView = {
  tracks: { id: TrackID; centre: Point; ends: [Point, Point] }[];
  connections: { id: TrackConnectionID; shape: ConnectionShape | null; set: boolean }[];
  dead_ends: { track: TrackID; slot: SlotID; from: Point; to: Point }[];
  /**
   * The portals, each with the rail at the two track ends it joins: from
   * the track's centre to where the portal's part lies.
   */
  portals: { id: TrackConnectionID; rails: [[Point, Point], [Point, Point]] }[];
  blocks: {
    id: BlockID;
    name: string;
    tracks: TrackID[];
    rail: ConnectionShape[];
    /**
     * The centreline of the block's panel, beside the middle of its rail the
     * way its section runs: where the trains that have to do with the block
     * show.
     */
    panel: Point[] | null;
    /**
     * Where the symbol of a train in the block lies: the middle of the
     * panel's centreline, the way the panel runs. A train whose sensor stops
     * at the first track of the section has its sensor at the start of the
     * line, one whose sensor stops at the last at its end.
     */
    symbol: Point[] | null;
    /** The way a train points that stands in the block with each heading. */
    headings: { aligned: Compass; against: Compass } | null;
  }[];
  markers: { track: TrackID; at: Point; color: string }[];
  /**
   * The placed trains, each standing in its home block. A body runs along
   * the rail from the train's leading end, where its sensor is, just past
   * the block's enter marker, to its trailing end.
   */
  trains: { id: TrainID; name: string; home: DirectedBlockID; body: Point[] }[];
  /** Every canvas handle with its shape, in handle order from the bottom. */
  handles: HandleShape[];
};

export type SwitchID = string;

/** One of the eight ways a chord of a track can point. */
export type Compass = "N" | "NE" | "E" | "SE" | "S" | "SW" | "W" | "NW";

/**
 * Something of the layout the user can select and act on, named by its
 * layout id. A connection is a subject while it is a portal; an open end is
 * a directed track with no connection at the end it heads toward; a marker
 * is named by its track.
 */
export type Subject =
  | { Block: BlockID }
  | { Track: TrackID }
  | { Connection: TrackConnectionID }
  | { Switch: SwitchID }
  | { OpenEnd: DirectedTrackID }
  | { Marker: TrackID }
  | { Train: TrainID }
  | { Destination: DestinationID }
  | { Strategy: StrategyID }
  /** A cell of the grid, with or without track: where track is laid from. */
  | { Cell: CellID };

/**
 * Something the canvas shows that stands for one subject: its kind, with
 * what names the subject. A train has two: its symbol, where it is, and its
 * home ring. A grip shows for what is selected: one for a track, and for a
 * cell one on the slot at each of its sides.
 */
export type Handle =
  | { Block: BlockID }
  | { Track: TrackID }
  | { Portal: TrackConnectionID }
  | { Switch: SwitchID }
  | { OpenEnd: DirectedTrackID }
  | { Marker: TrackID }
  | { Symbol: TrainID }
  | { HomeRing: TrainID }
  | { TrackGrip: TrackID }
  | { SlotGrip: [CellID, string] };

/** One piece of a shape, on one layer. */
export type Part =
  | { Band: { layer: number; line: Point[]; half_width: number } }
  | { Disc: { layer: number; centre: Point; radius: number } };

/** The area a handle takes on the canvas, in layout coordinates. */
export type Shape = { parts: Part[] };

export type HandleShape = { handle: Handle; shape: Shape };

/** What the user has chosen to inspect or act on. */
export type Selection = { Subject: Subject } | { Tracks: TrackID[] };

/** What a selection means in the layout. */
export type SelectionContext = {
  /** The subjects the selection covers; nothing the layout lacks. */
  covered: Subject[];
  /** The section a selected set of tracks forms, if it is one chain. */
  section: DirectedTrackID[] | null;
  /**
   * The subjects one relation away from a covered one, each with what it is
   * to the covered subject, in the order of `Relation`.
   */
  related: Related[];
};

/**
 * What a related subject is to the subject it is related to. Structure is
 * part of how the track is put together; each of the rest comes with its
 * inverse, which the first subject is to the related one.
 */
export type Relation =
  | "Structure"
  | "Home"
  | "HomeOf"
  | "Follows"
  | "FollowedBy"
  | "Names"
  | "NamedBy"
  | "Stop"
  | "StopOf";

/** A subject one relation away from another, with what it is to that one. */
export type Related = { relation: Relation; subject: Subject };

/** A block with a travel direction and a facing: where a train stands. */
export type LogicalBlockID = {
  block: BlockID;
  direction: "Aligned" | "Against";
  facing: "Forward" | "Backward";
};

/**
 * A target a train is sent to: any one of a set of blocks, each reached with
 * a heading, the direction a train standing there would travel facing
 * forward, or with `null` any way round.
 */
export type Destination = {
  name: string;
  blocks: Record<BlockID, BlockDirection | null>;
};

/** Something that happened which the user should know about. */
export type Notice =
  | { Displaced: { train: TrainID; block: LogicalBlockID } }
  | { Unreachable: { train: TrainID; destination: DestinationID } }
  | { StrategyFailed: { train: TrainID } };

/**
 * Whether the strategy a train follows assigns destinations: one that
 * failed was running and found nowhere its train could go.
 */
export type StrategyStatus = "Paused" | "Running" | "Failed";

export type ControlCommand =
  | { RelocateTrain: { train: TrainID; block: LogicalBlockID } }
  | { DismissNotice: { notice: Notice } }
  | { SetDestination: { train: TrainID; destination: Destination } }
  | { ClearDestination: { train: TrainID } }
  | { SetSwitch: { switch: SwitchID; position: TrackConnectionID } }
  | { StartStrategy: { train: TrainID } }
  | { PauseStrategy: { train: TrainID } }
  /** Start, or pause, the strategy of every train that follows one. */
  | "StartStrategies"
  | "PauseStrategies"
  | "StopTrains";

/** Something that reaches the host's session from the UI. */
export type Input =
  | { Layout: LayoutCommand }
  | { Control: ControlCommand }
  | "BeginControl"
  | "EndControl"
  /** Record that a train stands in a block. Valid in edit mode. */
  | { Relocate: { train: TrainID; block: LogicalBlockID } }
  | "Advance";

/** Persistent state is handed to the layout mirror unread. */
export type PersistentState = unknown;

/** Control state and its events are handed to the state mirror unread. */
export type SimulationState = unknown;
export type StateEvent = unknown;

/** One step of what the mirrors follow, in order. */
export type Update =
  | { Changes: LayoutChange[] }
  | { Events: StateEvent[] }
  | { ControlBegan: SimulationState }
  | "ControlEnded"
  /** Persistent state is now this: sent in edit mode. */
  | { Recorded: PersistentState };

export type Reply = "Done" | { Edit: EditResponse };

export type Outcome = {
  updates: Update[];
  reply: Result<Reply, Rejection>;
  /** When the session next wants to be woken, in its host's milliseconds. */
  wake_at: number | null;
  persistent_changed: boolean;
  faults: unknown[];
};

export type Snapshot = {
  layout: Layout;
  /** Whether the layout differs from what was last saved. */
  dirty: boolean;
  state: SimulationState | null;
  /** In edit mode, where the trains stand and how the switches are set. */
  persistent: PersistentState;
};

/** A layout a host opened: its name in the layout store and where it stands. */
export type Opened = { name: string; snapshot: Snapshot };

/** The layouts in a host's store and which of them is open. */
export type Listing = { names: string[]; open: string };

/** A line along the rail. */
export type Rail = Point[];

/** A placed train in control mode. */
export type TrainControl = {
  id: TrainID;
  name: string;
  position: LogicalBlockID;
  driving: boolean;
  /** The block the leg a driving train is on ends in, the way round it comes to be there. */
  leg_to: LogicalBlockID | null;
  /**
   * The speed a driving train is taken to drive at, by its driver's rule:
   * not a measurement.
   */
  speed: "Slow" | "Cruise" | "Fast" | null;
  /** Every connection between two tracks the train holds, however the switches are set. */
  held: TrackConnectionID[];
  /**
   * The stretch of rail the train is in, as its connections in the order the
   * train passes them, however the switches are set: the whole section of its block
   * while it stands, and while it drives the rail up to the marker whose
   * hit comes next, from the marker before that one on the rail of its leg.
   */
  stretch: TrackConnectionID[];
  /** The marker the sensor passed last: the one a standing train stopped past. */
  passed: Point | null;
  /** The sensor as it is marked: a little past that marker, the way the train travels. */
  sensor: Point | null;
  /** The marker whose hit a driving train awaits next. */
  awaited: Point | null;
  /**
   * Which way round a driving train travels: forward with its sensor
   * leading, backward with it trailing. One that turns around travels the
   * way it will face once it has.
   */
  travels: "Forward" | "Backward" | null;
  /**
   * The way a driving train goes: the rail of its committed legs from the
   * last marker it passed, and before that the leg it is on as far back as
   * the train still holds every track. One line for each connection, from track
   * centre to track centre, in travel order. Rail the legs pass twice is in
   * it twice, once each way.
   */
  route: Rail[];
  /** How many of the route's lines lie behind the stretch the train is in. */
  route_behind: number;
  /** How many of the route's lines lie before the end of that stretch. */
  route_awaited: number;
  /**
   * The blocks the train's plan leads to, if it has one, each with the
   * heading it is to be reached with or `null` for any way round.
   */
  destination: Record<BlockID, BlockDirection | null> | null;
  /** The destination of the layout that plan serves, where it serves one. */
  destination_source: DestinationID | null;
  /**
   * The train's places in the panels of those blocks: in each the end its
   * sensor is to stop at, or both ends where either will do. Trains heading
   * for the same place of a block have the same point.
   */
  goals: Point[];
  /**
   * The train's symbol in the panel of the block it is in: a line along the
   * middle of the panel, from the train's sensor toward its rear. The sensor
   * is toward the end of the block it stopped at, or would have. Empty where
   * the block has no panel.
   */
  in_panel: Point[];
  /**
   * The symbols a driving train will have along its committed legs, one in
   * the panel of each block a leg ends in, in the order the train comes to
   * them: each a line as `in_panel`, with the way the train faces there.
   * None for a standing train, for a block with no panel or for the block
   * the train is in, and one for a block the legs end in more than once.
   * The train is pointed at by each as by its own. `then` is what the train
   * does in the block once it is there: it drives on through at a speed, it
   * comes to a stand and turns around, or it comes to a stand.
   */
  leg_panels: {
    line: Point[];
    facing: "Forward" | "Backward";
    then: { Passes: "Slow" | "Cruise" | "Fast" } | "Turns" | "Stops";
  }[];
  has_strategy: boolean;
  strategy_status: StrategyStatus;
  dwells_until: number | null;
};

export type SwitchControl = {
  id: SwitchID;
  branches: TrackConnectionID[];
  position: TrackConnectionID;
  /** Where the branch it is set to leads. */
  turn: "Straight" | "Left" | "Right";
  held_by: TrainID | null;
};

export type BlockControl = {
  id: BlockID;
  /** The train holding the block's tracks, standing in it or under way. */
  held_by: TrainID | null;
};

/** Control state as the canvas and the panels show it. */
export type ControlView = {
  trains: TrainControl[];
  switches: SwitchControl[];
  blocks: BlockControl[];
  notices: Notice[];
};

/** The kinds of subject, as their references are tagged. */
export type SubjectKind = Subject extends infer S ? (S extends S ? keyof S : never) : never;

/** The kinds of canvas handle, as their references are tagged. */
export type HandleKind = Handle extends infer H ? (H extends H ? keyof H : never) : never;

/** Where the pointer is, and how far off a handle it still reaches it. */
export type Pointer = { point: Point; tolerance: number };

/** What the host says of the editor's history, which a mirror lacks. */
export type History = { can_undo: boolean; can_redo: boolean; dirty: boolean };

/** One thing the user can do, as the core names it. */
export type Action =
  | "ModeEdit"
  | "ModeControl"
  | "StrategiesStart"
  | "StrategiesPause"
  | "TrainsStop"
  | "Undo"
  | "Redo"
  | "LayoutSave"
  | "LayoutRevert"
  | "TrackMove"
  | "TrainPlace"
  | "DestinationWrap"
  | "TrainRelocate"
  | "TrainSend"
  | "TrainHalt"
  | "TrainStrategyStart"
  | "TrainStrategyPause"
  | "TrainPut"
  | "SwitchThrow"
  | "StrategyDefaultSet"
  | "StrategyDefaultUnset"
  | "DeleteTracks"
  | "DeleteBlocks"
  | "DeleteMarkers"
  | "DeletePortals"
  | "DeleteTrain"
  | "DeleteDestination"
  | "DeleteStrategy"
  | "BlockAdd"
  | "MarkerAdd"
  | "PortalAdd"
  | "TrainAdd"
  | "DestinationAdd"
  | "StrategyAdd";

/** Why a layout command is not to be had as things stand. */
export type Refusal = { Rejected: Rejection } | "ControlRuns";

/** Why an action that applies cannot be had just now. */
export type Reason =
  | "ControlRuns"
  | "ControlOnly"
  | "NoStrategies"
  | "AllStrategiesRun"
  | "NoStrategyRuns"
  | "NothingToStop"
  | "NothingToUndo"
  | "NothingToRedo"
  | "NothingToRevert"
  | "TrainDrives"
  | "SwitchHeld"
  | { Refused: Refusal };

/** An action as a context offers it. */
export type Offer = {
  action: Action;
  /** Whether a control for it shows as pressed. */
  pressed: boolean;
  /** Why it is offered disabled, or `null`. */
  reason: Reason | null;
  /** How many subjects it takes away, where the selection is a set of tracks. */
  count: number | null;
};

/** A request for a handle: what is asked, which says what an answer does. */
export type Pick =
  | { Relocate: { train: TrainID } }
  | { Put: { train: TrainID } }
  | { Send: { train: TrainID } }
  | { Home: { train: TrainID } }
  | { Portal: { from: DirectedTrackID } }
  | { NewDestination: { destination: DestinationID } }
  | { DestinationBlock: { destination: DestinationID } }
  | { StrategyStop: { strategy: StrategyID } };

/** A request for a place on the canvas. */
export type Place = { MoveTracks: { tracks: TrackID[]; whole: boolean } };

/** An action asking for one more choice on the canvas. */
export type Request = { Pick: Pick } | { Place: Place };

/** What is selected once a layout command is applied. */
export type Then =
  | { Select: Selection }
  | { Created: SubjectKind }
  | { Moved: { whole: boolean } };

/** Something the interaction gives the UI to carry out. */
export type Effect =
  | { Layout: { command: LayoutCommand; then: Then | null } }
  | { Control: ControlCommand }
  | { Relocate: { train: TrainID; block: LogicalBlockID } }
  | { Mode: { control: boolean } }
  | { Store: "Save" | "Revert" };

/** Something that reaches the interaction: see `Input` in the core. */
export type InteractionInput =
  | { Hover: Pointer | null }
  | { Tap: Pointer }
  | { DragBegin: Pointer }
  | { DragMove: Pointer }
  | "DragEnd"
  | "Cancel"
  | "Back"
  | { Run: Action }
  | { PointAtAction: Action | null }
  | { PointAt: Subject[] }
  | { Preview: LayoutCommand | null }
  | { Select: Selection | null }
  | { Ask: Pick }
  | "EndRequest"
  | { Applied: { created: Subject[]; then: Then } }
  | "Changed"
  | "Reset";

/**
 * The role a subject is drawn in: every handle of it shows the role. Engaged
 * is what the gesture under way works with, and added what the preview of an
 * edit adds to the layout.
 */
export type Role = "selected" | "hovered" | "candidate" | "engaged" | "added";
export type Highlight = { subject: Subject; role: Role };

/**
 * Feedback of a gesture or a request that stands for no subject: the ways on
 * from where a stroke is, the box of a box selection, the link of a train
 * being moved.
 */
export type Overlay = {
  guides?: StrokeGuides;
  box?: [Point, Point];
  /**
   * From where a moved train sets out to where the pointer has it, or to
   * where it comes to stand on the candidate under the pointer. `out` and
   * `in` are the ways the train's front points at the two, unit vectors,
   * where they are known. `stands` is the train's symbol as it would lie in
   * the panel of the block it is moved to, a line from the sensor toward the
   * train's rear, and whether the sensor shows.
   */
  link?: {
    train: TrainID;
    from: Point;
    out: Point | null;
    to: Point;
    in: Point | null;
    stands: { line: Point[]; sensor: boolean } | null;
  };
};

/** What the UI shows of the interaction, as the core derives it. */
export type Shown = {
  /** The selection, or `null` once the layout has nothing of what it names. */
  selection: Selection | null;
  context: SelectionContext | null;
  highlights: Highlight[];
  /** What the preview of an edit removes, to mark where it was. */
  removed: HandleShape[];
  overlay: Overlay;
  /** The grips that show: the handles a drag lays track from. */
  grips: HandleShape[];
  /** The request that stands. */
  request: Request | null;
  /** Why the edit pointed at cannot be previewed. */
  refusal: Refusal | null;
};
