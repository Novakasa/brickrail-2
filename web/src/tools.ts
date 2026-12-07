import type { Session } from "./session";
import type { LayoutCommand, Point, SlotID, TrackID } from "./types";

/**
 * A tool turns one pointer gesture into one layout command. Points are in
 * layout coordinates. These are experiments: expect them to be rewritten.
 */
export interface Tool {
  down(point: Point): void;
  move(point: Point): void;
  up(): void;
  cancel(): void;
}

/**
 * Drag across cells: the pointer picks every slot whose cell side it crosses,
 * and every two picks in one cell lay a track. A cell gets a track once the
 * pointer has passed through two of its sides.
 */
export class DrawTool implements Tool {
  private at: Point | null = null;
  /** The picks of the gesture so far. */
  private slots: SlotID[] = [];

  constructor(private session: Session) {}

  down(point: Point) {
    this.at = point;
    this.slots = [];
  }

  move(point: Point) {
    if (!this.at) return;
    const crossed = this.session.slotsCrossed(this.at, point);
    this.at = point;
    if (crossed.length === 0) return;
    this.slots.push(...crossed);
    this.session.setPreview(this.command());
  }

  up() {
    const command = this.command();
    this.cancel();
    if (command) void this.session.command(command);
  }

  cancel() {
    this.at = null;
    this.slots = [];
    this.session.setPreview(null);
  }

  private command(): LayoutCommand | null {
    const runs = this.session.runsThrough(this.slots);
    if (runs.length === 0) return null;
    if (runs.length === 1) return { AddTracks: runs[0] };
    return { Batch: runs.map((run) => ({ AddTracks: run })) };
  }
}

/** Drag over tracks to remove them. */
export class EraseTool implements Tool {
  private tracks: TrackID[] | null = null;

  constructor(private session: Session) {}

  down(point: Point) {
    this.tracks = [];
    this.move(point);
  }

  move(point: Point) {
    if (!this.tracks) return;
    const track = this.session.nearestTrack(point, 0.4);
    if (track === null || this.tracks.includes(track)) return;
    this.tracks.push(track);
    this.session.setPreview({ RemoveTracks: this.tracks });
  }

  up() {
    const tracks = this.tracks ?? [];
    this.cancel();
    if (tracks.length > 0) void this.session.command({ RemoveTracks: tracks });
  }

  cancel() {
    this.tracks = null;
    this.session.setPreview(null);
  }
}
