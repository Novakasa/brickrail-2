import { ChevronDown, ChevronRight, PanelLeft, PanelRight, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import { BAR_GROUPS, offered, promptOf, refusalText, type Offered } from "./actions";
import {
  same,
  subjectKind,
  subjectOf,
  type Interaction,
  type SubjectKind,
} from "./interaction";
import type { Session } from "./session";
import {
  asks,
  descriptions,
  fieldsOf,
  referencesTo,
  titleOf,
  type Field,
  type Row,
} from "./subjects";
import { t, verbatim, type Text } from "./text";
import type {
  Hint,
  LayoutCommand,
  Listing,
  Notice,
  Related,
  Relation,
  Request,
  Result,
  Subject,
} from "./types";

type Props = { session: Session; interaction: Interaction };

/** So many of a kind of subject. */
const count = (n: number, kind: SubjectKind) =>
  t("count", n, descriptions[kind].name, descriptions[kind].plural);

/** A notice in words. */
function wording(notice: Notice, session: Session): Text {
  if ("TrainDisplaced" in notice) {
    const { train, block } = notice.TrainDisplaced;
    const where = titleOf({ Block: block.block }, session);
    return t("notice.displaced", titleOf({ Train: train }, session), where);
  }
  if ("DestinationUnreachable" in notice) {
    const { train, destination } = notice.DestinationUnreachable;
    return t(
      "notice.unreachable",
      titleOf({ Train: train }, session),
      titleOf({ Destination: destination }, session),
    );
  }
  return t("notice.strategyFailed", titleOf({ Train: notice.StrategyFailed.train }, session));
}

/** The size of a symbol on a control, in pixels. */
const ICON = 16;

const MAC = /mac/i.test(navigator.platform);

/** The keys of a shortcut, as an action names its own, each as a key. */
function Keys({ shortcut }: { shortcut: string }) {
  const named = (key: string): Text =>
    key === "Mod"
      ? t(MAC ? "key.mod.mac" : "key.mod")
      : key === "Shift"
        ? t("key.shift")
        : key === "Delete"
          ? t("key.delete")
          : verbatim(key.toUpperCase());
  return (
    <span className="keys">
      {shortcut.split("+").map((key) => (
        <kbd key={key}>{named(key)}</kbd>
      ))}
    </span>
  );
}

/**
 * What a control says of itself while pointed at: what it is, the keys
 * that run it and why it cannot be had. The tooltip shows it beside the
 * control and the status bar at the foot of the page.
 */
function Said({ what, keys, reason }: { what?: string; keys?: string; reason?: string }) {
  return (
    <>
      {what && <span>{what}</span>}
      {keys && <Keys shortcut={keys} />}
      {reason && <span className="reason">{reason}</span>}
    </>
  );
}

/** The attributes a control says those things by: the tooltip reads them. */
const says = (what?: Text, keys?: string, reason?: Text | null) => ({
  "data-tip": what || undefined,
  "data-keys": keys || undefined,
  "data-reason": reason || undefined,
});

const SAYING = "[data-tip], [data-keys], [data-reason]";

/**
 * The tooltip: what the control under the pointer says of itself, beside
 * that control. A press puts it away until the pointer is on another.
 */
function Tooltip() {
  const [at, setAt] = useState<{ control: HTMLElement; shut: boolean } | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const over = (event: PointerEvent) => {
      const on = event.target instanceof Element ? event.target.closest(SAYING) : null;
      const control = event.pointerType !== "touch" && on instanceof HTMLElement ? on : null;
      setAt((was) => (was?.control === control ? was : control && { control, shut: false }));
    };
    const press = () => setAt((was) => was && { ...was, shut: true });
    const leave = () => setAt(null);
    document.addEventListener("pointerover", over);
    document.addEventListener("pointerdown", press, true);
    document.documentElement.addEventListener("pointerleave", leave);
    return () => {
      document.removeEventListener("pointerover", over);
      document.removeEventListener("pointerdown", press, true);
      document.documentElement.removeEventListener("pointerleave", leave);
    };
  }, []);
  const control = at && !at.shut && at.control.isConnected ? at.control : null;
  // Under the control, or over it where the page ends, and inside the page.
  useLayoutEffect(() => {
    if (!control || !box.current) return;
    const anchor = control.getBoundingClientRect();
    const { width, height } = box.current.getBoundingClientRect();
    const GAP = 6;
    const left = anchor.left + anchor.width / 2 - width / 2;
    const below = anchor.bottom + GAP;
    const top = below + height > window.innerHeight ? anchor.top - GAP - height : below;
    box.current.style.left = `${Math.max(4, Math.min(left, window.innerWidth - width - 4))}px`;
    box.current.style.top = `${top}px`;
  });
  if (!control) return null;
  const { tip, keys, reason } = control.dataset;
  return (
    <div id="tip" ref={box} role="tooltip">
      <Said what={tip} keys={keys} reason={reason} />
    </div>
  );
}

/**
 * A control for an offered action. Pointing at it shows what it would do:
 * the preview of its command. One that shows a symbol is named by its
 * label, which it then says first.
 */
function ActionButton({ offer, interaction }: { offer: Offered; interaction: Interaction }) {
  const Icon = offer.icon;
  if (offer.checkbox) {
    return (
      <label
        className="check"
        aria-disabled={offer.reason !== null}
        {...says(undefined, offer.shortcut, offer.reason)}
        onPointerEnter={() => interaction.pointAtAction(offer.action)}
        onPointerLeave={() => interaction.pointAtAction(null)}
      >
        <input
          type="checkbox"
          checked={offer.pressed}
          disabled={offer.reason !== null}
          onChange={() => interaction.run(offer.action)}
        />
        {offer.label}
      </label>
    );
  }
  return (
    <button
      className={Icon && "icon"}
      disabled={offer.reason !== null}
      {...says(Icon && offer.label, offer.shortcut, offer.reason)}
      aria-label={Icon && offer.label}
      aria-pressed={offer.pressed}
      aria-busy={offer.underWay}
      onPointerEnter={() => interaction.pointAtAction(offer.action)}
      onPointerLeave={() => interaction.pointAtAction(null)}
      onClick={() => interaction.run(offer.action)}
    >
      {Icon ? <Icon size={ICON} aria-hidden /> : offer.label}
    </button>
  );
}

/** What the request that stands asks, with the control that ends it. */
function Prompt({ request, session, interaction }: Props & { request: Request }) {
  return (
    <div className="prompt">
      <p>{promptOf(request, session)}</p>
      <button onClick={() => interaction.cancelRequest()}>{t("request.cancel")}</button>
    </div>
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
      onClick={() => interaction.select(selection)}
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
  if (rejected) return refusalText(rejected);
  void interaction.command(command);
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
      {...says(title, undefined, rejected && refusalText(rejected))}
      aria-label={title}
      onPointerEnter={() => rejected === null && interaction.preview(command)}
      onPointerLeave={() => interaction.preview(null)}
      onClick={() => void interaction.command(command)}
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

/**
 * Why a value a field offers cannot be had as things stand, or `null`: it is
 * none, or the editor would reject its command. The value the field has is
 * always to be had.
 */
function refused(
  { session }: Props,
  current: boolean,
  command: LayoutCommand | null,
): Text | null {
  if (current) return null;
  if (!command) return t("field.invalid");
  const rejected = session.check(command);
  return rejected && refusalText(rejected);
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
        {field.options.map(({ value, label, refusal }) => {
          const reason =
            refusal !== undefined
              ? refusal
              : refused(props, value === field.value, field.set(value));
          return (
            <option key={value} value={value} disabled={reason !== null} title={reason ?? undefined}>
              {label}
            </option>
          );
        })}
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
        {...says(field.label)}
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
 * While the request of its pick stands, the prompt shows in place of the
 * control that starts it. What it names comes first in its row, and the ways
 * to set it are the rest of the row.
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
  const request = interaction.shown().request;
  const asked = asks(field, request) ? request : null;
  const pick = field.pick && !asked && (
    <button {...says(field.pickHint)} onClick={() => interaction.ask(field.pick!)}>
      {field.pickLabel ??
        (adds
          ? t("field.reference.add", field.label)
          : t("field.reference.pick", descriptions[field.of].name))}
    </button>
  );
  const clear = cleared && (
    <CommandButton
      {...props}
      command={cleared}
      label={t("field.reference.clear")}
      title={t("field.reference.clear")}
    />
  );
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
      <span className="rest">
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
            {field.options.map((subject, option) => {
              const reason = field.refusalOf
                ? field.refusalOf(subject)
                : refused(props, option === at, field.set(subject));
              return (
                <option
                  key={option}
                  value={option}
                  disabled={reason !== null}
                  title={reason ?? undefined}
                >
                  {titleOf(subject, session)}
                </option>
              );
            })}
          </select>
        )}
        {adds && !dropdown && field.unavailable && (
          // Nothing to add right now: the control stays, and says why.
          <button disabled {...says(undefined, undefined, field.unavailable)}>
            {prompt}
          </button>
        )}
        {asked && <Prompt request={asked} {...props} />}
        {pick}
        {clear}
      </span>
      {problem !== null && <span className="problem">{problem}</span>}
    </div>
  );
}

/**
 * A row of a list: its first field says what the row is, and its other
 * fields and the commands on the row are the rest of it.
 */
function ListRow({ row, ...props }: Props & { row: Row }) {
  const [first, ...others] = row.fields;
  if (row.title !== undefined) return <RowGroup row={row} title={row.title} {...props} />;
  return (
    <div className="row">
      {first && <FieldControl field={first} {...props} />}
      <span className="rest">
        {others.map((field, at) => (
          <FieldControl key={at} field={field} {...props} />
        ))}
        {row.actions?.map((action) => (
          <CommandButton
            key={action.label}
            {...props}
            command={action.command}
            label={action.label}
            title={action.label}
          />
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
      </span>
    </div>
  );
}

/**
 * A row that has a title: the title with the commands on the row, then its
 * fields, each under its label as the fields of a subject are.
 */
function RowGroup({ row, title, ...props }: Props & { row: Row; title: Text }) {
  return (
    <div className="group">
      <div className="row">
        <span className="title">{title}</span>
        <span className="rest">
          {row.remove && (
            <CommandButton
              {...props}
              command={row.remove}
              label={t("row.remove.symbol")}
              title={t("row.remove")}
            />
          )}
        </span>
      </div>
      <LabelledFields fields={row.fields} {...props} />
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
    case "group":
      return (
        <div className="list">
          <div className="group">
            <LabelledFields fields={field.fields} {...props} />
          </div>
        </div>
      );
    case "list":
      return (
        <div className="list">
          {field.rows.map((row) => (
            <ListRow key={row.key} row={row} {...props} />
          ))}
          {field.add &&
            (field.add.kind === "command" ? (
              <div className="row">
                <CommandButton
                  {...props}
                  command={field.add.command}
                  label={field.add.label}
                  title={field.add.label}
                />
              </div>
            ) : field.add.kind === "reference" ? (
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
  return (
    <LabelledFields fields={fieldsOf(subject, props.session, props.interaction)} {...props} />
  );
}

/** Fields, each under its label. */
function LabelledFields({ fields, ...props }: Props & { fields: Field[] }) {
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
  "Hub",
  "PulseMotor",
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
const MADE_HERE: SubjectKind[] = ["Train", "Destination", "Strategy", "Hub", "PulseMotor"];

/**
 * The panel that lists subjects by kind, each kind a section that folds,
 * each row a panel handle with its marks, and holds the actions that create
 * one.
 */
function Inventory({
  session,
  interaction,
  offers,
  hidden,
}: Props & { offers: Offered[]; hidden: boolean }) {
  const selection = interaction.selection();
  const selected = selection && "Subject" in selection ? selection.Subject : null;
  // Blocks are few enough to start unfolded too; the rest of what the
  // track is made of is many, and starts folded.
  const [folded, setFolded] = useState<Partial<Record<SubjectKind, boolean>>>({});
  return (
    <aside id="inventory" hidden={hidden}>
      {INVENTORY.map((kind) => {
        const { plural, listed, create } = descriptions[kind];
        if (!listed) return null;
        const made = MADE_HERE.includes(kind);
        const offer = made && offers.find(({ action }) => action === create);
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
                {shut ? (
                  <ChevronRight size={12} aria-hidden />
                ) : (
                  <ChevronDown size={12} aria-hidden />
                )}
                {plural} <span className="count">{subjects.length}</span>
              </button>
              {offer && (
                // What is created shows: its section unfolds.
                <span onClick={() => setFolded({ ...folded, [kind]: false })}>
                  <ActionButton offer={offer} interaction={interaction} />
                </span>
              )}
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
                  <span className="rest">
                    <Marks subject={subject} session={session} />
                  </span>
                </div>
              ))}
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
    if (selected && referencesTo(selected, subject, session, interaction).shown) continue;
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
      ? referencesTo(subject, selected, session, interaction)
      : { count: 0, remove: null };
    return (
      <div key={JSON.stringify(subject)} className="row">
        <Link subjects={[subject]} label={title} interaction={interaction} />
        {remove && (
          <span className="rest">
            <CommandButton
              {...props}
              command={remove}
              label={n > 1 ? t("relation.remove.symbol.several", n) : t("row.remove.symbol")}
              title={
                n > 1 ? t("relation.remove.several", n, title) : t("relation.remove", title)
              }
            />
          </span>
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
 * subjects as panel handles. The prompt of a request shows where the request
 * was started: at the field whose pick it is, else in place of the actions.
 */
function Inspector({
  session,
  interaction,
  shown,
  hidden,
}: Props & { shown: Offered[]; hidden: boolean }) {
  const selection = interaction.selection();
  const context = interaction.context();
  const request = interaction.shown().request;
  if (!selection || !context) {
    // The panel keeps its place with nothing selected, so that the canvas
    // keeps its size. A pick request asked for then still says what it asks.
    return (
      <aside id="inspector" hidden={hidden}>
        {request === null ? (
          <p>{t("inspector.empty")}</p>
        ) : (
          <Prompt request={request} session={session} interaction={interaction} />
        )}
      </aside>
    );
  }
  const fields =
    "Subject" in selection ? fieldsOf(selection.Subject, session, interaction) : [];
  // A request that a field shown here asks for says so at that field.
  const prompted = fields.some((field) => asks(field, request)) ? null : request;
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
  const button = (offer: Offered) => (
    <ActionButton key={offer.action} offer={offer} interaction={interaction} />
  );
  return (
    <aside id="inspector" hidden={hidden}>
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
      {(prompted !== null || shown.length > 0) && <h3>{t("inspector.actions")}</h3>}
      {prompted ? (
        <Prompt request={prompted} session={session} interaction={interaction} />
      ) : (
        shown.length > 0 && (
          <>
            <div className="common">
              {shown.filter(({ common }) => common).map(button)}
            </div>
            <div className="actions">
              {shown.filter(({ common }) => !common).map(button)}
            </div>
          </>
        )
      )}
      {fields.length > 0 && <h3>{t("inspector.fields")}</h3>}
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
 * and import of a layout as a file, and the actions that sit in the menu.
 * While control runs the open layout stays the one it runs on, so the menu
 * is shut and shows the name alone.
 */
function LayoutMenu({ session, interaction, offers }: Props & { offers: Offered[] }) {
  const [listing, setListing] = useState<Listing | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const file = useRef<HTMLInputElement>(null);
  const { store, inControl } = session;
  useEffect(() => {
    if (inControl) setListing(null);
  }, [inControl]);
  // A press anywhere else shuts the menu.
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const shown = listing !== null;
  useEffect(() => {
    if (!shown) return;
    const shut = (event: PointerEvent) => {
      const at = event.target as Node;
      if (!button.current?.contains(at) && !menu.current?.contains(at)) setListing(null);
    };
    document.addEventListener("pointerdown", shut, true);
    return () => document.removeEventListener("pointerdown", shut, true);
  }, [shown]);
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
  /** Opens a layout, which is what the menu was opened for: it shuts. */
  const open = async (name: string) => {
    const result = await store.open(name);
    if ("Ok" in result) setListing(null);
    else await run(Promise.resolve(result));
  };
  const add = async () => {
    const name = prompt(t("layouts.new.ask"));
    if (name === null) return;
    const created = await run(store.create(name));
    if (created !== null && !session.inControl) await open(created);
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
    if (added !== null && !session.inControl) await open(added);
  };
  return (
    <>
      <button
        ref={button}
        onClick={toggle}
        disabled={inControl}
        aria-expanded={listing !== null}
        {...says(t("layouts.title"), undefined, inControl ? t("reason.control_runs") : null)}
      >
        {session.name}
        <span style={{ visibility: session.hasUnsavedChanges ? "visible" : "hidden" }}> •</span>{" "}
        <ChevronDown size={ICON} aria-hidden />
      </button>
      {listing && !inControl && (
        <div id="layouts" ref={menu}>
          {listing.names.map((name) => (
            <div key={name} className="layout">
              <button
                className="link"
                aria-current={name === listing.open}
                onClick={() => void open(name)}
              >
                {name}
              </button>
              <button onClick={() => void rename(name)}>{t("layouts.rename")}</button>
              <button onClick={() => void exported(name)}>{t("layouts.export")}</button>
              <button onClick={() => void remove(name)}>{t("layouts.delete")}</button>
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
          {offers.length > 0 && (
            // An action run from the menu shuts it too.
            <div className="layout" onClick={() => setListing(null)}>
              {offers.map((offer) => (
                <ActionButton key={offer.action} offer={offer} interaction={interaction} />
              ))}
            </div>
          )}
          {problem !== null && <p className="problem">{problem}</p>}
        </div>
      )}
    </>
  );
}

/**
 * The panel of what happened that the user should know about, over the top
 * of the canvas: the host's rejection of what this client last asked, which
 * is this client's alone and goes with the next thing asked, and the
 * notices of the simulation, which stand for everyone until dismissed.
 */
function Events({ session, interaction }: Props) {
  const notices = session.controlView()?.notices ?? [];
  if (session.rejection === null && notices.length === 0) return null;
  const dismiss = (onClick: () => void) => (
    <button
      className="icon"
      {...says(t("notice.dismiss"))}
      aria-label={t("notice.dismiss")}
      onClick={onClick}
    >
      <X size={ICON} aria-hidden />
    </button>
  );
  return (
    <div id="events">
      {session.rejection !== null && (
        <p className="rejection">
          <span>{t("reason.rejected", JSON.stringify(session.rejection))}</span>
          {dismiss(() => session.dismissRejection())}
        </p>
      )}
      {notices.map((notice) => (
        <p key={JSON.stringify(notice)}>
          <span>{wording(notice, session)}</span>
          {dismiss(() => void interaction.control({ DismissNotice: { notice } }))}
        </p>
      ))}
    </div>
  );
}

/** A hint in words, or `null` for one there is nothing to say of. */
function HintWords({ hint, session, offers }: { hint: Hint; session: Session; offers: Offered[] }) {
  if (hint === "Stroke") return <span>{t("hint.stroke")}</span>;
  if (hint === "Select") return <span>{t("hint.select")}</span>;
  if ("Request" in hint) return <span>{promptOf(hint.Request, session)}</span>;
  if ("Carry" in hint) {
    // The requests a drag of a train answers.
    const pick = hint.Carry;
    if ("Send" in pick) return <span>{t("hint.carry.send")}</span>;
    if ("Home" in pick) return <span>{t("hint.carry.home")}</span>;
    if ("Relocate" in pick) return <span>{t("hint.carry.relocate")}</span>;
    return null;
  }
  if ("Action" in hint) {
    const offer = offers.find(({ action }) => action === hint.Action);
    return offer ? (
      <Said what={offer.label} keys={offer.shortcut} reason={offer.reason ?? undefined} />
    ) : null;
  }
  if ("Subjects" in hint) {
    const [first, ...rest] = hint.Subjects;
    return rest.length === 0 ? <span>{titleOf(first, session)}</span> : null;
  }
  const handle = hint.Handle;
  if ("HomeRing" in handle) {
    return <span>{t("hint.home", titleOf({ Train: handle.HomeRing }, session))}</span>;
  }
  // What a drag lays track from says so: it is no more than that. A slot
  // says how it comes to be that.
  if ("TrackGrip" in handle || "SlotGrip" in handle) return <span>{t("hint.grip")}</span>;
  if ("Slot" in handle) return <span>{t("hint.slot")}</span>;
  return <span>{titleOf(subjectOf(handle), session)}</span>;
}

/**
 * The bar at the foot of the page that always shows: the hint in words,
 * and why the edit pointed at cannot be had.
 */
function StatusBar({ session, interaction, offers }: Props & { offers: Offered[] }) {
  const { hint, refusal } = interaction.shown();
  return (
    <footer id="status">
      {hint && <HintWords hint={hint} session={session} offers={offers} />}
      {refusal && <span className="problem">{refusalText(refusal)}</span>}
    </footer>
  );
}

/**
 * A screen too narrow for a panel beside the canvas: a panel then lies over
 * the canvas. The width is the one the style sheet of index.html asks for.
 */
const NARROW = matchMedia("(max-width: 720px)");

type Side = "inventory" | "inspector";

/** The toolbar button that shows and shuts a side panel. */
function PanelToggle({
  side,
  open,
  toggle,
}: {
  side: Side;
  open: boolean;
  toggle: (side: Side) => void;
}) {
  const label = t(`panel.${side}`);
  const Icon = side === "inventory" ? PanelLeft : PanelRight;
  return (
    <button
      className={side === "inventory" ? "icon" : "icon end"}
      {...says(label)}
      aria-label={label}
      aria-pressed={open}
      onClick={() => toggle(side)}
    >
      <Icon size={ICON} aria-hidden />
    </button>
  );
}

function Panels({ session, interaction }: Props) {
  const offers = offered(interaction);
  // The side panels start shut where they would cover the canvas. There,
  // one that opens shuts the other: the screen has no room for both.
  const [open, setOpen] = useState<Record<Side, boolean>>(() => ({
    inventory: !NARROW.matches,
    inspector: !NARROW.matches,
  }));
  const toggle = (side: Side) =>
    setOpen((was) =>
      NARROW.matches
        ? { inventory: false, inspector: false, [side]: !was[side] }
        : { ...was, [side]: !was[side] },
    );
  // The actions that create a subject the inventory lists sit there.
  const inInventory = new Set(MADE_HERE.map((kind) => descriptions[kind].create));
  return (
    <>
      <div id="toolbar">
        <PanelToggle side="inventory" open={open.inventory} toggle={toggle} />
        {BAR_GROUPS.map((group) => {
          const shown = offers.filter(({ bar, otherMode }) => bar === group && !otherMode);
          // A group of the other mode's actions alone leaves no gap behind.
          if (shown.length === 0 && group !== "layout") return null;
          return (
            <div key={group} className={group === "mode" ? "group segmented" : "group"}>
              {group === "layout" && (
                <LayoutMenu
                  session={session}
                  interaction={interaction}
                  offers={offers.filter(({ menu }) => menu)}
                />
              )}
              {shown.map((offer) => (
                <ActionButton key={offer.action} offer={offer} interaction={interaction} />
              ))}
            </div>
          );
        })}
        <PanelToggle side="inspector" open={open.inspector} toggle={toggle} />
      </div>
      <Events session={session} interaction={interaction} />
      <Inventory
        session={session}
        interaction={interaction}
        offers={offers}
        hidden={!open.inventory}
      />
      <Inspector
        session={session}
        interaction={interaction}
        hidden={!open.inspector}
        shown={offers.filter(({ action, bar, menu }) => !bar && !menu && !inInventory.has(action))}
      />
      <StatusBar session={session} interaction={interaction} offers={offers} />
      <Tooltip />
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
