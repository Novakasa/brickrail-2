// The core's values as they cross the wasm boundary or the socket. Their
// declarations are derived from the core: `npm run types` writes `core.ts`.
// Here is only what the core does not declare.

import type {
  BlockData,
  BlockID,
  Destination,
  HubData,
  MarkerData,
  PulseMotorData,
  Strategy,
  StrategyID,
  SwitchData,
  SwitchID,
  TrackConnectionID,
  TrackID,
  TrainData,
  Turn,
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
  hubs: Record<string, HubData>;
  pulse_motors: Record<string, PulseMotorData>;
  switches: Record<SwitchID, SwitchData>;
  /** The branches of each switch in their order, each with what it is named by. */
  switch_branches: Record<SwitchID, { branch: TrackConnectionID; turn: Turn }[]>;
};

