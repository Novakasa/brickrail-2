// The core's values as they cross the wasm boundary or the socket. Their
// declarations are derived from the core: `npm run types` writes `core.ts`.
// Here is only what the core does not declare.

import type {
  BlockData,
  BlockID,
  Destination,
  MarkerData,
  SessionSnapshot,
  Strategy,
  StrategyID,
  TrackID,
  TrainData,
} from "./core";

export type * from "./core";

export type Point = [number, number];

/** A line along the rail. */
export type Rail = Point[];

/** A length of time, as the core writes it. */
export type Duration = { secs: number; nanos: number };

export type Result<T, E> = { Ok: T } | { Err: E };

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

/** A layout a host opened: its name in the layout store and where it stands. */
export type Opened = { name: string; snapshot: SessionSnapshot };

/** The layouts in a host's store and which of them is open. */
export type Listing = { names: string[]; open: string };
