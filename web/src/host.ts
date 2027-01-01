import {
  Session as CoreSession,
  checkLayout,
  emptyLayout,
} from "./wasm/brickrail_wasm";
import { browserStorage, LayoutStore } from "./store";
import { given, t } from "./text";
import type {
  SessionInput,
  Listing,
  Opened,
  SessionOutcome,
  SessionRejection,
  SessionReply,
  Result,
  SessionUpdate,
} from "./types";

/** What a client hears from its host. */
export type Listener = {
  /** Everything that changes the layout or control state, in order. */
  updates(updates: SessionUpdate[]): void;
  /**
   * The host opened a layout, another or the same one anew: everything the
   * client held is void and starts again from this.
   */
  opened(opened: Opened): void;
  /** The open layout has this name now; nothing else about it changed. */
  renamed(name: string): void;
  /**
   * The connection to the host has ended and does not come back: nothing
   * more is heard, and everything sent from now on is answered as lost.
   */
  connectionEnded(): void;
};

/**
 * The host that owns the layout, as the UI sees it. Whether it is the
 * session in this page or a daemon behind a socket, the UI cannot tell.
 *
 * The host keeps the layout store: the UI knows layouts by name only. A
 * store call that cannot be carried out answers why, in words for the user.
 */
export interface Host {
  /**
   * Answers the open layout with a snapshot of it and, in control mode, of
   * control state. Everything that changes after it, whoever caused it,
   * reaches the listener in order.
   */
  connect(listener: Listener): Promise<Opened>;
  /**
   * Whether a page loaded anew now would reach the host: asked once the
   * connection has ended, before loading anew.
   */
  isReachable(): Promise<boolean>;
  /** Sends an input and answers its reply. */
  send(input: SessionInput): Promise<Result<SessionReply, SessionRejection>>;

  /** The layouts in the store and which of them is open. */
  layouts(): Promise<Listing>;
  /** Opens another layout, in edit mode only. The listener hears `opened`. */
  open(name: string): Promise<Result<null, string>>;
  /** Adds an empty layout. Answers the name it got. */
  create(name: string): Promise<Result<string, string>>;
  rename(name: string, to: string): Promise<Result<null, string>>;
  /**
   * Removes a layout for good. Removing the open one, in edit mode only,
   * opens another.
   */
  remove(name: string): Promise<Result<null, string>>;
  /** Makes the open layout as it stands its saved copy. */
  save(): Promise<Result<null, string>>;
  /**
   * Discards the unsaved changes of the open layout and opens its saved
   * copy, in edit mode only. The listener hears `opened`.
   */
  revert(): Promise<Result<null, string>>;
  /** A layout as a document to hand the user: as it stands, saved or not. */
  exportLayout(name: string): Promise<Result<string, string>>;
  /**
   * Adds a layout from a document, under `name` or a name near it if that
   * is taken. Answers the name it got.
   */
  importLayout(name: string, document: string): Promise<Result<string, string>>;
}

const CONTROL_RUNS = t("reason.control_runs");
const ok = { Ok: null };
const NAME_LENGTH = 80;

/**
 * The browser-only deployment: the session runs in this page and the layout
 * store is the browser's storage. The host's part is the clock, the timer
 * and the store: it passes the session the time with every input, wakes it
 * when the session asked to be woken, and writes the working copy and
 * persistent state whenever they change.
 */
export class BrowserHost implements Host {
  private session!: CoreSession;
  private name = "";
  private listener: Listener = {
    updates: () => {},
    opened: () => {},
    renamed: () => {},
    connectionEnded: () => {},
  };
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private store = new LayoutStore(browserStorage())) {}

  async connect(listener: Listener): Promise<Opened> {
    this.listener = listener;
    return this.openAny();
  }

  async isReachable(): Promise<boolean> {
    return true;
  }

  async send(input: SessionInput): Promise<Result<SessionReply, SessionRejection>> {
    return this.handle(input).reply;
  }

  async layouts(): Promise<Listing> {
    return { names: this.store.names(), open: this.name };
  }

  async open(name: string): Promise<Result<null, string>> {
    if (name === this.name) return ok;
    if (this.session.inControl()) return { Err: CONTROL_RUNS };
    const opened = this.openNamed(name);
    if ("Err" in opened) return opened;
    this.listener.opened(opened.Ok);
    return ok;
  }

  async create(name: string): Promise<Result<string, string>> {
    const named = this.newName(name);
    if ("Ok" in named) this.store.create(named.Ok, emptyLayout());
    return named;
  }

  async rename(name: string, to: string): Promise<Result<null, string>> {
    if (!this.store.has(name)) return { Err: t("layouts.error.missing", name) };
    const named = this.newName(to);
    if ("Err" in named) return named;
    this.store.rename(name, named.Ok);
    if (name === this.name) {
      this.name = named.Ok;
      this.listener.renamed(named.Ok);
    }
    return ok;
  }

  async remove(name: string): Promise<Result<null, string>> {
    if (!this.store.has(name)) return { Err: t("layouts.error.missing", name) };
    if (name !== this.name) {
      this.store.remove(name);
      return ok;
    }
    if (this.session.inControl()) return { Err: CONTROL_RUNS };
    this.store.remove(name);
    this.listener.opened(this.openAny());
    return ok;
  }

  async save(): Promise<Result<null, string>> {
    this.store.save(this.name, this.session.layout());
    this.session.markSaved();
    return ok;
  }

  async revert(): Promise<Result<null, string>> {
    if (this.session.inControl()) return { Err: CONTROL_RUNS };
    const before = this.store.read(this.name);
    // The working copy is given back if the saved copy cannot be read: the
    // layout then stays as it is.
    this.store.dropWorking(this.name);
    const opened = this.openNamed(this.name);
    if ("Err" in opened) {
      if (before?.unsaved) this.store.writeWorking(this.name, before.layout);
      return opened;
    }
    this.listener.opened(opened.Ok);
    return ok;
  }

  async exportLayout(name: string): Promise<Result<string, string>> {
    const stored = this.store.read(name);
    return stored ? { Ok: stored.layout } : { Err: t("layouts.error.missing", name) };
  }

  async importLayout(
    name: string,
    document: string,
  ): Promise<Result<string, string>> {
    try {
      checkLayout(document);
    } catch (error) {
      return { Err: t("layouts.error.not_imported", String(error)) };
    }
    const wanted = name.trim().slice(0, NAME_LENGTH) || given("layouts.name.imported");
    const free = this.store.freeName(wanted);
    this.store.create(free, document);
    return { Ok: free };
  }

  /** `name` as a new layout may be called, or why it may not. */
  private newName(name: string): Result<string, string> {
    const trimmed = name.trim();
    if (trimmed === "") return { Err: t("layouts.error.unnamed") };
    if (trimmed.length > NAME_LENGTH) return { Err: t("layouts.error.long_name") };
    if (this.store.has(trimmed)) {
      return { Err: t("layouts.error.taken", trimmed) };
    }
    return { Ok: trimmed };
  }

  /**
   * Opens the layout that was open last, else any the store has, else a
   * new one: a host always has a layout open. A layout that cannot be read
   * is left in the store as it is.
   */
  private openAny(): Opened {
    const last = this.store.lastOpen();
    const names = this.store.names();
    for (const name of [...(last === null ? [] : [last]), ...names]) {
      const opened = this.openNamed(name);
      if ("Ok" in opened) return opened.Ok;
      if (this.store.has(name)) {
        console.error(`the layout "${name}" was not opened`, opened.Err);
      }
    }
    const name = this.store.freeName(given("layouts.name.untitled"));
    this.store.create(name, emptyLayout());
    const opened = this.openNamed(name);
    if ("Err" in opened) throw new Error(opened.Err);
    return opened.Ok;
  }

  /** Puts a session on a layout of the store in place of the one held. */
  private openNamed(name: string): Result<Opened, string> {
    const stored = this.store.read(name);
    if (!stored) return { Err: t("layouts.error.missing", name) };
    let session: CoreSession;
    try {
      session = new CoreSession(
        stored.layout,
        stored.state ?? undefined,
        stored.unsaved,
      );
    } catch (error) {
      return { Err: t("layouts.error.not_opened", name, String(error)) };
    }
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
    this.session?.free();
    this.session = session;
    this.name = name;
    this.store.setLastOpen(name);
    return { Ok: { name, snapshot: JSON.parse(session.snapshot()) } };
  }

  /** The session's time: milliseconds since the page loaded. */
  private now(): number {
    return Math.round(performance.now());
  }

  private handle(input: SessionInput): SessionOutcome {
    const outcome: SessionOutcome = JSON.parse(
      this.session.handle(this.now(), JSON.stringify(input)),
    );
    if (outcome.virtual_marker_hit_errors.length > 0) {
      console.error("marker hits the simulation could not account for", outcome.virtual_marker_hit_errors);
    }
    if (outcome.updates.some((update) => typeof update === "object" && "LayoutChanges" in update)) {
      // A layout undone back to its saved copy has no unsaved changes.
      if (this.session.has_unsaved_changes()) {
        this.store.writeWorking(this.name, this.session.layout());
      } else {
        this.store.dropWorking(this.name);
      }
    }
    if (outcome.persistent_state_changed) {
      this.store.writeState(this.name, this.session.state());
    }
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer =
      outcome.wake_at === null
        ? null
        : setTimeout(
            () => this.handle("AdvanceTime"),
            Math.max(0, outcome.wake_at - this.now()),
          );
    if (outcome.updates.length > 0) this.listener.updates(outcome.updates);
    return outcome;
  }
}
