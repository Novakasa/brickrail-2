// The core's values as they cross the wasm boundary or the socket, written
// by hand for what the UI touches so far. Ids are opaque strings; changes and
// rejections are passed on and shown, never taken apart.

export type TrackID = string;
export type Point = [number, number];
export type CellID = { x: number; y: number; l: number };
export type SlotID = { cell: CellID; side: string };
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
  | { Batch: LayoutCommand[] }
  | "Undo"
  | "Redo";

export type Result<T, E> = { Ok: T } | { Err: E };

export type EditResponse = {
  changes: LayoutChange[];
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
};
