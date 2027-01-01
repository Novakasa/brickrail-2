import { LayoutMirror, SessionStatus, StateMirror } from "./wasm/brickrail_wasm";
import type { Host } from "./host";
import type {
  ControlCommand,
  ControlView,
  Definitions,
  EditorHistoryStatus,
  HubCommand,
  HubDiscovery,
  HubID,
  HubStatus,
  Hint,
  HintWording,
  Request,
  RequestPrompt,
  Subject,
  SubjectTitle,
  SessionInput,
  SessionMode,
  LayoutCommand,
  Notice,
  LayoutView,
  LogicalBlockID,
  Listing,
  Opened,
  LayoutCommandRefusal,
  SessionRejection,
  SessionReply,
  Result,
  TrainControl,
  TrainData,
  TrainID,
  SessionUpdate,
} from "./types";

/**
 * The UI's side of a connection to a host: a layout mirror, in control mode
 * a state mirror, and the session's mode and hardware state, kept in step by
 * the host's updates. The core answers what is asked of them.
 */
export class Session {
  /** The open layout's name in the host's layout store. */
  name = "";
  /** Whether the open layout differs from its saved copy. */
  hasUnsavedChanges = false;
  canUndo = false;
  canRedo = false;
  /** The host's last rejection, for the UI to show. */
  rejection: SessionRejection | null = null;
  /**
   * Whether the connection to the host has ended: what the session holds is
   * the host's state as it last heard of it, and nothing asked is carried out.
   */
  hostConnectionEnded = false;
  /** Counts the updates applied: what was asked of the layout or of control state before one may no longer hold. */
  version = 0;
  /** Whether the host has a transport to reach hubs by. */
  hasTransport = false;
  /** Whether persistent state has the layout virtual only. */
  layoutIsVirtualOnly = false;
  /** Called whenever what the UI shows may have changed. */
  onChange: () => void = () => {};
  /**
   * Called when the host has opened a layout, before anything shows it:
   * what the UI held of the layout before names nothing any more.
   */
  onOpened: () => void = () => {};
  /** Called when the mirrors have followed the host's updates. */
  onUpdated: () => void = () => {};

  private mirror!: LayoutMirror;
  /** Control state, in control mode. */
  private state: StateMirror | null = null;
  /** The mode the host's session is in. */
  private sessionMode: SessionMode = "Edit";
  /** The mode, hardware state and whether the host has a transport, as the core reads them. */
  private status!: SessionStatus;
  /** Persistent state as the host last had it, in its JSON. */
  private persistent = "{}";
  /**
   * The control state control would begin with, as the layout and
   * persistent state stand: what edit mode shows of the trains and the
   * switches. Derived when asked for, and anew after every update.
   */
  private resting: StateMirror | null = null;
  private cachedView: LayoutView | null = null;
  private cachedControl: ControlView | null = null;
  private cachedDefinitions: Definitions | null = null;
  /** What each subject asked about is called, until the layout changes. */
  private cachedTitles = new Map<string, SubjectTitle>();

  private constructor(private host: Host) {}

  static async connect(host: Host): Promise<Session> {
    let connected: Session | null = null;
    const pending: SessionUpdate[][] = [];
    const session = new Session(host);
    const opened = await host.connect({
      updates: (updates) => {
        if (connected) connected.apply(updates);
        else pending.push(updates);
      },
      opened: (opened) => session.start(opened),
      renamed: (name) => {
        session.name = name;
        session.onChange();
      },
      connectionEnded: () => {
        session.hostConnectionEnded = true;
        session.onChange();
      },
    });
    session.start(opened);
    pending.forEach((updates) => session.apply(updates));
    connected = session;
    return session;
  }

  /** Starts again from a layout the host opened. */
  private start({ name, snapshot }: Opened) {
    this.state?.free();
    this.resting?.free();
    this.mirror?.free();
    this.status?.free();
    this.state = this.resting = null;
    this.mirror = new LayoutMirror(JSON.stringify(snapshot.layout));
    this.sessionMode = snapshot.mode;
    this.status = new SessionStatus(
      JSON.stringify(snapshot.mode),
      JSON.stringify(snapshot.hardware_state),
      snapshot.has_transport,
      false,
    );
    this.hasTransport = snapshot.has_transport;
    this.holdPersistent(snapshot.persistent_state);
    if (snapshot.control_state !== null) {
      this.state = new StateMirror(JSON.stringify(snapshot.control_state));
    }
    this.name = name;
    this.hasUnsavedChanges = snapshot.has_unsaved_changes;
    this.canUndo = this.canRedo = false;
    this.rejection = null;
    this.version += 1;
    this.cachedView = this.cachedControl = null;
    this.cachedDefinitions = null;
    this.cachedTitles.clear();
    this.onOpened();
    this.onChange();
  }

  private setMode(mode: SessionMode) {
    this.sessionMode = mode;
    this.status.setMode(JSON.stringify(mode));
  }

  private apply(updates: SessionUpdate[]) {
    for (const update of updates) {
      if (update === "ConnectingBegan") {
        this.setMode("Connecting");
      } else if (update === "ConnectingEnded") {
        this.setMode("Edit");
      } else if (typeof update === "object" && "ControlEndsOnceTrainsStand" in update) {
        if (typeof this.sessionMode === "object") {
          const { run } = this.sessionMode.Control;
          const ends_once_trains_stand = update.ControlEndsOnceTrainsStand;
          this.setMode({ Control: { run, ends_once_trains_stand } });
        }
      } else if (update === "ControlEnded") {
        this.state?.free();
        this.state = null;
        this.setMode("Edit");
      } else if ("LayoutChanges" in update) {
        this.mirror.apply(JSON.stringify(update.LayoutChanges));
      } else if ("StateEvents" in update) {
        this.state?.apply(JSON.stringify(update.StateEvents));
      } else if ("HardwareStateChanged" in update) {
        this.status.applyHardwareStateChange(JSON.stringify(update.HardwareStateChanged));
      } else if ("PersistentStateChanged" in update) {
        this.holdPersistent(update.PersistentStateChanged);
      } else {
        this.state?.free();
        this.state = new StateMirror(JSON.stringify(update.ControlBegan.state));
        this.setMode({ Control: { run: update.ControlBegan.run, ends_once_trains_stand: false } });
      }
    }
    this.resting?.free();
    this.resting = null;
    this.version += 1;
    this.cachedView = this.cachedControl = null;
    this.cachedDefinitions = null;
    this.cachedTitles.clear();
    this.onUpdated();
    this.onChange();
  }

  /** The control state there is to show: that of control mode, or the resting one. */
  private shown(): StateMirror {
    return (
      this.state ?? (this.resting ??= this.mirror.resting(this.persistent))
    );
  }

  /** Whether control runs: the simulation moves trains on the layout. */
  get inControl(): boolean {
    return this.state !== null;
  }

  /** The mode the host's session is in. */
  get mode(): SessionMode {
    return this.sessionMode;
  }

  /** What hardware state says of a hub. */
  hubStatus(hub: HubID): HubStatus {
    return JSON.parse(this.status.hubStatus(hub));
  }

  /** The hubs discovery has heard since the layout was opened, and whether one goes on. */
  hubDiscovery(): HubDiscovery {
    return JSON.parse(this.status.hubDiscovery());
  }

  /** What the host has said of the editor's history. */
  get history(): EditorHistoryStatus {
    return { can_undo: this.canUndo, can_redo: this.canRedo, has_unsaved_changes: this.hasUnsavedChanges };
  }

  /**
   * Hands the mirrors to a call on the core: the layout, control state as it
   * is shown, and the session's mode and hardware state.
   */
  withMirrors<T>(
    call: (layout: LayoutMirror, state: StateMirror, status: SessionStatus) => T,
  ): T {
    return call(this.mirror, this.shown(), this.status);
  }

  /** Control state as it is drawn, or `null` in edit mode. */
  controlView(): ControlView | null {
    return this.state ? this.shownView() : null;
  }

  /**
   * The notices that stand, in either mode: in edit mode those of the
   * resting state, which persistent state holds.
   */
  notices(): Notice[] {
    return this.shownView().notices;
  }

  /**
   * The placed trains as they are drawn, in either mode: in edit mode each
   * stands where control would begin with it.
   */
  placed(): TrainControl[] {
    return this.shownView().trains;
  }

  private shownView(): ControlView {
    return (this.cachedControl ??= JSON.parse(
      this.mirror.controlView(this.shown()),
    ));
  }

  /**
   * The layout as it truly stands, as a renderer draws it: the switches as
   * control state has them set, and a train's shape reaching to where the
   * train is, in edit mode by the resting state.
   */
  view(): LayoutView {
    return (this.cachedView ??= JSON.parse(this.mirror.viewIn(this.shown())));
  }

  /**
   * Why `command` would be refused as the layout stands, or `null`. While
   * control runs a change to the track itself is refused here as the host
   * would refuse it, and so is every change in connecting mode.
   */
  check(command: LayoutCommand): LayoutCommandRefusal | null {
    return JSON.parse(this.mirror.refusal(JSON.stringify(command), this.status));
  }

  /**
   * Sends a command to the host. Answers the subjects it created, or `null`
   * if it was rejected.
   */
  async command(command: LayoutCommand): Promise<Subject[] | null> {
    const reply = await this.send({ LayoutCommand: command });
    if (reply === null || reply === "Done") return null;
    this.canUndo = reply.LayoutEdited.can_undo;
    this.canRedo = reply.LayoutEdited.can_redo;
    this.hasUnsavedChanges = reply.LayoutEdited.has_unsaved_changes;
    this.onChange();
    return reply.LayoutEdited.created_subjects;
  }

  /** Sends a control command. Answers whether it was carried out. */
  async control(command: ControlCommand): Promise<boolean> {
    return (await this.send({ ControlCommand: command })) !== null;
  }

  /**
   * Records that a train stands in a block, in edit mode: a change to
   * persistent state, not to the layout. Answers whether it was carried out.
   */
  async relocate(train: TrainID, block: LogicalBlockID): Promise<boolean> {
    return (await this.send({ RelocateTrain: { train, block } })) !== null;
  }

  /**
   * Dismisses a notice: in control mode one of the simulation, otherwise one
   * that persistent state holds. Answers whether it was carried out.
   */
  async dismissNotice(notice: Notice): Promise<boolean> {
    if (typeof this.mode === "object") return this.control({ DismissNotice: { notice } });
    return (await this.send({ DismissNotice: { notice } })) !== null;
  }

  /** Dismisses every notice that stands, and the host's last rejection. */
  async dismissEverything() {
    this.dismissRejection();
    for (const notice of this.notices()) await this.dismissNotice(notice);
  }

  /** Puts the host's last rejection away, once the user has seen it. */
  dismissRejection() {
    this.rejection = null;
    this.onChange();
  }

  /**
   * Begins control. A real run whose hardware is not ready begins once it
   * is. Answers whether the host took it.
   */
  async beginControl(): Promise<boolean> {
    return (await this.send("BeginControl")) !== null;
  }

  /**
   * Sets whether the layout is virtual only, in persistent state. Answers
   * whether the host took it.
   */
  async setLayoutVirtualOnly(virtualOnly: boolean): Promise<boolean> {
    return (await this.send({ SetLayoutVirtualOnly: virtualOnly })) !== null;
  }

  /** Takes persistent state as the host now has it. */
  private holdPersistent(persistent: unknown) {
    this.persistent = JSON.stringify(persistent);
    this.layoutIsVirtualOnly =
      (persistent as { layout_is_virtual_only?: boolean }).layout_is_virtual_only ?? false;
    this.status.setLayoutVirtualOnly(this.layoutIsVirtualOnly);
  }

  /** Ends control mode, or connecting mode. Answers whether it did. */
  async endControl(): Promise<boolean> {
    return (await this.send("EndControl")) !== null;
  }

  /** Stops every train at once and ends control mode. Answers whether it did. */
  async emergencyStop(): Promise<boolean> {
    return (await this.send("EmergencyStop")) !== null;
  }

  /** Sends a hub command. Answers whether it was carried out. */
  async hubCommand(command: HubCommand): Promise<boolean> {
    return (await this.send({ HubCommand: command })) !== null;
  }

  /** Sends an input. Answers the reply, or `null` if it was rejected. */
  private async send(input: SessionInput): Promise<SessionReply | null> {
    this.rejection = null;
    const result = await this.host.send(input);
    if ("Err" in result) this.rejection = result.Err;
    this.onChange();
    return "Ok" in result ? result.Ok : null;
  }

  /** Whether a page loaded anew now would reach the host. */
  isHostReachable(): Promise<boolean> {
    return this.host.isReachable();
  }

  /** The layouts in the host's store and which of them is open. */
  layouts(): Promise<Listing> {
    return this.host.layouts();
  }

  /** Makes the layout as it stands its saved copy. Answers whether it did. */
  async save(): Promise<boolean> {
    const saved = this.stored(await this.host.save());
    if (saved) this.hasUnsavedChanges = false;
    this.onChange();
    return saved;
  }

  /**
   * Discards the unsaved changes and starts again from the saved copy.
   * Answers whether it did.
   */
  async revert(): Promise<boolean> {
    return this.stored(await this.host.revert());
  }

  /** The host's layout store, for what is asked of it by name. */
  get store(): Pick<
    Host,
    "open" | "create" | "rename" | "remove" | "exportLayout" | "importLayout"
  > {
    return this.host;
  }

  /** Whether a store call was carried out. Why it was not shows as a rejection. */
  private stored(result: Result<unknown, string>): boolean {
    if ("Err" in result) this.rejection = result.Err;
    this.onChange();
    return "Ok" in result;
  }

  /**
   * What the layout as it truly stands defines beside the track: what the
   * panels show and edit.
   */
  definitions(): Definitions {
    return (this.cachedDefinitions ??= JSON.parse(this.mirror.definitions()));
  }

  /** What a subject is called, as the core has it. */
  title(subject: Subject): SubjectTitle {
    const key = JSON.stringify(subject);
    let title = this.cachedTitles.get(key);
    if (title === undefined) {
      title = JSON.parse(this.mirror.title(key)) as SubjectTitle;
      this.cachedTitles.set(key, title);
    }
    return title;
  }

  /** What a request asks, as the core names it. */
  prompt(request: Request): RequestPrompt {
    return JSON.parse(this.mirror.prompt(JSON.stringify(request)));
  }

  /** A hint as the status bar says it, or `null` for one there is nothing to say of. */
  hintWording(hint: Hint): HintWording | null {
    return JSON.parse(this.mirror.hintWording(JSON.stringify(hint)));
  }

  /** The train definitions, placed or not, by id. */
  trains(): Map<TrainID, TrainData> {
    return new Map(
      Object.entries(this.definitions().trains).map(([id, data]) => [
        Number(id),
        data,
      ]),
    );
  }
}
