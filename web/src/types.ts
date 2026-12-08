// The core's values as they cross the wasm boundary or the socket, written
// by hand for what the UI touches so far. Ids are opaque strings; changes and
// rejections are passed on and shown, never taken apart.

export type TrackID = string;
export type BlockID = string;
export type TrainID = number;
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
/** One end of a track: the track and the slot the end is at. */
export type TrackEnd = { track: TrackID; slot: SlotID };
export type GestureEnd = { cell: CellID; track: TrackID | null };
export type StrokeGuides = {
  exits: { at: Point; toward: Point; progress: number }[];
};
export type Stroke = {
  runs: TrackID[][];
  continued: TrackID | null;
  joined: TrackID | null;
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
  | { RemoveBlock: BlockID }
  | { SetTrain: { train: TrainID; data: TrainData | null } }
  | { Batch: LayoutCommand[] }
  | "Undo"
  | "Redo";

export type MarkerData = { color: string };
export type DirectedBlockConfig = { passthrough_speed: string | null };
export type BlockData = {
  name: string | null;
  section: DirectedTrackID[];
  aligned: DirectedBlockConfig;
  against: DirectedBlockConfig;
};

/** A block with a travel direction: a train's home. */
export type DirectedBlockID = {
  block: BlockID;
  direction: "Aligned" | "Against";
};
export type TrainData = {
  name: string;
  strategy: number | null;
  home: DirectedBlockID | null;
};

export type Result<T, E> = { Ok: T } | { Err: E };

export type EditResponse = {
  changes: LayoutChange[];
  /** The elements the changes created, for a selection to move to. */
  created: Element[];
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
  connections: { id: unknown; shape: ConnectionShape | null; set: boolean }[];
  dead_ends: { track: TrackID; slot: SlotID; from: Point; to: Point }[];
  /**
   * The portals, each with the rail at the two track ends it joins: from
   * the track's centre to where the portal's part lies.
   */
  portals: { id: TrackConnectionID; rails: [[Point, Point], [Point, Point]] }[];
  blocks: {
    id: BlockID;
    name: string | null;
    tracks: TrackID[];
    rail: ConnectionShape[];
  }[];
  markers: { track: TrackID; at: Point; color: string }[];
  /**
   * The placed trains, each standing in its home block. A body runs along
   * the rail from the train's leading end, where its sensor is, just past
   * the block's enter marker, to its trailing end.
   */
  trains: { id: TrainID; name: string; home: DirectedBlockID; body: Point[] }[];
  /** Every element with its shape, in element order from the bottom. */
  elements: ElementShape[];
};

export type SwitchID = string;

/**
 * Something the canvas shows of the layout that the user can point at,
 * named by the layout id of what it shows. A portal is named by its
 * connection; an open end is a directed track with no connection at the end
 * it heads toward; a marker is named by its track.
 */
export type Element =
  | { Block: BlockID }
  | { Track: TrackID }
  | { Portal: TrackConnectionID }
  | { Switch: SwitchID }
  | { OpenEnd: DirectedTrackID }
  | { Marker: TrackID }
  | { Train: TrainID };

/** One piece of a shape, on one layer. */
export type Part =
  | { Band: { layer: number; line: Point[]; half_width: number } }
  | { Disc: { layer: number; centre: Point; radius: number } };

/** The area an element takes on the canvas, in layout coordinates. */
export type Shape = { parts: Part[] };

export type ElementShape = { element: Element; shape: Shape };

/**
 * What one layout shows that another does not. A train that stands
 * elsewhere is both removed, where it stood, and added; open ends are left
 * out.
 */
export type ElementDifference = {
  added: Element[];
  /** The elements that are gone, with the shapes they had. */
  removed: ElementShape[];
};

/** What the user has chosen to inspect or act on. */
export type Selection = { Element: Element } | { Tracks: TrackID[] };

/** What a selection means in the layout. */
export type SelectionContext = {
  /** The elements the selection covers; nothing the layout lacks. */
  covered: Element[];
  /** The section a selected set of tracks forms, if it is one chain. */
  section: DirectedTrackID[] | null;
  /** The elements one relation away from a covered one. */
  related: Element[];
};
