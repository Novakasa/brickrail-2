import { useRef, useState, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import { BAR_GROUPS, offers, type ActionContext, type Offer } from "./actions";
import { subjectKind, type Interaction, type SubjectKind } from "./interaction";
import type { Session } from "./session";
import type { Listing, Notice, Result, Subject, TrainControl } from "./types";

type Props = { session: Session; interaction: Interaction };

const count = (n: number, one: string) => (n === 1 ? `1 ${one}` : `${n} ${one}s`);

const KIND_NAMES: Record<SubjectKind, string> = {
  Block: "block",
  Track: "track",
  Connection: "portal",
  Switch: "switch",
  OpenEnd: "open end",
  Marker: "marker",
  Train: "train",
  Destination: "destination",
  Strategy: "strategy",
};

/** What a subject is called in a panel. */
function nameOf(subject: Subject, session: Session): string {
  if ("Block" in subject) {
    const block = session.view().blocks.find(({ id }) => id === subject.Block);
    return block?.name ? `Block ${block.name}` : `Block ${subject.Block}`;
  }
  if ("Train" in subject) {
    return session.trains().get(subject.Train)?.name ?? `Train ${subject.Train}`;
  }
  if ("Track" in subject) return `Track ${subject.Track}`;
  if ("Connection" in subject) {
    const { track_a, track_b } = subject.Connection;
    return `Portal ${track_a.track} to ${track_b.track}`;
  }
  if ("Marker" in subject) return `Marker on ${subject.Marker}`;
  if ("Switch" in subject) return `Switch ${subject.Switch}`;
  if ("Destination" in subject) return `Destination ${subject.Destination}`;
  if ("Strategy" in subject) return `Strategy ${subject.Strategy}`;
  return `Open end of ${subject.OpenEnd.track}`;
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

/**
 * A panel handle: a control that selects the subjects it stands for when
 * pressed and hovers them when pointed at.
 */
function Link({
  subjects,
  label,
  interaction,
}: {
  subjects: Subject[];
  label: string;
  interaction: Interaction;
}) {
  const [first] = subjects;
  const selection =
    subjects.length === 1
      ? { Subject: first }
      : { Tracks: subjects.flatMap((e) => ("Track" in e ? [e.Track] : [])) };
  return (
    <button
      className="link"
      onPointerEnter={() => interaction.pointAt(subjects)}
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
 * offers, and the related subjects as links.
 */
function Inspector({ session, interaction, shown }: Props & { shown: Offer[] }) {
  const selection = interaction.selection();
  const context = interaction.context();
  if (!selection || !context) return null;
  const title =
    "Subject" in selection
      ? nameOf(selection.Subject, session)
      : count(selection.Tracks.length, "track");
  // What a set of tracks covers beside the tracks themselves.
  const also = (["Block", "Marker", "Switch"] as SubjectKind[])
    .map((kind) => {
      const n = context.covered.filter((e) => subjectKind(e) === kind).length;
      return n ? count(n, KIND_NAMES[kind]) : null;
    })
    .filter((line) => line !== null);
  const relatedTracks = context.related.filter((e) => "Track" in e);
  const collapsed = relatedTracks.length > TRACKS_LISTED;
  const listed = context.related.filter((e) => !collapsed || !("Track" in e));
  const prompt = interaction.prompt();
  const train =
    "Subject" in selection && "Train" in selection.Subject
      ? session
          .controlView()
          ?.trains.find(({ id }) => id === (selection.Subject as { Train: number }).Train)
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
                subjects={relatedTracks}
                label={count(relatedTracks.length, "track")}
                interaction={interaction}
              />
            )}
            {listed.map((subject) => (
              <Link
                key={JSON.stringify(subject)}
                subjects={[subject]}
                label={nameOf(subject, session)}
                interaction={interaction}
              />
            ))}
          </div>
        </>
      )}
    </aside>
  );
}

/** Hands the user a document as a file to keep. */
function download(name: string, document: string) {
  const url = URL.createObjectURL(new Blob([document], { type: "application/json" }));
  const link = window.document.createElement("a");
  link.href = url;
  link.download = `${name}.json`;
  link.click();
  URL.revokeObjectURL(url);
}

/**
 * The layouts of the host's store: the open one by name, and behind it the
 * list to open another from, add to, rename in and remove from, with export
 * and import of a layout as a file.
 */
function LayoutMenu({ session }: { session: Session }) {
  const [listing, setListing] = useState<Listing | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const file = useRef<HTMLInputElement>(null);
  const { store } = session;
  const refresh = async () => setListing(await session.layouts());
  /** Runs a store call, shows why it failed if it did, and lists anew. */
  const run = async <T,>(call: Promise<Result<T, string>>): Promise<T | null> => {
    const result = await call;
    setProblem("Err" in result ? result.Err : null);
    await refresh();
    return "Ok" in result ? result.Ok : null;
  };
  const toggle = () => {
    setProblem(null);
    if (listing) setListing(null);
    else void refresh();
  };
  const add = async () => {
    const name = prompt("Name of the new layout");
    if (name === null) return;
    const created = await run(store.create(name));
    if (created !== null && !session.inControl) await run(store.open(created));
  };
  const rename = async (name: string) => {
    const to = prompt("New name", name);
    if (to !== null && to.trim() !== name) await run(store.rename(name, to));
  };
  const remove = async (name: string) => {
    if (confirm(`Delete the layout "${name}" for good?`)) await run(store.remove(name));
  };
  const exported = async (name: string) => {
    const document = await run(store.exportLayout(name));
    if (document !== null) download(name, document);
  };
  const imported = async (chosen: File) => {
    const name = chosen.name.replace(/\.json$/i, "");
    const added = await run(store.importLayout(name, await chosen.text()));
    if (added !== null && !session.inControl) await run(store.open(added));
  };
  return (
    <>
      <button onClick={toggle} aria-expanded={listing !== null} title="Layouts">
        {session.name}
        <span style={{ visibility: session.dirty ? "visible" : "hidden" }}> •</span> ▾
      </button>
      {listing && (
        <div id="layouts">
          {listing.names.map((name) => (
            <div key={name} className="layout">
              <button
                className="link"
                aria-current={name === listing.open}
                disabled={session.inControl && name !== listing.open}
                title={
                  session.inControl && name !== listing.open
                    ? "Not while control runs"
                    : ""
                }
                onClick={() => void run(store.open(name))}
              >
                {name}
              </button>
              <button onClick={() => void rename(name)}>Rename</button>
              <button onClick={() => void exported(name)}>Export</button>
              <button
                disabled={session.inControl && name === listing.open}
                onClick={() => void remove(name)}
              >
                Delete
              </button>
            </div>
          ))}
          <div className="layout">
            <button onClick={() => void add()}>New</button>
            <button onClick={() => file.current?.click()}>Import…</button>
            <input
              ref={file}
              type="file"
              accept=".json,application/json"
              hidden
              onChange={(event) => {
                const chosen = event.target.files?.[0];
                event.target.value = "";
                if (chosen) void imported(chosen);
              }}
            />
          </div>
          {problem !== null && <p className="problem">{problem}</p>}
        </div>
      )}
    </>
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
        {BAR_GROUPS.map((group) => (
          <div key={group} className="group">
            {group === "layout" && <LayoutMenu session={session} />}
            {offered
              .filter(({ action }) => action.bar === group)
              .map((offer) => (
                <ActionButton
                  key={offer.action.id}
                  offer={offer}
                  session={session}
                  interaction={interaction}
                />
              ))}
          </div>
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
        shown={offered.filter(({ action }) => !action.bar)}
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
