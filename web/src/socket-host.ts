import type { Host, Listener } from "./host";
import { given, t } from "./text";
import type {
  ClientMessage,
  ClientRequest,
  HostMessage,
  Listing,
  Opened,
  Result,
  SessionInput,
  SessionRejection,
  SessionReply,
  SessionUpdate,
  StoreRejection,
  StoreReply,
  StoreRequest,
} from "./types";

/** The path of the socket on a daemon. */
const SOCKET_PATH = "/socket";

type Reply = Extract<HostMessage, { SessionReply: unknown } | { StoreReply: unknown }>;

/**
 * The daemon deployment: the session and the layout store are in a daemon,
 * and this is its socket. Every store call is a request the daemon answers;
 * what a rejection says to the user is worded here.
 */
export class SocketHost implements Host {
  private listener: Listener | null = null;
  /** What arrived before a listener was there. */
  private opened: Opened | null = null;
  private updates: SessionUpdate[][] = [];
  private connectionEnded = false;
  private nextId = 0;
  private waiting = new Map<number, (reply: Reply | null) => void>();

  private constructor(private socket: WebSocket) {
    socket.onmessage = (event) => this.receive(JSON.parse(event.data));
    socket.onclose = () => {
      console.error("the connection to the host ended");
      this.connectionEnded = true;
      for (const answer of this.waiting.values()) answer(null);
      this.waiting.clear();
      this.listener?.connectionEnded();
    };
  }

  /**
   * Connects to the daemon that serves the socket at `address`, a host and
   * port. Answers `null` if none does.
   */
  static open(address: string): Promise<SocketHost | null> {
    return new Promise((resolve) => {
      let socket: WebSocket;
      try {
        const scheme = location.protocol === "https:" ? "wss" : "ws";
        socket = new WebSocket(`${scheme}://${address}${SOCKET_PATH}`);
      } catch {
        resolve(null);
        return;
      }
      socket.onopen = () => resolve(new SocketHost(socket));
      socket.onerror = () => resolve(null);
    });
  }

  async connect(listener: Listener): Promise<Opened> {
    const opened = this.opened ?? (await this.firstOpened());
    this.listener = listener;
    const updates = this.updates;
    this.updates = [];
    this.opened = null;
    updates.forEach((update) => listener.updates(update));
    if (this.connectionEnded) listener.connectionEnded();
    return opened;
  }

  isReachable(): Promise<boolean> {
    return new Promise((resolve) => {
      let probe: WebSocket;
      try {
        probe = new WebSocket(this.socket.url);
      } catch {
        resolve(false);
        return;
      }
      probe.onopen = () => {
        probe.close();
        resolve(true);
      };
      probe.onerror = () => resolve(false);
    });
  }

  async send(input: SessionInput): Promise<Result<SessionReply, SessionRejection>> {
    const reply = await this.request({ Session: input });
    if (reply !== null && "SessionReply" in reply) return reply.SessionReply.reply;
    return { Err: "HostLost" };
  }

  async layouts(): Promise<Listing> {
    const reply = await this.store("Layouts");
    if ("Ok" in reply && typeof reply.Ok === "object" && "Listing" in reply.Ok) {
      return reply.Ok.Listing;
    }
    return { names: [], open: "" };
  }

  async open(name: string): Promise<Result<null, string>> {
    return done(await this.store({ Open: { name } }));
  }

  async create(name: string): Promise<Result<string, string>> {
    return named(await this.store({ Create: { name } }));
  }

  async rename(name: string, to: string): Promise<Result<null, string>> {
    return done(await this.store({ Rename: { name, to } }));
  }

  async remove(name: string): Promise<Result<null, string>> {
    return done(await this.store({ Remove: { name } }));
  }

  async save(): Promise<Result<null, string>> {
    return done(await this.store("Save"));
  }

  async revert(): Promise<Result<null, string>> {
    return done(await this.store("Revert"));
  }

  async exportLayout(name: string): Promise<Result<string, string>> {
    const reply = await this.store({ ExportLayout: { name } });
    if ("Err" in reply) return reply;
    if (typeof reply.Ok === "object" && "Document" in reply.Ok) {
      return { Ok: reply.Ok.Document };
    }
    throw new Error("the host answered an export with no document");
  }

  async importLayout(
    name: string,
    document: string,
  ): Promise<Result<string, string>> {
    const wanted = name.trim() || given("layouts.name.imported");
    return named(await this.store({ ImportLayout: { name: wanted, document } }));
  }

  private firstOpened(): Promise<Opened> {
    return new Promise((resolve) => {
      const before = this.socket.onmessage;
      this.socket.onmessage = (event) => {
        before?.call(this.socket, event);
        if (this.opened !== null) {
          this.socket.onmessage = before;
          resolve(this.opened);
        }
      };
    });
  }

  private receive(message: HostMessage) {
    if ("Opened" in message) {
      if (this.listener) this.listener.opened(message.Opened);
      else {
        // Updates from before a layout was opened are of another layout.
        this.opened = message.Opened;
        this.updates = [];
      }
    } else if ("Renamed" in message) {
      if (this.listener) this.listener.renamed(message.Renamed);
      // Before there is a listener, the name is that of the layout held for it.
      else if (this.opened) this.opened = { ...this.opened, name: message.Renamed };
    } else if ("Updates" in message) {
      if (this.listener) this.listener.updates(message.Updates);
      else this.updates.push(message.Updates);
    } else {
      const { id } = "SessionReply" in message ? message.SessionReply : message.StoreReply;
      this.waiting.get(id)?.(message);
      this.waiting.delete(id);
    }
  }

  /** Sends a request. Answers its reply, or `null` once the connection has ended. */
  private request(request: ClientRequest): Promise<Reply | null> {
    if (this.socket.readyState !== WebSocket.OPEN) return Promise.resolve(null);
    const message: ClientMessage = { id: (this.nextId += 1), request };
    return new Promise((resolve) => {
      this.waiting.set(message.id, resolve);
      this.socket.send(JSON.stringify(message));
    });
  }

  /** Sends a store request. A rejection is answered in words for the user. */
  private async store(request: StoreRequest): Promise<Result<StoreReply, string>> {
    const reply = await this.request({ Store: request });
    if (reply === null || !("StoreReply" in reply)) {
      return { Err: t("layouts.error.host_lost") };
    }
    const result = reply.StoreReply.reply;
    return "Ok" in result ? result : { Err: worded(result.Err) };
  }
}

function done(reply: Result<StoreReply, string>): Result<null, string> {
  return "Err" in reply ? reply : { Ok: null };
}

function named(reply: Result<StoreReply, string>): Result<string, string> {
  if ("Err" in reply) return reply;
  if (typeof reply.Ok === "object" && "Named" in reply.Ok) return { Ok: reply.Ok.Named };
  throw new Error("the host answered with no name");
}

function worded(rejection: StoreRejection): string {
  if (rejection === "NotInEditMode") return t("reason.control_runs");
  if (rejection === "Unnamed") return t("layouts.error.unnamed");
  if (rejection === "NameTooLong") return t("layouts.error.long_name");
  if ("Missing" in rejection) return t("layouts.error.missing", rejection.Missing.name);
  if ("Taken" in rejection) return t("layouts.error.taken", rejection.Taken.name);
  if ("NotOpened" in rejection) {
    const { name, reason } = rejection.NotOpened;
    return t("layouts.error.not_opened", name, reason);
  }
  if ("NotImported" in rejection) {
    return t("layouts.error.not_imported", rejection.NotImported.reason);
  }
  return t("layouts.error.store_failed", rejection.StoreFailed.reason);
}
