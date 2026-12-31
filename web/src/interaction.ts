import { Interaction as Core } from "./wasm/brickrail_wasm";
import type { Session } from "./session";
import type { Timed } from "./perf";
import { given, t, type Text } from "./text";
import type {
  Action,
  ActionOffer,
  Compass,
  ConnectingView,
  ControlCommand,
  FieldAddress,
  FieldAnswer,
  FieldView,
  InventorySection,
  Handle,
  HandleKind,
  HubCommand,
  InteractionEffect,
  InteractionInput,
  InteractionView,
  LayoutCommand,
  LayoutView,
  Pick,
  Point,
  Selection,
  SelectionContext,
  Subject,
  SubjectCard,
  SubjectDescription,
  SubjectKind,
} from "./types";

export type { Highlight, Overlay, Pointer, HighlightRole, SubjectKind } from "./types";

export function kindOf(handle: Handle): HandleKind {
  return Object.keys(handle)[0] as HandleKind;
}

export function subjectKind(subject: Subject): SubjectKind {
  return Object.keys(subject)[0] as SubjectKind;
}

/**
 * Where a slot that has a handle lies, and the direction it lies along:
 * across its cell side.
 */
export type SlotPlace = { at: Point; along: Point };

/** The subject a handle stands for. */
export function subjectOf(handle: Handle): Subject {
  if ("Portal" in handle) return { Connection: handle.Portal };
  if ("Symbol" in handle) return { Train: handle.Symbol };
  if ("HomeRing" in handle) return { Train: handle.HomeRing };
  if ("TrackGrip" in handle) return { Track: handle.TrackGrip };
  if ("SlotGrip" in handle) return { Slot: handle.SlotGrip };
  return handle;
}

/** Whether two references name the same handle, or the same subject. */
export function same<T extends Handle | Subject>(a: T, b: T): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The entry a new subject's name is made from, for each named kind. */
const NEW_NAMES = {
  Block: "block.new_name",
  Train: "train.new_name",
  Destination: "destination.new_name",
  Strategy: "strategy.new_name",
  Hub: "hub.new_name",
  PulseMotor: "pulse_motor.new_name",
} as const;

/**
 * The words that become the user's data, which the core asks for where an
 * action names something new: theirs to change from then on.
 */
const words = {
  newName: (kind: keyof typeof NEW_NAMES, n: number): string => given(NEW_NAMES[kind], n),
  destinationForBlock: (block: string, toward?: Compass): string =>
    toward === undefined
      ? given("destination.block_name", block)
      : given(
          "destination.block_name.heading",
          block,
          given(`compass.${toward.toLowerCase() as Lowercase<Compass>}`),
        ),
  pulseMotorForSwitch: (switchId: string, n: number): string =>
    given("pulse_motor.name_for_switch", switchId, n),
  again: (name: string, n: number): string => given("destination.block_name.again", name, n),
};

/**
 * This client's interaction state: the selection, hover, the gesture under
 * way and the request that stands. The core defines it and decides what
 * every input does to it; here it is held, handed its inputs, and what it
 * gives is carried out. See `docs/design/interaction.md`.
 */
export class Interaction {
  /** Called whenever what the UI shows may have changed. */
  onChange: () => void = () => {};
  /** Asks the user before something that cannot be taken back. */
  confirm: (question: Text) => boolean | Promise<boolean> = () => true;

  private core = new Core(words);
  /** Counts the inputs handled: what was derived before one may not hold. */
  private stamp = 0;
  private cachedShown: { key: string; shown: InteractionView } | null = null;
  private cachedOffers: { key: string; offers: ActionOffer[] } | null = null;
  private cachedView: { key: string; view: LayoutView } | null = null;
  private cachedSlots: { key: string; slots: SlotPlace[] } | null = null;

  constructor(private session: Session) {
    session.onUpdated = () => this.handle("Changed");
  }

  private history(): string {
    return JSON.stringify(this.session.history);
  }

  /** Hands the core an input. Answers what it gives to be carried out. */
  private handle(input: InteractionInput): InteractionEffect[] {
    this.stamp += 1;
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(
        this.core.handle(layout, state, status, this.history(), JSON.stringify(input)),
      ),
    );
  }

  /** Takes an input, and carries out what the interaction gives for it. */
  input(input: InteractionInput) {
    for (const effect of this.handle(input)) void this.carryOut(effect);
    this.onChange();
  }

  private async carryOut(effect: InteractionEffect) {
    if (effect === "EndControl") {
      await this.session.endControl();
    } else if (effect === "BeginControl") {
      await this.session.beginControl();
    } else if (effect === "EmergencyStop") {
      await this.session.emergencyStop();
    } else if ("SendLayoutCommand" in effect) {
      const { command, select_after } = effect.SendLayoutCommand;
      const created = await this.session.command(command);
      if (created && select_after) this.input({ LayoutCommandApplied: { created_subjects: created, select_after } });
    } else if ("SendControlCommand" in effect) {
      await this.session.control(effect.SendControlCommand);
    } else if ("RelocateTrain" in effect) {
      await this.session.relocate(effect.RelocateTrain.train, effect.RelocateTrain.block);
    } else if ("SetLayoutVirtualOnly" in effect) {
      await this.session.setLayoutVirtualOnly(effect.SetLayoutVirtualOnly);
    } else if ("SendHubCommand" in effect) {
      await this.session.hubCommand(effect.SendHubCommand);
    } else if (effect.AskLayoutStore === "Save") {
      await this.session.save();
    } else if (await this.confirm(t("action.layout.revert.confirm"))) {
      await this.session.revert();
    }
    this.onChange();
  }

  /** What shows of the interaction, as the core derives it. */
  shown(): InteractionView {
    const key = `${this.session.version}:${this.stamp}`;
    if (this.cachedShown?.key !== key) {
      const shown: InteractionView = this.session.withMirrors((layout, state, status) =>
        JSON.parse(this.core.shown(layout, state, status)),
      );
      this.cachedShown = { key, shown };
    }
    return this.cachedShown.shown;
  }

  /**
   * The slots that have a handle on `layer` in the box two corners span,
   * each where it lies.
   */
  slotHandles(low: Point, high: Point, layer: number, timed: Timed): SlotPlace[] {
    // They change with the layout that is drawn and with whether a request
    // stands. A stroke besides leaves out the slots its guides show, which
    // change as it goes: only then does every input count.
    const { request, overlay } = this.shown();
    const key = [
      this.session.version,
      this.core.revision(),
      request !== null,
      overlay.guides ? this.stamp : null,
      low,
      high,
      layer,
    ].join(":");
    if (this.cachedSlots?.key !== key) {
      // Timed where the core is asked: a cached answer costs nothing.
      const slots = timed("slots", () =>
        this.session.withMirrors((layout, state, status) =>
          this.core.slotHandles(
            layout,
            state,
            status,
            new Float32Array(low),
            new Float32Array(high),
            layer,
          ),
        ),
      );
      // The core gives four numbers for each: its place, then the direction
      // it lies along. Only here is that known.
      const places: SlotPlace[] = [];
      for (let i = 0; i < slots.length; i += 4) {
        places.push({ at: [slots[i], slots[i + 1]], along: [slots[i + 2], slots[i + 3]] });
      }
      this.cachedSlots = { key, slots: places };
    }
    return this.cachedSlots.slots;
  }

  /** What a panel says of a subject besides its fields. */
  description(subject: Subject): SubjectDescription {
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(
        this.core.description(layout, state, status, this.history(), JSON.stringify(subject)),
      ),
    );
  }

  /** The inventory: its sections in order, each with the subjects it lists. */
  inventory(): InventorySection[] {
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(this.core.inventory(layout, state, status, this.history())),
    );
  }

  /** What connecting mode waits for, or `null` in another mode. */
  connectingView(): ConnectingView | null {
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(this.core.connecting_view(layout, state, status, this.history())),
    );
  }

  private cachedCards: { key: string; cards: Map<string, SubjectCard> } | null = null;

  /**
   * What a panel shows of each of these subjects besides its title and
   * its fields, under the subject as JSON. They change with the world and
   * not with the selection, so they are asked for again only then.
   */
  subjectCards(subjects: Subject[]): Map<string, SubjectCard> {
    const asked = JSON.stringify(subjects);
    const key = `${this.session.version}:${this.history()}:${asked}`;
    if (this.cachedCards?.key !== key) {
      const cards: SubjectCard[] = this.session.withMirrors((layout, state, status) =>
        JSON.parse(this.core.subject_cards(layout, state, status, this.history(), asked)),
      );
      this.cachedCards = {
        key,
        cards: new Map(cards.map((card) => [JSON.stringify(card.subject), card])),
      };
    }
    return this.cachedCards.cards;
  }

  /** The fields of a subject, as the core defines them. */
  fields(subject: Subject): FieldView[] {
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(this.core.fields(layout, state, status, this.history(), JSON.stringify(subject))),
    );
  }

  /**
   * The hub command an answer at a field address comes to, or `null` where
   * the address takes no such answer.
   */
  fieldHubCommand(address: FieldAddress, answer: FieldAnswer): HubCommand | null {
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(
        this.core.fieldHubCommand(
          layout,
          state,
          status,
          this.history(),
          JSON.stringify(address),
          JSON.stringify(answer),
        ),
      ),
    );
  }

  /**
   * The layout command an answer at a field address comes to, or `null`
   * where the address takes no such answer.
   */
  fieldCommand(address: FieldAddress, answer: FieldAnswer): LayoutCommand | null {
    return this.session.withMirrors((layout, state, status) =>
      JSON.parse(
        this.core.fieldCommand(
          layout,
          state,
          status,
          this.history(),
          JSON.stringify(address),
          JSON.stringify(answer),
        ),
      ),
    );
  }

  /** The actions offered as things stand. */
  offers(): ActionOffer[] {
    const key = `${this.session.version}:${this.stamp}:${this.history()}`;
    if (this.cachedOffers?.key !== key) {
      const offers: ActionOffer[] = this.session.withMirrors((layout, state, status) =>
        JSON.parse(this.core.offers(layout, state, status, this.history())),
      );
      this.cachedOffers = { key, offers };
    }
    return this.cachedOffers.offers;
  }

  /**
   * The layout to draw: as the edit pointed at or under way would leave it,
   * and the true layout otherwise.
   */
  view(): LayoutView {
    const key = `${this.session.version}:${this.core.revision()}`;
    if (this.cachedView?.key !== key) {
      const view: LayoutView = this.session.withMirrors((layout, state, status) =>
        JSON.parse(this.core.view(layout, state, status)),
      );
      this.cachedView = { key, view };
    }
    return this.cachedView.view;
  }

  /** The selection, or `null` once the layout has nothing of what it names. */
  selection(): Selection | null {
    return this.shown().selection;
  }

  /** What the selection means in the layout, or `null` with none. */
  context(): SelectionContext | null {
    return this.shown().context;
  }

  select(selection: Selection | null) {
    this.input({ Select: selection });
  }

  /** Hovers the subjects a panel's control stands for. */
  pointAt(subjects: Subject[]) {
    this.input({ PointAt: subjects });
  }

  /** A control for an action is pointed at, or no longer for `null`. */
  pointAtAction(action: Action | null) {
    this.input({ PointAtAction: action });
  }

  run(action: Action) {
    this.input({ Run: action });
  }

  /** Shows the layout as a command a panel's control stands for would leave it. */
  preview(command: LayoutCommand | null) {
    this.input({ Preview: command });
  }

  /** A field asks for a choice on the canvas. */
  ask(pick: Pick) {
    this.input({ Ask: pick });
  }

  /** Ends the request that stands; the selection is as it was. */
  cancelRequest() {
    this.input("EndRequest");
  }

  /** Forgets everything that names a part of the layout. */
  reset() {
    this.input("Reset");
  }

  /** Sends a layout command a panel's control stands for. */
  async command(command: LayoutCommand) {
    this.input({ Preview: null });
    await this.session.command(command);
    this.onChange();
  }

  /** Sends a control command a panel's control stands for. */
  async control(command: ControlCommand) {
    await this.session.control(command);
    this.onChange();
  }
}
