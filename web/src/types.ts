// The core's values as they cross the wasm boundary or the socket, written
// by hand for what the UI touches so far. Ids are opaque strings; changes and
// rejections are passed on and shown, never taken apart.

export type TrackID = string;
export type Point = [number, number];
export type SlotID = { cell: { x: number; y: number; l: number }; side: string };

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
  connections: { id: unknown; shape: ConnectionShape | null }[];
};
