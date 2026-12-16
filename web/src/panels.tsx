import { useRef, useState, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import { BAR_GROUPS, offers, type ActionContext, type Offer } from "./actions";
import { same, subjectKind, type Interaction, type SubjectKind } from "./interaction";
import type { Session } from "./session";
import {
  descriptions,
  fieldsOf,
  referencesTo,
  titleOf,
  type Field,
  type Row,
} from "./subjects";
import { t, type Text } from "./text";
import type {
  LayoutCommand,
  Listing,
  Notice,
  Related,
  Relation,
  Result,
  Subject,
} from "./types";

type Props = { session: Session; interaction: Interaction };

/** So many of a kind of subject. */
const count = (n: number, kind: SubjectKind) =>
  t("count", n, descriptions[kind].name, descriptions[kind].plural);

/** A notice in words. */
function wording(notice: Notice, session: Session): Text {
  if ("Displaced" in notice) {
    const { train, block } = notice.Displaced;
    const where = titleOf({ Block: block.block }, session);
    return t("notice.displaced", titleOf({ Train: train }, session), where);
  }
  if ("Unreachable" in notice) {
    const { train, destination } = notice.Unreachable;
    return t(
      "notice.unreachable",
      titleOf({ Train: train }, session),
      titleOf({ Destination: destination }, session),
    );
  }
  return t("notice.strategyFailed", titleOf({ Train: notice.StrategyFailed.train }, session));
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
  label: Text;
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

/**
 * Commits a field's new value: sends its command, unless the value is none
 * or the editor would reject it. Answers why it was not committed, or `null`.
 */
function commit(
  { session, interaction }: Props,
  command: LayoutCommand | null,
): Text | null {
  if (!command) return t("field.invalid");
  const rejected = session.check(command);
  if (rejected) return t("reason.rejected", JSON.stringify(rejected));
  void interaction.perform({ command });
  return null;
}

/**
 * A button for one command of a field. Pointing at it shows the command's
 * preview; one the editor would reject is disabled, with the rejection as
 * its reason.
 */
function CommandButton({
  command,
  label,
  title,
  session,
  interaction,
}: Props & { command: LayoutCommand; label: Text; title: Text }) {
  const rejected = session.check(command);
  return (
    <button
      disabled={rejected !== null}
      title={rejected ? t("reason.rejected", JSON.stringify(rejected)) : title}
      aria-label={title}
      onPointerEnter={() => rejected === null && session.setPreview(command)}
      onPointerLeave={() => session.setPreview(null)}
      onClick={() => void interaction.perform({ command })}
    >
      {label}
    </button>
  );
}

function TextField({ field, ...props }: Props & { field: Field & { kind: "text" } }) {
  const [value, setValue] = useState(field.value);
  const [problem, setProblem] = useState<Text | null>(null);
  const done = () => {
    if (value === field.value) return setProblem(null);
    setProblem(commit(props, field.set(value)));
  };
  return (
    <>
      <input
        value={value}
        aria-label={field.label}
        aria-invalid={problem !== null}
        onChange={(event) => setValue(event.target.value)}
        onBlur={done}
        onKeyDown={(event) => {
          if (event.key === "Enter") done();
          if (event.key === "Escape") {
            setValue(field.value);
            setProblem(null);
          }
        }}
      />
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

function ChoiceField({ field, ...props }: Props & { field: Field & { kind: "choice" } }) {
  const [problem, setProblem] = useState<Text | null>(null);
  return (
    <>
      <select
        value={field.value}
        aria-label={field.label}
        onChange={(event) => setProblem(commit(props, field.set(event.target.value)))}
      >
        {field.options.map(({ value, label }) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

function ToggleField({ field, ...props }: Props & { field: Field & { kind: "toggle" } }) {
  const [problem, setProblem] = useState<Text | null>(null);
  return (
    <>
      <input
        type="checkbox"
        checked={field.value}
        aria-label={field.label}
        onChange={(event) => setProblem(commit(props, field.set(event.target.checked)))}
      />
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

/**
 * A reference to another subject: a panel handle for the subject it names,
 * or for the one that stands in while it names nothing, with the ways to
 * set it: a dropdown that shows what it names, and a pick on the canvas. One
 * that adds a row has no value to show, and its control says what it adds.
 */
function ReferenceField({
  field,
  adds,
  ...props
}: Props & { field: Field & { kind: "reference" }; adds?: boolean }) {
  const { session, interaction } = props;
  const [problem, setProblem] = useState<Text | null>(null);
  const dropdown = field.options.length > 0;
  const shown = field.value ?? field.fallback ?? null;
  // Where a dropdown offers naming nothing, that is how it is cleared.
  const cleared = field.optional && field.value && !dropdown ? field.set(null) : null;
  const at = field.options.findIndex((one) => field.value !== null && same(one, field.value));
  const prompt = adds ? t("field.reference.add", field.label) : t("field.reference.choose");
  return (
    <div className="row">
      {shown === null ? null : field.value === null && field.none ? (
        // One that only stands in shows inside what naming nothing is called.
        <span className="standin">
          {field.none} (
          <Link subjects={[shown]} label={titleOf(shown, session)} interaction={interaction} />)
        </span>
      ) : (
        <Link subjects={[shown]} label={titleOf(shown, session)} interaction={interaction} />
      )}
      {shown === null && !dropdown && field.none && <span className="none">{field.none}</span>}
      {dropdown && (
        <select
          value={at < 0 ? "" : at}
          aria-label={field.label}
          onChange={(event) => {
            const chosen = event.target.value;
            const to = chosen === "" ? null : field.options[Number(chosen)];
            setProblem(commit(props, field.set(to)));
          }}
        >
          {field.optional ? (
            <option value="">{field.none}</option>
          ) : (
            field.value === null && (
              <option value="" disabled>
                {prompt}
              </option>
            )
          )}
          {field.options.map((subject, at) => (
            <option key={at} value={at}>
              {titleOf(subject, session)}
            </option>
          ))}
        </select>
      )}
      {adds && !dropdown && field.unavailable && (
        // Nothing to add right now: the control stays, and says why.
        <button disabled title={field.unavailable}>
          {prompt}
        </button>
      )}
      {field.pick && (
        <button
          title={field.pickHint}
          onClick={() => void interaction.perform({ pick: field.pick! })}
        >
          {field.pickLabel ??
            (adds
              ? t("field.reference.add", field.label)
              : t("field.reference.pick", descriptions[field.of].name))}
        </button>
      )}
      {cleared && (
        <CommandButton
          {...props}
          command={cleared}
          label={t("field.reference.clear")}
          title={t("field.reference.clear")}
        />
      )}
      {problem !== null && <span className="problem">{problem}</span>}
    </div>
  );
}

function ListRow({ row, ...props }: Props & { row: Row }) {
  return (
    <div className="row">
      {row.fields.map((field, at) => (
        <FieldControl key={at} field={field} {...props} />
      ))}
      {row.up && (
        <CommandButton
          {...props}
          command={row.up}
          label={t("row.up.symbol")}
          title={t("row.up")}
        />
      )}
      {row.down && (
        <CommandButton
          {...props}
          command={row.down}
          label={t("row.down.symbol")}
          title={t("row.down")}
        />
      )}
      {row.remove && (
        <CommandButton
          {...props}
          command={row.remove}
          label={t("row.remove.symbol")}
          title={t("row.remove")}
        />
      )}
    </div>
  );
}

/** The control a field shows as, by its kind. */
function FieldControl({ field, ...props }: Props & { field: Field }) {
  switch (field.kind) {
    case "text":
      // A value set from elsewhere starts the control anew.
      return <TextField key={field.value} field={field} {...props} />;
    case "choice":
      return <ChoiceField field={field} {...props} />;
    case "toggle":
      return <ToggleField field={field} {...props} />;
    case "reference":
      return <ReferenceField field={field} {...props} />;
    case "list":
      return (
        <div className="list">
          {field.rows.map((row) => (
            <ListRow key={row.key} row={row} {...props} />
          ))}
          {field.add &&
            (field.add.kind === "reference" ? (
              <ReferenceField field={field.add} adds {...props} />
            ) : (
              <div className="row">
                <span className="none">{field.add.label}</span>
                <FieldControl field={field.add} {...props} />
              </div>
            ))}
        </div>
      );
  }
}

/** The fields of a subject, each under its label. */
function Fields({ subject, ...props }: Props & { subject: Subject }) {
  const fields = fieldsOf(subject, props.session);
  return (
    <div className="fields">
      {fields.map((field) => (
        <div key={field.label} className="field">
          <span className="label">{field.label}</span>
          <FieldControl field={field} {...props} />
        </div>
      ))}
    </div>
  );
}

/** The marks of a subject, as a row or a heading shows them. */
function Marks({ subject, session }: { subject: Subject; session: Session }) {
  const marks = descriptions[subjectKind(subject)].marks?.(subject, session) ?? [];
  return marks.map((mark) => (
    <span key={mark} className="mark">
      {mark}
    </span>
  ));
}

/** The kinds the inventory lists, in the order of its sections. */
const INVENTORY: SubjectKind[] = [
  "Train",
  "Destination",
  "Strategy",
  "Block",
  "Marker",
  "Switch",
  "Connection",
  "Track",
];

/**
 * The kinds made from nothing, by name: their sections start unfolded and
 * hold the action that creates one. What is made of tracks is created from
 * a selection, in the inspector.
 */
const MADE_HERE: SubjectKind[] = ["Train", "Destination", "Strategy"];

/**
 * The panel that lists subjects by kind, each kind a section that folds,
 * each row a panel handle with its marks, and holds the actions that create
 * one.
 */
function Inventory({ session, interaction, offered }: Props & { offered: Offer[] }) {
  const selection = interaction.selection();
  const selected = selection && "Subject" in selection ? selection.Subject : null;
  // Blocks are few enough to start unfolded too; the rest of what the
  // track is made of is many, and starts folded.
  const [folded, setFolded] = useState<Partial<Record<SubjectKind, boolean>>>({});
  return (
    <aside id="inventory">
      {INVENTORY.map((kind) => {
        const { plural, listed, create } = descriptions[kind];
        if (!listed) return null;
        const made = MADE_HERE.includes(kind);
        const offer = made && offered.find(({ action }) => action.id === create?.id);
        const subjects = listed(session);
        const shut = folded[kind] ?? !(made || kind === "Block");
        return (
          <section key={kind}>
            <h3>
              <button
                className="fold"
                aria-expanded={!shut}
                onClick={() => setFolded({ ...folded, [kind]: !shut })}
              >
                {shut ? "▸" : "▾"} {plural} <span className="count">{subjects.length}</span>
              </button>
            </h3>
            {!shut &&
              subjects.map((subject) => (
                <div
                  key={JSON.stringify(subject)}
                  className="row"
                  aria-current={selected !== null && same(selected, subject)}
                >
                  <Link
                    subjects={[subject]}
                    label={titleOf(subject, session)}
                    interaction={interaction}
                  />
                  <Marks subject={subject} session={session} />
                </div>
              ))}
            {!shut && offer && (
              <ActionButton offer={offer} session={session} interaction={interaction} />
            )}
          </section>
        );
      })}
    </aside>
  );
}

/** How many related tracks are still listed one by one. */
const TRACKS_LISTED = 4;

/**
 * What a relation is called over the subjects related by it. One without an
 * entry is called by the kind of those subjects.
 */
const RELATION_LABELS = {
  HomeOf: "relation.home_of",
  FollowedBy: "relation.followed_by",
  NamedBy: "relation.named_by",
  StopOf: "relation.stop_of",
} as const satisfies Partial<Record<Relation, string>>;

/**
 * The related subjects, grouped by what they are to the selection, each a
 * panel handle. One that a field of the selected subject names shows there
 * and not here. One whose own fields name the selected subject comes with
 * the command that takes those references out.
 */
function Relations({
  selected,
  related,
  ...props
}: Props & { selected: Subject | null; related: Related[] }) {
  const { session, interaction } = props;
  const groups = new Map<string, { label: Text; subjects: Subject[] }>();
  for (const { relation, subject } of related) {
    if (selected && referencesTo(selected, subject, session).shown) continue;
    const kind = subjectKind(subject);
    const key = `${relation} ${kind}`;
    const label =
      relation in RELATION_LABELS
        ? t(RELATION_LABELS[relation as keyof typeof RELATION_LABELS])
        : descriptions[kind].plural;
    const group = groups.get(key) ?? { label, subjects: [] };
    groups.set(key, group);
    group.subjects.push(subject);
  }
  if (groups.size === 0) return null;
  const row = (subject: Subject) => {
    const title = titleOf(subject, session);
    const { count: n, remove } = selected
      ? referencesTo(subject, selected, session)
      : { count: 0, remove: null };
    return (
      <div key={JSON.stringify(subject)} className="row">
        <Link subjects={[subject]} label={title} interaction={interaction} />
        {remove && (
          <CommandButton
            {...props}
            command={remove}
            label={n > 1 ? t("relation.remove.symbol.several", n) : t("row.remove.symbol")}
            title={
              n > 1 ? t("relation.remove.several", n, title) : t("relation.remove", title)
            }
          />
        )}
      </div>
    );
  };
  return (
    <>
      <h3>{t("inspector.related")}</h3>
      <div className="related">
        {[...groups].map(([key, { label, subjects }]) => (
          <div key={key} className="field">
            <span className="label">{label}</span>
            <div className="list">
              {"Track" in subjects[0] && subjects.length > TRACKS_LISTED ? (
                <Link
                  subjects={subjects}
                  label={count(subjects.length, "Track")}
                  interaction={interaction}
                />
              ) : (
                subjects.map(row)
              )}
            </div>
          </div>
        ))}
      </div>
    </>
  );
}

/**
 * The panel that shows the selection: what it is, its status, the actions
 * its context offers, the fields of the selected subject, and the related
 * subjects as panel handles.
 */
function Inspector({ session, interaction, shown }: Props & { shown: Offer[] }) {
  const selection = interaction.selection();
  const context = interaction.context();
  const prompt = interaction.prompt();
  if (!selection || !context) {
    // A pick request asked for with nothing selected still says what it asks.
    return prompt === null ? null : (
      <aside id="inspector">
        <div className="prompt">
          <p>{prompt}</p>
          <button onClick={() => interaction.cancelRequest()}>{t("request.cancel")}</button>
        </div>
      </aside>
    );
  }
  const title =
    "Subject" in selection
      ? titleOf(selection.Subject, session)
      : count(selection.Tracks.length, "Track");
  // What a set of tracks covers beside the tracks themselves.
  const also = (["Block", "Marker", "Switch"] as SubjectKind[])
    .map((kind) => {
      const n = context.covered.filter((e) => subjectKind(e) === kind).length;
      return n ? count(n, kind) : null;
    })
    .filter((line) => line !== null);
  const status =
    "Subject" in selection
      ? (descriptions[subjectKind(selection.Subject)].status?.(selection.Subject, session) ?? [])
      : [];
  const button = (offer: Offer) => (
    <ActionButton
      key={offer.action.id}
      offer={offer}
      session={session}
      interaction={interaction}
    />
  );
  return (
    <aside id="inspector">
      <h2>
        {title}
        {"Subject" in selection && <Marks subject={selection.Subject} session={session} />}
      </h2>
      {status.length > 0 && (
        <>
          <h3>{t("inspector.status")}</h3>
          <dl className="status">
            {status.map(({ label, parts }) => (
              <div key={label}>
                <dt>{label}</dt>
                <dd>
                  {parts.map((part, at) =>
                    typeof part === "string" ? (
                      <span key={at}>{part}</span>
                    ) : (
                      <Link
                        key={at}
                        subjects={[part]}
                        label={titleOf(part, session)}
                        interaction={interaction}
                      />
                    ),
                  )}
                </dd>
              </div>
            ))}
          </dl>
        </>
      )}
      {"Tracks" in selection && also.length > 0 && (
        <p className="covers">{t("inspector.covers", also)}</p>
      )}
      {(prompt !== null || shown.length > 0) && <h3>{t("inspector.actions")}</h3>}
      {prompt ? (
        <div className="prompt">
          <p>{prompt}</p>
          <button onClick={() => interaction.cancelRequest()}>{t("request.cancel")}</button>
        </div>
      ) : (
        shown.length > 0 && (
          <>
            <div className="common">
              {shown.filter(({ action }) => action.common).map(button)}
            </div>
            <div className="actions">
              {shown.filter(({ action }) => !action.common).map(button)}
            </div>
          </>
        )
      )}
      {"Subject" in selection && fieldsOf(selection.Subject, session).length > 0 && (
        <h3>{t("inspector.fields")}</h3>
      )}
      {"Subject" in selection && (
        <Fields subject={selection.Subject} session={session} interaction={interaction} />
      )}
      <Relations
        selected={"Subject" in selection ? selection.Subject : null}
        related={context.related}
        session={session}
        interaction={interaction}
      />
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
    const name = prompt(t("layouts.new.ask"));
    if (name === null) return;
    const created = await run(store.create(name));
    if (created !== null && !session.inControl) await run(store.open(created));
  };
  const rename = async (name: string) => {
    const to = prompt(t("layouts.rename.ask"), name);
    if (to !== null && to.trim() !== name) await run(store.rename(name, to));
  };
  const remove = async (name: string) => {
    if (confirm(t("layouts.delete.confirm", name))) await run(store.remove(name));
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
      <button
        onClick={toggle}
        aria-expanded={listing !== null}
        title={t("layouts.title")}
      >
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
                    ? t("reason.control_runs")
                    : ""
                }
                onClick={() => void run(store.open(name))}
              >
                {name}
              </button>
              <button onClick={() => void rename(name)}>{t("layouts.rename")}</button>
              <button onClick={() => void exported(name)}>{t("layouts.export")}</button>
              <button
                disabled={session.inControl && name === listing.open}
                onClick={() => void remove(name)}
              >
                {t("layouts.delete")}
              </button>
            </div>
          ))}
          <div className="layout">
            <button onClick={() => void add()}>{t("layouts.new")}</button>
            <button onClick={() => file.current?.click()}>
              {t("layouts.import")}
            </button>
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
  // The actions that create a subject the inventory lists sit there.
  const inInventory = new Set(MADE_HERE.map((kind) => descriptions[kind].create?.id));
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
          <span id="status">
            {t("reason.rejected", JSON.stringify(session.rejection))}
          </span>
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
                {t("notice.dismiss")}
              </button>
            </p>
          ))}
        </div>
      )}
      <Inventory session={session} interaction={interaction} offered={offered} />
      <Inspector
        session={session}
        interaction={interaction}
        shown={offered.filter(({ action }) => !action.bar && !inInventory.has(action.id))}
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
