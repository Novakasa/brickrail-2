import { Session as CoreSession } from "./wasm/brickrail_wasm";
import type {
  Input,
  Outcome,
  Rejection,
  Reply,
  Result,
  Snapshot,
  Update,
} from "./types";

/**
 * The host that owns the layout, as the UI sees it. Whether it is the
 * session in this page or a daemon behind a socket, the UI cannot tell.
 */
export interface Host {
  /**
   * Answers a snapshot of the layout and, in control mode, of control
   * state. Everything that changes either after it, whoever caused it,
   * reaches `onUpdates` in order.
   */
  connect(onUpdates: (updates: Update[]) => void): Promise<Snapshot>;
  /** Sends an input and answers its reply. */
  send(input: Input): Promise<Result<Reply, Rejection>>;
}

/**
 * The browser-only deployment: the session runs in this page. The host's
 * part is the clock and the timer: it passes the session the time with every
 * input and wakes it when the session asked to be woken.
 */
export class BrowserHost implements Host {
  private session = new CoreSession();
  private onUpdates: (updates: Update[]) => void = () => {};
  private timer: ReturnType<typeof setTimeout> | null = null;

  async connect(onUpdates: (updates: Update[]) => void): Promise<Snapshot> {
    this.onUpdates = onUpdates;
    return JSON.parse(this.session.snapshot());
  }

  async send(input: Input): Promise<Result<Reply, Rejection>> {
    return this.handle(input).reply;
  }

  /** The session's time: milliseconds since the page loaded. */
  private now(): number {
    return Math.round(performance.now());
  }

  private handle(input: Input): Outcome {
    const outcome: Outcome = JSON.parse(
      this.session.handle(this.now(), JSON.stringify(input)),
    );
    if (outcome.faults.length > 0) {
      console.error("marker hits the simulation could not account for", outcome.faults);
    }
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer =
      outcome.wake_at === null
        ? null
        : setTimeout(
            () => this.handle("Advance"),
            Math.max(0, outcome.wake_at - this.now()),
          );
    if (outcome.updates.length > 0) this.onUpdates(outcome.updates);
    return outcome;
  }
}
