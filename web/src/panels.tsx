import { useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import { offers, type ActionContext, type Offer } from "./actions";
import { kindOf, type Interaction, type Kind } from "./interaction";
import type { Session } from "./session";
import type { Element, Notice, TrainControl } from "./types";

type Props = { session: Session; interaction: Interaction };

const count = (n: number, one: string) => (n === 1 ? `1 ${one}` : `${n} ${one}s`);

const KIND_NAMES: Record<Kind, string> = {
  Block: "block",
  Track: "track",
  Portal: "portal",
  Switch: "switch",
  OpenEnd: "open end",
  Marker: "marker",
  Train: "train",
};

/** What an element is called in a panel. */
function nameOf(element: Element, session: Session): string {
  if ("Block" in element) {
    const block = session.view().blocks.find(({ id }) => id === element.Block);
    return block?.name ? `Block ${block.name}` : `Block ${element.Block}`;
  }
  if ("Train" in element) {
    return session.trains().get(element.Train)?.name ?? `Train ${element.Train}`;
  }
  if ("Track" in element) return `Track ${element.Track}`;
  if ("Portal" in element) {
    const { track_a, track_b } = element.Portal;
    return `Portal ${track_a.track} to ${track_b.track}`;
  }
  if ("Marker" in element) return `Marker on ${element.Marker}`;
  if ("Switch" in element) return `Switch ${element.Switch}`;
  return `Open end of ${element.OpenEnd.track}`;
}

/** What a train is doing, as control state has it. */
function doing(train: TrainControl, session: Session): string {
  const block = (id: string) => nameOf({ Block: id }, session);
  const to = train.destination?.map(block).join(" or ");
  if (train.driving) return to ? `Driving to ${to}` : "Driving its last leg";
  const at = `Standing in ${block(train.position.block)}`;
  if (to) return `${at}, waiting for the way to ${to}`;
  if (train.dwells_until !== null) return `${at}, dwelling`;
  return at;
}

/** A notice in words. */
function wording(notice: Notice, session: Session): string {
  const { train, block } = notice.Displaced;
  const name = nameOf({ Train: train }, session);
  const where = nameOf({ Block: block.block }, session);
  return `${name} was put in ${where}: its own block was taken. Check where it stands.`;
}

/**
 * A control for an offered action. Pointing at it shows what it would do:
 * the preview of its command.
 */
function ActionButton({ offer, session, interaction }: Props & { offer: Offer }) {
  const { effect, reason } = offer;
  const preview = (on: boolean) => {
    if ("command" in effect && !reason && effect.command !== "Undo" && effect.command !== "Redo") {
      session.setPreview(on ? effect.command : null);
    }
  };
  return (
    <button
      disabled={reason !== null}
      title={reason ?? offer.action.shortcut ?? ""}
      aria-pressed={offer.pressed}
      onPointerEnter={() => preview(true)}
      onPointerLeave={() => preview(false)}
      onClick={() => void interaction.perform(effect)}
    >
      {offer.label}
    </button>
  );
}

/** A control that selects elements when pressed and hovers them when pointed at. */
function Link({
  elements,
  label,
  interaction,
}: {
  elements: Element[];
  label: string;
  interaction: Interaction;
}) {
  const [first] = elements;
  const selection =
    elements.length === 1
      ? { Element: first }
      : { Tracks: elements.flatMap((e) => ("Track" in e ? [e.Track] : [])) };
  return (
    <button
      className="link"
      onPointerEnter={() => interaction.pointAt(elements)}
      onPointerLeave={() => interaction.pointAt([])}
      onClick={() => void interaction.perform({ select: selection })}
    >
      {label}
    </button>
  );
}

/** How many related tracks are still listed one by one. */
const TRACKS_LISTED = 4;

/**
 * The panel that shows the selection: what it is, the actions its context
 * offers, and the related elements as links.
 */
function Inspector({ session, interaction, shown }: Props & { shown: Offer[] }) {
  const selection = interaction.selection();
  const context = interaction.context();
  if (!selection || !context) return null;
  const title =
    "Element" in selection
      ? nameOf(selection.Element, session)
      : count(selection.Tracks.length, "track");
  // What a set of tracks covers beside the tracks themselves.
  const also = (["Block", "Marker", "Switch"] as Kind[])
    .map((kind) => {
      const n = context.covered.filter((e) => kindOf(e) === kind).length;
      return n ? count(n, KIND_NAMES[kind]) : null;
    })
    .filter((line) => line !== null);
  const relatedTracks = context.related.filter((e) => "Track" in e);
  const collapsed = relatedTracks.length > TRACKS_LISTED;
  const listed = context.related.filter((e) => !collapsed || !("Track" in e));
  const prompt = interaction.prompt();
  const train =
    "Element" in selection && "Train" in selection.Element
      ? session
          .controlView()
          ?.trains.find(({ id }) => id === (selection.Element as { Train: number }).Train)
      : undefined;
  return (
    <aside id="inspector">
      <h2>{title}</h2>
      {train && <p className="covers">{doing(train, session)}</p>}
      {"Tracks" in selection && also.length > 0 && (
        <p className="covers">with {also.join(", ")}</p>
      )}
      {prompt ? (
        <div className="prompt">
          <p>{prompt}</p>
          <button onClick={() => interaction.cancelRequest()}>Cancel</button>
        </div>
      ) : (
        <div className="actions">
          {shown.map((offer) => (
            <ActionButton
              key={offer.action.id}
              offer={offer}
              session={session}
              interaction={interaction}
            />
          ))}
        </div>
      )}
      {context.related.length > 0 && (
        <>
          <h3>Related</h3>
          <div className="related">
            {collapsed && (
              <Link
                elements={relatedTracks}
                label={count(relatedTracks.length, "track")}
                interaction={interaction}
              />
            )}
            {listed.map((element) => (
              <Link
                key={JSON.stringify(element)}
                elements={[element]}
                label={nameOf(element, session)}
                interaction={interaction}
              />
            ))}
          </div>
        </>
      )}
    </aside>
  );
}

function Panels({ session, interaction }: Props) {
  const ctx: ActionContext = {
    context: interaction.context(),
    session,
    interaction,
  };
  const offered = offers(ctx);
  return (
    <>
      <div id="toolbar">
        {offered
          .filter(({ action }) => action.global)
          .map((offer) => (
            <ActionButton
              key={offer.action.id}
              offer={offer}
              session={session}
              interaction={interaction}
            />
          ))}
        {session.rejection !== null && (
          <span id="status">Rejected: {JSON.stringify(session.rejection)}</span>
        )}
      </div>
      {(session.controlView()?.notices.length ?? 0) > 0 && (
        <div id="notices">
          {session.controlView()!.notices.map((notice) => (
            <p key={JSON.stringify(notice)}>
              {wording(notice, session)}{" "}
              <button
                onClick={() =>
                  void interaction.perform({
                    control: { DismissNotice: { notice } },
                  })
                }
              >
                Dismiss
              </button>
            </p>
          ))}
        </div>
      )}
      <Inspector
        session={session}
        interaction={interaction}
        shown={offered.filter(({ action }) => !action.global)}
      />
    </>
  );
}

/**
 * Mounts the panels. They show interaction state, which lives outside
 * React: the function this answers tells them it has changed.
 */
export function mountPanels(root: HTMLElement, props: Props): () => void {
  let version = 0;
  const listeners = new Set<() => void>();
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };
  function Root() {
    useSyncExternalStore(subscribe, () => version);
    return <Panels {...props} />;
  }
  createRoot(root).render(<Root />);
  return () => {
    version += 1;
    listeners.forEach((listener) => listener());
  };
}
